use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use minijinja::{Environment, context};

use crate::config::Config;
use crate::content::Lang;
use crate::site::{Page, Post, SiteIndex};

pub struct Renderer {
    env: Environment<'static>,
}

const DEFAULT_BASE_HTML: &str = include_str!("../templates/base.html");
const DEFAULT_BLOG_INDEX_HTML: &str = include_str!("../templates/blog_index.html");
const DEFAULT_POST_HTML: &str = include_str!("../templates/post.html");

fn is_template_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("html" | "htm" | "jinja" | "j2")
    )
}

fn load_templates_recursive(
    root: &Path,
    dir: &Path,
    env: &mut Environment<'static>,
    loaded: &mut HashSet<String>,
) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .with_context(|| format!("failed to read templates directory '{}'", dir.display()))?
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("failed to iterate templates directory '{}'", dir.display()))?;
    entries.sort_by_key(|e| e.path());

    for entry in entries {
        let path = entry.path();
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();
        if name_str.starts_with('.') || name_str.ends_with('~') {
            continue;
        }

        if path.is_dir() {
            load_templates_recursive(root, &path, env, loaded)?;
        } else if path.is_file() && is_template_file(&path) {
            let rel = path.strip_prefix(root).with_context(|| {
                format!(
                    "failed to compute relative template path for '{}'",
                    path.display()
                )
            })?;
            let template_name = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            let source = fs::read_to_string(&path)
                .with_context(|| format!("failed to read template '{}'", path.display()))?;
            env.add_template_owned(template_name.clone(), source)
                .with_context(|| format!("failed to compile template '{}'", template_name))?;
            loaded.insert(template_name);
        }
    }

    Ok(())
}

impl Renderer {
    pub fn new(templates_dir: impl AsRef<Path>) -> Result<Self> {
        let templates_dir = templates_dir.as_ref();
        let mut env = Environment::new();
        let mut loaded = HashSet::new();

        if templates_dir.exists() {
            load_templates_recursive(templates_dir, templates_dir, &mut env, &mut loaded)?;
        }

        let defaults = [
            ("base.html", DEFAULT_BASE_HTML),
            ("blog_index.html", DEFAULT_BLOG_INDEX_HTML),
            ("post.html", DEFAULT_POST_HTML),
        ];

        for (name, builtin) in defaults {
            if !loaded.contains(name) {
                env.add_template_owned(name.to_string(), builtin.to_string())
                    .with_context(|| format!("failed to compile built-in template '{}'", name))?;
            }
        }

        Ok(Self { env })
    }

    pub fn has_template(&self, name: &str) -> bool {
        self.env.get_template(name).is_ok()
    }

    pub fn render_blog_index(
        &self,
        cfg: &Config,
        lang: Lang,
        posts: &[Post],
        data: &toml::Table,
    ) -> Result<String> {
        let tmpl = self.env.get_template("blog_index.html")?;
        let is_pt = lang == Lang::PtBr;

        let (
            root_prefix,
            lang_prefix,
            language_switch_href,
            hreflang_en,
            hreflang_pt,
            rel_path,
            og_description,
            og_locale,
        ) = match lang {
            Lang::En => (
                "",
                "",
                "pt-br/blog.html",
                "blog.html",
                "pt-br/blog.html",
                "blog.html",
                &cfg.subtitle_en,
                "en_US",
            ),
            Lang::PtBr => (
                "../",
                "",
                "../blog.html",
                "../blog.html",
                "blog.html",
                "pt-br/blog.html",
                &cfg.subtitle_pt,
                "pt_BR",
            ),
        };

        let page_title = format!("Blog - {}", cfg.site_title);
        let url_path = Config::clean_url_path(rel_path);
        let og_url = cfg.absolute_page_url(rel_path);
        let canonical_url = cfg.canonical_url(rel_path);
        let abs_hreflang_en = cfg.absolute_page_url("blog.html");
        let abs_hreflang_pt = cfg.absolute_page_url("pt-br/blog.html");
        let og_image = cfg
            .default_og_image
            .as_deref()
            .map(|img| cfg.absolute_url(img));
        let twitter_card = if og_image.is_some() {
            "summary_large_image"
        } else {
            "summary"
        };

        let variants = cfg.variant_infos();
        let html = tmpl.render(context! {
            lang_code => lang.code(),
            is_pt => is_pt,
            page_title => &page_title,
            site_title => &cfg.site_title,
            author => &cfg.author,
            base_url => &cfg.base_url,
            subtitle_en => &cfg.subtitle_en,
            subtitle_pt => &cfg.subtitle_pt,
            footer_text => &cfg.footer_text,
            blog_enabled => cfg.blog_enabled,
            variant => &cfg.active_variant,
            variants => variants,
            extra => &cfg.extra,
            og_type => "website",
            og_title => &page_title,
            og_description => og_description,
            og_url => og_url,
            canonical_url => canonical_url,
            og_locale => og_locale,
            og_image => og_image,
            twitter_card => twitter_card,
            root_prefix => root_prefix,
            lang_prefix => lang_prefix,
            rel_path => rel_path,
            url_path => url_path,
            has_translation => true,
            language_switch_href => language_switch_href,
            hreflang_en => hreflang_en,
            hreflang_pt => hreflang_pt,
            abs_hreflang_en => abs_hreflang_en,
            abs_hreflang_pt => abs_hreflang_pt,
            posts => posts,
            data => data,
        })?;

        Ok(html)
    }

    pub fn render_post(&self, cfg: &Config, post: &Post, data: &toml::Table) -> Result<String> {
        let tmpl = self.env.get_template("post.html")?;
        let is_pt = post.lang == Lang::PtBr;
        let page_title = format!("{} - {}", post.meta.title, cfg.site_title);
        let og_locale = if is_pt { "pt_BR" } else { "en_US" };
        let og_url = cfg.absolute_page_url(&post.rel_path);
        let canonical_url = cfg.canonical_url(&post.rel_path);
        let abs_hreflang_en = cfg.absolute_page_url(&post.en_rel_path);
        let abs_hreflang_pt = cfg.absolute_page_url(&post.pt_rel_path);
        let og_image = post
            .meta
            .image
            .as_deref()
            .or(cfg.default_og_image.as_deref())
            .map(|img| cfg.absolute_url(img));
        let twitter_card = if og_image.is_some() {
            "summary_large_image"
        } else {
            "summary"
        };

        let variants = cfg.variant_infos();
        let html = tmpl.render(context! {
            lang_code => post.lang.code(),
            is_pt => is_pt,
            page_title => &page_title,
            site_title => &cfg.site_title,
            author => &cfg.author,
            base_url => &cfg.base_url,
            subtitle_en => &cfg.subtitle_en,
            subtitle_pt => &cfg.subtitle_pt,
            footer_text => &cfg.footer_text,
            blog_enabled => cfg.blog_enabled,
            variant => &cfg.active_variant,
            variants => variants,
            extra => &cfg.extra,
            og_type => "article",
            og_title => &post.meta.title,
            og_description => &post.meta.summary,
            og_url => og_url,
            canonical_url => canonical_url,
            og_locale => og_locale,
            og_image => og_image,
            twitter_card => twitter_card,
            root_prefix => &post.root_prefix,
            lang_prefix => &post.lang_prefix,
            rel_path => &post.rel_path,
            url_path => &post.url_path,
            has_translation => post.has_translation,
            language_switch_href => &post.language_switch_href,
            hreflang_en => &post.hreflang_en,
            hreflang_pt => &post.hreflang_pt,
            abs_hreflang_en => abs_hreflang_en,
            abs_hreflang_pt => abs_hreflang_pt,
            post => post,
            data => data,
        })?;

        Ok(html)
    }

    pub fn render_page(
        &self,
        cfg: &Config,
        page: &Page,
        posts: &[Post],
        data: &toml::Table,
    ) -> Result<String> {
        let tmpl = self
            .env
            .get_template(&page.meta.template)
            .with_context(|| {
                format!(
                    "template '{}' referenced by page '{}' not found",
                    page.meta.template, page.rel_path
                )
            })?;
        let is_pt = page.lang == Lang::PtBr;
        let og_locale = if is_pt { "pt_BR" } else { "en_US" };
        let og_type = page.meta.og_type.as_deref().unwrap_or("website");
        let og_description = page.meta.description.as_deref().unwrap_or(if is_pt {
            &cfg.subtitle_pt
        } else {
            &cfg.subtitle_en
        });
        let og_url = cfg.absolute_page_url(&page.rel_path);
        let canonical_url = cfg.canonical_url(&page.rel_path);
        let abs_hreflang_en = cfg.absolute_page_url(&page.en_rel_path);
        let abs_hreflang_pt = cfg.absolute_page_url(&page.pt_rel_path);
        let og_image = page
            .meta
            .image
            .as_deref()
            .or(cfg.default_og_image.as_deref())
            .map(|img| cfg.absolute_url(img));
        let twitter_card = if og_image.is_some() {
            "summary_large_image"
        } else {
            "summary"
        };

        let variants = cfg.variant_infos();
        let html = tmpl.render(context! {
            lang_code => page.lang.code(),
            is_pt => is_pt,
            page_title => &page.meta.title,
            site_title => &cfg.site_title,
            author => &cfg.author,
            base_url => &cfg.base_url,
            subtitle_en => &cfg.subtitle_en,
            subtitle_pt => &cfg.subtitle_pt,
            footer_text => &cfg.footer_text,
            blog_enabled => cfg.blog_enabled,
            variant => &cfg.active_variant,
            variants => variants,
            extra => &cfg.extra,
            og_type => og_type,
            og_title => &page.meta.title,
            og_description => og_description,
            og_url => og_url,
            canonical_url => canonical_url,
            og_locale => og_locale,
            og_image => og_image,
            twitter_card => twitter_card,
            root_prefix => &page.root_prefix,
            lang_prefix => &page.lang_prefix,
            rel_path => &page.rel_path,
            url_path => &page.url_path,
            has_translation => page.has_translation,
            language_switch_href => &page.language_switch_href,
            hreflang_en => &page.hreflang_en,
            hreflang_pt => &page.hreflang_pt,
            abs_hreflang_en => abs_hreflang_en,
            abs_hreflang_pt => abs_hreflang_pt,
            page => page,
            posts => posts,
            data => data,
        })?;

        Ok(html)
    }

    pub fn write_site(&self, cfg: &Config, index: &SiteIndex, data: &toml::Table) -> Result<()> {
        let out_dir = &cfg.output_dir;

        if out_dir.exists() && is_safe_output_dir_to_clean(cfg) {
            clean_dir_contents(out_dir)?;
        }

        fs::create_dir_all(out_dir)
            .with_context(|| format!("failed to create directory '{}'", out_dir.display()))?;

        copy_static_dirs(cfg)?;

        if cfg.blog_enabled {
            let en_blog_dir = out_dir.join("blog");
            let pt_dir = out_dir.join("pt-br");
            let pt_blog_dir = pt_dir.join("blog");

            fs::create_dir_all(&en_blog_dir).with_context(|| {
                format!("failed to create directory '{}'", en_blog_dir.display())
            })?;
            fs::create_dir_all(&pt_blog_dir).with_context(|| {
                format!("failed to create directory '{}'", pt_blog_dir.display())
            })?;

            // 1. Render EN blog index -> blog.html
            let en_index_html = self.render_blog_index(cfg, Lang::En, &index.en_posts, data)?;
            let en_index_path = out_dir.join("blog.html");
            fs::write(&en_index_path, en_index_html)
                .with_context(|| format!("failed to write '{}'", en_index_path.display()))?;

            // 2. Render PT-BR blog index -> pt-br/blog.html
            let pt_index_html = self.render_blog_index(cfg, Lang::PtBr, &index.pt_posts, data)?;
            let pt_index_path = pt_dir.join("blog.html");
            fs::write(&pt_index_path, pt_index_html)
                .with_context(|| format!("failed to write '{}'", pt_index_path.display()))?;

            // 3. Render EN posts -> blog/<slug>.html
            for post in &index.en_posts {
                let html = self.render_post(cfg, post, data)?;
                let dest = out_dir.join(&post.rel_path);
                fs::write(&dest, html)
                    .with_context(|| format!("failed to write '{}'", dest.display()))?;
            }

            // 4. Render PT-BR posts -> pt-br/blog/<slug>.html
            for post in &index.pt_posts {
                let html = self.render_post(cfg, post, data)?;
                let dest = out_dir.join(&post.rel_path);
                fs::write(&dest, html)
                    .with_context(|| format!("failed to write '{}'", dest.display()))?;
            }
        }

        // 5. Render EN static pages
        for page in &index.en_pages {
            let html = self.render_page(cfg, page, &index.en_posts, data)?;
            let dest = out_dir.join(&page.rel_path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).with_context(|| {
                    format!("failed to create directory '{}'", parent.display())
                })?;
            }
            fs::write(&dest, html)
                .with_context(|| format!("failed to write '{}'", dest.display()))?;
        }

        // 6. Render PT-BR static pages
        for page in &index.pt_pages {
            let html = self.render_page(cfg, page, &index.pt_posts, data)?;
            let dest = out_dir.join(&page.rel_path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).with_context(|| {
                    format!("failed to create directory '{}'", parent.display())
                })?;
            }
            fs::write(&dest, html)
                .with_context(|| format!("failed to write '{}'", dest.display()))?;
        }

        Ok(())
    }
}

fn normalize_abs_path(path: &Path) -> Option<PathBuf> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };

    let mut cur = abs.clone();
    let mut suffix = Vec::new();
    while !cur.exists() {
        let name = cur.file_name()?.to_os_string();
        suffix.push(name);
        if !cur.pop() {
            break;
        }
    }

    let mut resolved = fs::canonicalize(&cur).unwrap_or(cur);
    for part in suffix.into_iter().rev() {
        resolved.push(part);
    }
    Some(resolved)
}

/// Returns true only when `cfg.output_dir` is strictly separate from the config
/// directory and all configured source/static directories (never wiping `.` or `/`).
pub fn is_safe_output_dir_to_clean(cfg: &Config) -> bool {
    let Some(out_abs) = normalize_abs_path(&cfg.output_dir) else {
        return false;
    };

    if out_abs.parent().is_none() {
        return false;
    }

    let mut protected = vec![
        cfg.config_dir.clone(),
        cfg.content_dir.clone(),
        cfg.resolved_pages_dir(),
        cfg.data_dir.clone(),
        cfg.templates_dir.clone(),
    ];
    protected.extend(cfg.all_static_dirs());

    for src in protected {
        let Some(src_abs) = normalize_abs_path(&src) else {
            return false;
        };
        if out_abs == src_abs || src_abs.starts_with(&out_abs) {
            return false;
        }
    }

    true
}

fn clean_dir_contents(dir: &Path) -> Result<()> {
    let entries = fs::read_dir(dir)
        .with_context(|| format!("failed to read output directory '{}'", dir.display()))?;
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            fs::remove_dir_all(&path)
                .with_context(|| format!("failed to remove directory '{}'", path.display()))?;
        } else {
            fs::remove_file(&path)
                .with_context(|| format!("failed to remove file '{}'", path.display()))?;
        }
    }
    Ok(())
}

fn should_skip_static_entry(name: &str) -> bool {
    name == ".git" || name == ".DS_Store" || name == "Thumbs.db" || name.ends_with('~')
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)
        .with_context(|| format!("failed to create directory '{}'", dst.display()))?;

    let mut entries: Vec<_> = fs::read_dir(src)
        .with_context(|| format!("failed to read static directory '{}'", src.display()))?
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("failed to iterate static directory '{}'", src.display()))?;
    entries.sort_by_key(|e| e.path());

    for entry in entries {
        let src_path = entry.path();
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();
        if should_skip_static_entry(&name_str) {
            continue;
        }

        let dst_path = dst.join(&file_name);
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if src_path.is_file() {
            fs::copy(&src_path, &dst_path).with_context(|| {
                format!(
                    "failed to copy static file '{}' to '{}'",
                    src_path.display(),
                    dst_path.display()
                )
            })?;
        }
    }

    Ok(())
}

fn copy_static_dirs(cfg: &Config) -> Result<()> {
    for static_dir in cfg.all_static_dirs() {
        if !static_dir.exists() {
            bail!(
                "configured static directory '{}' does not exist",
                static_dir.display()
            );
        }
        copy_dir_recursive(&static_dir, &cfg.output_dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{Frontmatter, PageFrontmatter, RawPage, RawPost};
    use crate::site::{build_site_index, build_site_index_with_pages};
    use chrono::NaiveDate;
    use std::path::PathBuf;

    #[test]
    fn test_render_index_and_post() {
        let cfg = Config {
            site_title: "Example Author".to_string(),
            author: "Example Author".to_string(),
            base_url: "https://example.com".to_string(),
            canonical_base_url: None,
            subtitle_en: "Computer Science Blog".to_string(),
            subtitle_pt: "Blog de Ciência da Computação".to_string(),
            footer_text: "Quod erat demonstrandum.".to_string(),
            default_og_image: Some("img/default-og.png".to_string()),
            content_dir: PathBuf::from("content"),
            pages_dir: None,
            data_dir: PathBuf::from("data"),
            templates_dir: PathBuf::from("templates"),
            output_dir: PathBuf::from("dist"),
            blog_enabled: true,
            default_variant: None,
            shared_static_dirs: vec![],
            static_dirs: vec![],
            extra: toml::Table::new(),
            variants: std::collections::BTreeMap::new(),
            active_variant: None,
            config_dir: PathBuf::from("."),
        };

        let renderer = Renderer::new(&cfg.templates_dir).unwrap();
        let raw_posts = vec![
            RawPost {
                meta: Frontmatter {
                    title: "Hello Rust".to_string(),
                    slug: "hello-rust".to_string(),
                    date: NaiveDate::from_ymd_opt(2026, 11, 12).unwrap(),
                    summary: "First post in English.".to_string(),
                    image: None,
                    tags: vec!["rust".to_string()],
                    draft: false,
                },
                lang: Lang::En,
                source_path: PathBuf::from("en.md"),
                html_body: "<p>Hello world</p>".to_string(),
                reading_time_min: 1,
            },
            RawPost {
                meta: Frontmatter {
                    title: "Olá Rust".to_string(),
                    slug: "hello-rust".to_string(),
                    date: NaiveDate::from_ymd_opt(2026, 11, 12).unwrap(),
                    summary: "Primeiro post em Português.".to_string(),
                    image: Some("img/blog/ola-rust.png".to_string()),
                    tags: vec!["rust".to_string()],
                    draft: false,
                },
                lang: Lang::PtBr,
                source_path: PathBuf::from("pt.md"),
                html_body: "<p>Olá mundo</p>".to_string(),
                reading_time_min: 1,
            },
        ];

        let index = build_site_index(raw_posts, false);
        let empty_data = toml::Table::new();

        let en_index_html = renderer
            .render_blog_index(&cfg, Lang::En, &index.en_posts, &empty_data)
            .unwrap();
        assert!(en_index_html.contains("Hello Rust"));
        assert!(en_index_html.contains("Example Author"));
        assert!(en_index_html.contains("Computer Science Blog"));
        assert!(en_index_html.contains(r#"href="blog/hello-rust.html""#));
        assert!(en_index_html.contains(r#"href="pt-br/blog.html""#));
        assert!(
            en_index_html
                .contains(r#"<meta property="og:url" content="https://example.com/blog.html">"#)
        );
        assert!(en_index_html.contains(
            r#"<meta property="og:image" content="https://example.com/img/default-og.png">"#
        ));
        assert!(
            en_index_html
                .contains(r#"<link rel="canonical" href="https://example.com/blog.html">"#)
        );
        assert!(en_index_html.contains(
            r#"<link rel="alternate" hreflang="pt-BR" href="https://example.com/pt-br/blog.html">"#
        ));

        let pt_post_html = renderer
            .render_post(&cfg, &index.pt_posts[0], &empty_data)
            .unwrap();
        assert!(pt_post_html.contains("Olá Rust"));
        assert!(pt_post_html.contains("Blog de Ciência da Computação"));
        assert!(pt_post_html.contains(r#"href="../../style.css""#));
        assert!(pt_post_html.contains(r#"href="../../blog/hello-rust.html""#));
        assert!(pt_post_html.contains(r#"href="../blog.html""#));
        assert!(pt_post_html.contains(r#"<meta property="og:type" content="article">"#));
        assert!(pt_post_html.contains(
            r#"<meta property="og:url" content="https://example.com/pt-br/blog/hello-rust.html">"#
        ));
        assert!(pt_post_html.contains(
            r#"<meta property="og:image" content="https://example.com/img/blog/ola-rust.png">"#
        ));
        assert!(
            pt_post_html.contains(r#"<meta name="twitter:card" content="summary_large_image">"#)
        );
    }

    #[test]
    fn test_render_bilingual_pages_with_data_and_canonical() {
        let tmp = std::env::temp_dir().join(format!("daydream_test_pages_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(
            tmp.join("home.html"),
            r#"<html lang="{{ lang_code }}"><head><title>{{ page_title }}</title><link rel="canonical" href="{{ canonical_url | safe }}"><link rel="alternate" hreflang="en" href="{{ abs_hreflang_en | safe }}"><link rel="alternate" hreflang="pt-BR" href="{{ abs_hreflang_pt | safe }}"></head><body><a href="{{ language_switch_href | safe }}">lang</a><main>{{ page.html_body | safe }}</main><ul>{% for p in data.projects.items %}<li>{{ p.name }}</li>{% endfor %}</ul><span>{{ url_path | safe }}</span></body></html>"#,
        )
        .unwrap();

        let cfg = Config {
            site_title: "Example Author".to_string(),
            author: "Example Author".to_string(),
            base_url: "https://workbench.example.com".to_string(),
            canonical_base_url: Some("https://example.com".to_string()),
            subtitle_en: "EN sub".to_string(),
            subtitle_pt: "PT sub".to_string(),
            footer_text: "Footer".to_string(),
            default_og_image: None,
            content_dir: PathBuf::from("content"),
            pages_dir: None,
            data_dir: PathBuf::from("data"),
            templates_dir: tmp.clone(),
            output_dir: PathBuf::from("dist"),
            blog_enabled: false,
            default_variant: None,
            shared_static_dirs: vec![],
            static_dirs: vec![],
            extra: toml::Table::new(),
            variants: std::collections::BTreeMap::new(),
            active_variant: Some("workbench".to_string()),
            config_dir: PathBuf::from("."),
        };

        let raw_pages = vec![
            RawPage {
                meta: PageFrontmatter {
                    title: "Home EN".to_string(),
                    output: Some("index.html".to_string()),
                    template: "home.html".to_string(),
                    description: Some("English home".to_string()),
                    image: None,
                    og_type: None,
                    draft: false,
                    extra: toml::Table::new(),
                },
                output: "index.html".to_string(),
                lang: Lang::En,
                source_path: PathBuf::from("index.md"),
                html_body: "<p>About EN</p>".to_string(),
            },
            RawPage {
                meta: PageFrontmatter {
                    title: "Início PT".to_string(),
                    output: Some("index.html".to_string()),
                    template: "home.html".to_string(),
                    description: Some("Casa PT".to_string()),
                    image: None,
                    og_type: None,
                    draft: false,
                    extra: toml::Table::new(),
                },
                output: "index.html".to_string(),
                lang: Lang::PtBr,
                source_path: PathBuf::from("pt-br/index.md"),
                html_body: "<p>Sobre PT</p>".to_string(),
            },
        ];

        let data: toml::Table = toml::from_str(
            r#"
            [projects]
            items = [{ name = "Halta" }, { name = "Daydream" }]
            "#,
        )
        .unwrap();

        let index = build_site_index_with_pages(vec![], raw_pages, false);
        let renderer = Renderer::new(&tmp).unwrap();

        let en_html = renderer
            .render_page(&cfg, &index.en_pages[0], &index.en_posts, &data)
            .unwrap();
        assert!(en_html.contains(r#"<link rel="canonical" href="https://example.com/">"#));
        assert!(en_html.contains(
            r#"<link rel="alternate" hreflang="en" href="https://workbench.example.com/">"#
        ));
        assert!(en_html.contains(
            r#"<link rel="alternate" hreflang="pt-BR" href="https://workbench.example.com/pt-br/">"#
        ));
        assert!(en_html.contains(r#"<a href="pt-br/index.html">lang</a>"#));
        assert!(en_html.contains("<li>Halta</li><li>Daydream</li>"));

        let pt_html = renderer
            .render_page(&cfg, &index.pt_pages[0], &index.pt_posts, &data)
            .unwrap();
        assert!(pt_html.contains(r#"<link rel="canonical" href="https://example.com/pt-br/">"#));
        assert!(pt_html.contains(r#"<a href="../index.html">lang</a>"#));
        assert!(pt_html.contains("<span>pt-br/</span>"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_load_custom_templates_and_partials() {
        let tmp =
            std::env::temp_dir().join(format!("daydream_test_templates_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("partials")).unwrap();
        fs::write(
            tmp.join("partials/badge.html"),
            r#"<span class="badge">{{ label }}</span>"#,
        )
        .unwrap();
        fs::write(
            tmp.join("custom.html"),
            r#"<div>{% include "partials/badge.html" %}</div>"#,
        )
        .unwrap();

        let renderer = Renderer::new(&tmp).unwrap();
        assert!(renderer.has_template("base.html"));
        assert!(renderer.has_template("blog_index.html"));
        assert!(renderer.has_template("post.html"));
        assert!(renderer.has_template("custom.html"));
        assert!(renderer.has_template("partials/badge.html"));

        let rendered = renderer
            .env
            .get_template("custom.html")
            .unwrap()
            .render(context! { label => "ok" })
            .unwrap();
        assert_eq!(rendered, r#"<div><span class="badge">ok</span></div>"#);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_write_site_copies_static_cleans_dist_and_respects_blog_enabled() {
        let tmp = std::env::temp_dir().join(format!("daydream_test_static_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let shared = tmp.join("shared");
        let variant_static = tmp.join("variants/workbench/static");
        let templates = tmp.join("variants/workbench/templates");
        let out_dir = tmp.join("dist/workbench");

        fs::create_dir_all(shared.join("fonts")).unwrap();
        fs::create_dir_all(variant_static.join("img/workbench")).unwrap();
        fs::create_dir_all(&templates).unwrap();
        fs::create_dir_all(&out_dir).unwrap();

        fs::write(shared.join("fonts/font.woff2"), b"font-bytes").unwrap();
        fs::write(shared.join("override.txt"), "from-shared").unwrap();
        fs::write(variant_static.join("override.txt"), "from-variant").unwrap();
        fs::write(variant_static.join("_redirects"), "/old /new 301\n").unwrap();
        fs::write(variant_static.join("img/workbench/duck.webp"), b"duck").unwrap();
        fs::write(out_dir.join("stale.html"), "should-be-cleaned").unwrap();
        fs::write(
            templates.join("home.html"),
            r#"<a href="{{ variants.classic.base_url | safe }}/{{ url_path | safe }}">{{ variant }}</a>"#,
        )
        .unwrap();

        let config_path = tmp.join("daydream.toml");
        fs::write(
            &config_path,
            r#"
            site_title = "Lucas"
            author = "Lucas"
            base_url = "https://lucastslv.com"
            canonical_base_url = "https://lucastslv.com"
            shared_static_dirs = ["shared"]

            [variants.classic]
            base_url = "https://lucastslv.com"
            output_dir = "dist/classic"
            blog_enabled = true

            [variants.workbench]
            base_url = "https://workbench.lucastslv.com"
            templates_dir = "variants/workbench/templates"
            static_dirs = ["variants/workbench/static"]
            output_dir = "dist/workbench"
            blog_enabled = false
            "#,
        )
        .unwrap();

        let base_cfg = Config::load(&config_path).unwrap();
        assert!(!is_safe_output_dir_to_clean(&base_cfg));

        let wb_cfg = base_cfg.resolve_variant("workbench").unwrap();
        assert!(is_safe_output_dir_to_clean(&wb_cfg));

        let raw_pages = vec![RawPage {
            meta: PageFrontmatter {
                title: "Home".to_string(),
                output: Some("index.html".to_string()),
                template: "home.html".to_string(),
                description: None,
                image: None,
                og_type: None,
                draft: false,
                extra: toml::Table::new(),
            },
            output: "index.html".to_string(),
            lang: Lang::En,
            source_path: PathBuf::from("index.md"),
            html_body: String::new(),
        }];
        let index = build_site_index_with_pages(vec![], raw_pages, false);
        let renderer = Renderer::new(&wb_cfg.templates_dir).unwrap();
        renderer
            .write_site(&wb_cfg, &index, &toml::Table::new())
            .unwrap();

        assert!(!out_dir.join("stale.html").exists());
        assert!(!out_dir.join("blog.html").exists());
        assert!(out_dir.join("fonts/font.woff2").exists());
        assert!(out_dir.join("img/workbench/duck.webp").exists());
        assert_eq!(
            fs::read_to_string(out_dir.join("_redirects")).unwrap(),
            "/old /new 301\n"
        );
        assert_eq!(
            fs::read_to_string(out_dir.join("override.txt")).unwrap(),
            "from-variant"
        );
        assert_eq!(
            fs::read_to_string(out_dir.join("index.html")).unwrap(),
            r#"<a href="https://lucastslv.com/">workbench</a>"#
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
