use std::collections::HashSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use minijinja::{Environment, context};

use crate::config::Config;
use crate::content::Lang;
use crate::site::{Post, SiteIndex};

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

    pub fn render_blog_index(&self, cfg: &Config, lang: Lang, posts: &[Post]) -> Result<String> {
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
        let og_url = cfg.absolute_url(rel_path);
        let og_image = cfg
            .default_og_image
            .as_deref()
            .map(|img| cfg.absolute_url(img));
        let twitter_card = if og_image.is_some() {
            "summary_large_image"
        } else {
            "summary"
        };

        let html = tmpl.render(context! {
            lang_code => lang.code(),
            is_pt => is_pt,
            page_title => &page_title,
            site_title => &cfg.site_title,
            base_url => &cfg.base_url,
            subtitle_en => &cfg.subtitle_en,
            subtitle_pt => &cfg.subtitle_pt,
            footer_text => &cfg.footer_text,
            og_type => "website",
            og_title => &page_title,
            og_description => og_description,
            og_url => og_url,
            og_locale => og_locale,
            og_image => og_image,
            twitter_card => twitter_card,
            root_prefix => root_prefix,
            lang_prefix => lang_prefix,
            language_switch_href => language_switch_href,
            hreflang_en => hreflang_en,
            hreflang_pt => hreflang_pt,
            posts => posts,
        })?;

        Ok(html)
    }

    pub fn render_post(&self, cfg: &Config, post: &Post) -> Result<String> {
        let tmpl = self.env.get_template("post.html")?;
        let is_pt = post.lang == Lang::PtBr;
        let page_title = format!("{} - {}", post.meta.title, cfg.site_title);
        let og_locale = if is_pt { "pt_BR" } else { "en_US" };
        let og_url = cfg.absolute_url(&post.rel_path);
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

        let html = tmpl.render(context! {
            lang_code => post.lang.code(),
            is_pt => is_pt,
            page_title => &page_title,
            site_title => &cfg.site_title,
            base_url => &cfg.base_url,
            subtitle_en => &cfg.subtitle_en,
            subtitle_pt => &cfg.subtitle_pt,
            footer_text => &cfg.footer_text,
            og_type => "article",
            og_title => &post.meta.title,
            og_description => &post.meta.summary,
            og_url => og_url,
            og_locale => og_locale,
            og_image => og_image,
            twitter_card => twitter_card,
            root_prefix => &post.root_prefix,
            lang_prefix => &post.lang_prefix,
            language_switch_href => &post.language_switch_href,
            hreflang_en => &post.hreflang_en,
            hreflang_pt => &post.hreflang_pt,
            post => post,
        })?;

        Ok(html)
    }

    pub fn write_site(&self, cfg: &Config, index: &SiteIndex) -> Result<()> {
        let out_dir = &cfg.output_dir;
        let en_blog_dir = out_dir.join("blog");
        let pt_dir = out_dir.join("pt-br");
        let pt_blog_dir = pt_dir.join("blog");

        fs::create_dir_all(&en_blog_dir)
            .with_context(|| format!("failed to create directory '{}'", en_blog_dir.display()))?;
        fs::create_dir_all(&pt_blog_dir)
            .with_context(|| format!("failed to create directory '{}'", pt_blog_dir.display()))?;

        // 1. Render EN blog index -> blog.html
        let en_index_html = self.render_blog_index(cfg, Lang::En, &index.en_posts)?;
        let en_index_path = out_dir.join("blog.html");
        fs::write(&en_index_path, en_index_html)
            .with_context(|| format!("failed to write '{}'", en_index_path.display()))?;

        // 2. Render PT-BR blog index -> pt-br/blog.html
        let pt_index_html = self.render_blog_index(cfg, Lang::PtBr, &index.pt_posts)?;
        let pt_index_path = pt_dir.join("blog.html");
        fs::write(&pt_index_path, pt_index_html)
            .with_context(|| format!("failed to write '{}'", pt_index_path.display()))?;

        // 3. Render EN posts -> blog/<slug>.html
        for post in &index.en_posts {
            let html = self.render_post(cfg, post)?;
            let dest = out_dir.join(&post.rel_path);
            fs::write(&dest, html)
                .with_context(|| format!("failed to write '{}'", dest.display()))?;
        }

        // 4. Render PT-BR posts -> pt-br/blog/<slug>.html
        for post in &index.pt_posts {
            let html = self.render_post(cfg, post)?;
            let dest = out_dir.join(&post.rel_path);
            fs::write(&dest, html)
                .with_context(|| format!("failed to write '{}'", dest.display()))?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{Frontmatter, RawPost};
    use crate::site::build_site_index;
    use chrono::NaiveDate;
    use std::path::PathBuf;

    #[test]
    fn test_render_index_and_post() {
        let cfg = Config {
            site_title: "Example Author".to_string(),
            author: "Example Author".to_string(),
            base_url: "https://example.com".to_string(),
            subtitle_en: "Computer Science Blog".to_string(),
            subtitle_pt: "Blog de Ciência da Computação".to_string(),
            footer_text: "Quod erat demonstrandum.".to_string(),
            default_og_image: Some("img/default-og.png".to_string()),
            content_dir: PathBuf::from("content"),
            templates_dir: PathBuf::from("templates"),
            output_dir: PathBuf::from("dist"),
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

        let en_index_html = renderer
            .render_blog_index(&cfg, Lang::En, &index.en_posts)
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

        let pt_post_html = renderer.render_post(&cfg, &index.pt_posts[0]).unwrap();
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
}
