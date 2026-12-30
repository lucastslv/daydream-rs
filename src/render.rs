use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use minijinja::{Environment, UndefinedBehavior};
use serde::Serialize;

use crate::config::{Config, VariantInfo};
use crate::content::{Lang, read_sorted_entries};
use crate::site::{BilingualLinks, Page, Post};

#[derive(Debug, Clone)]
pub struct TemplateLoadError {
    pub path: PathBuf,
    pub template_name: Option<String>,
    pub message: String,
}

pub struct Renderer {
    env: Environment<'static>,
    user_templates: Vec<String>,
    builtin_fallbacks: Vec<String>,
}

/// Holds precomputed per-build context (`variants`) so rendering many pages
/// does not recompute variant metadata on every template call.
pub struct RenderSession<'a> {
    renderer: &'a Renderer,
    cfg: &'a Config,
    data: &'a toml::Table,
    variants: BTreeMap<String, VariantInfo>,
}

struct PageMeta<'a> {
    page_title: &'a str,
    og_type: &'a str,
    og_title: &'a str,
    og_description: &'a str,
    image: Option<&'a str>,
}

#[derive(Serialize)]
struct TemplateContext<'a, E: Serialize> {
    lang_code: &'static str,
    is_pt: bool,
    page_title: &'a str,
    site_title: &'a str,
    author: &'a str,
    base_url: &'a str,
    subtitle_en: &'a str,
    subtitle_pt: &'a str,
    footer_text: &'a str,
    blog_enabled: bool,
    variant: &'a Option<String>,
    variants: &'a BTreeMap<String, VariantInfo>,
    extra: &'a toml::Table,
    og_type: &'a str,
    og_title: &'a str,
    og_description: &'a str,
    og_url: String,
    canonical_url: String,
    og_locale: &'static str,
    og_image: Option<String>,
    twitter_card: &'static str,
    #[serde(flatten)]
    links: &'a BilingualLinks,
    abs_hreflang_en: String,
    abs_hreflang_pt: String,
    data: &'a toml::Table,
    #[serde(flatten)]
    specific: E,
}

#[derive(Serialize)]
struct BlogIndexExtra<'a> {
    posts: &'a [Post],
}

#[derive(Serialize)]
struct PostExtra<'a> {
    post: &'a Post,
}

#[derive(Serialize)]
struct PageExtra<'a> {
    page: &'a Page,
    posts: &'a [Post],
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
    errors: &mut Vec<TemplateLoadError>,
) {
    let entries = match read_sorted_entries(dir, "templates") {
        Ok(v) => v,
        Err(err) => {
            errors.push(TemplateLoadError {
                path: dir.to_path_buf(),
                template_name: None,
                message: format!("{:#}", err),
            });
            return;
        }
    };

    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || name_str.ends_with('~') {
            continue;
        }

        if path.is_dir() {
            load_templates_recursive(root, &path, env, loaded, errors);
        } else if path.is_file() && is_template_file(&path) {
            let mut template_name = None;
            let result = (|| -> Result<String> {
                let rel = path.strip_prefix(root).with_context(|| {
                    format!(
                        "failed to compute relative template path for '{}'",
                        path.display()
                    )
                })?;
                let name = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                template_name = Some(name.clone());
                let source = fs::read_to_string(&path)
                    .with_context(|| format!("failed to read template '{}'", path.display()))?;
                env.add_template_owned(name.clone(), source)
                    .with_context(|| format!("failed to compile template '{}'", name))?;
                Ok(name)
            })();
            match result {
                Ok(name) => {
                    loaded.insert(name);
                }
                Err(err) => errors.push(TemplateLoadError {
                    path,
                    template_name,
                    message: format!("{:#}", err),
                }),
            }
        }
    }
}

impl Renderer {
    pub fn new(templates_dir: impl AsRef<Path>) -> Result<Self> {
        let (renderer, errors) = Self::new_collecting(templates_dir);
        if let Some(err) = errors.into_iter().next() {
            bail!("{}", err.message);
        }
        Ok(renderer)
    }

    pub fn new_collecting(templates_dir: impl AsRef<Path>) -> (Self, Vec<TemplateLoadError>) {
        let templates_dir = templates_dir.as_ref();
        let mut env = Environment::new();
        env.set_undefined_behavior(UndefinedBehavior::SemiStrict);
        let mut loaded = HashSet::new();
        let mut errors = Vec::new();

        if templates_dir.exists() {
            load_templates_recursive(
                templates_dir,
                templates_dir,
                &mut env,
                &mut loaded,
                &mut errors,
            );
        }

        let defaults = [
            ("base.html", DEFAULT_BASE_HTML),
            ("blog_index.html", DEFAULT_BLOG_INDEX_HTML),
            ("post.html", DEFAULT_POST_HTML),
        ];

        let mut builtin_fallbacks = Vec::new();
        for (name, builtin) in defaults {
            if !loaded.contains(name) {
                if let Err(err) = env.add_template_owned(name.to_string(), builtin.to_string()) {
                    errors.push(TemplateLoadError {
                        path: PathBuf::from(name),
                        template_name: Some(name.to_string()),
                        message: format!("failed to compile built-in template '{}': {}", name, err),
                    });
                } else {
                    builtin_fallbacks.push(name.to_string());
                }
            }
        }

        let mut user_templates: Vec<String> = loaded.into_iter().collect();
        user_templates.sort();

        (
            Self {
                env,
                user_templates,
                builtin_fallbacks,
            },
            errors,
        )
    }

    pub fn user_templates(&self) -> &[String] {
        &self.user_templates
    }

    pub fn builtin_fallbacks(&self) -> &[String] {
        &self.builtin_fallbacks
    }

    pub fn has_template(&self, name: &str) -> bool {
        self.env.get_template(name).is_ok()
    }

    pub fn session<'a>(&'a self, cfg: &'a Config, data: &'a toml::Table) -> RenderSession<'a> {
        RenderSession {
            renderer: self,
            cfg,
            data,
            variants: cfg.variant_infos(),
        }
    }

    pub fn render_blog_index(
        &self,
        cfg: &Config,
        lang: Lang,
        posts: &[Post],
        data: &toml::Table,
    ) -> Result<String> {
        self.session(cfg, data).render_blog_index(lang, posts)
    }

    pub fn render_post(&self, cfg: &Config, post: &Post, data: &toml::Table) -> Result<String> {
        self.session(cfg, data).render_post(post)
    }

    pub fn render_page(
        &self,
        cfg: &Config,
        page: &Page,
        posts: &[Post],
        data: &toml::Table,
    ) -> Result<String> {
        self.session(cfg, data).render_page(page, posts)
    }
}

impl<'a> RenderSession<'a> {
    fn render_document<E: Serialize>(
        &self,
        template_name: &str,
        missing_template_context: Option<&str>,
        lang: Lang,
        links: &BilingualLinks,
        meta: PageMeta<'_>,
        specific: E,
    ) -> Result<String> {
        let tmpl = match missing_template_context {
            Some(page_rel) => self
                .renderer
                .env
                .get_template(template_name)
                .with_context(|| {
                    format!(
                        "template '{}' referenced by page '{}' not found",
                        template_name, page_rel
                    )
                })?,
            None => self.renderer.env.get_template(template_name)?,
        };

        let is_pt = lang == Lang::PtBr;
        let og_locale = if is_pt { "pt_BR" } else { "en_US" };
        let og_url = self.cfg.absolute_page_url(&links.rel_path);
        let canonical_url = self.cfg.canonical_url(&links.rel_path);
        let abs_hreflang_en = self.cfg.absolute_page_url(&links.en_rel_path);
        let abs_hreflang_pt = self.cfg.absolute_page_url(&links.pt_rel_path);
        let og_image = meta
            .image
            .or(self.cfg.default_og_image.as_deref())
            .map(|img| self.cfg.absolute_url(img));
        let twitter_card = if og_image.is_some() {
            "summary_large_image"
        } else {
            "summary"
        };

        let ctx = TemplateContext {
            lang_code: lang.code(),
            is_pt,
            page_title: meta.page_title,
            site_title: &self.cfg.site_title,
            author: &self.cfg.author,
            base_url: &self.cfg.base_url,
            subtitle_en: &self.cfg.subtitle_en,
            subtitle_pt: &self.cfg.subtitle_pt,
            footer_text: &self.cfg.footer_text,
            blog_enabled: self.cfg.blog_enabled,
            variant: &self.cfg.active_variant,
            variants: &self.variants,
            extra: &self.cfg.extra,
            og_type: meta.og_type,
            og_title: meta.og_title,
            og_description: meta.og_description,
            og_url,
            canonical_url,
            og_locale,
            og_image,
            twitter_card,
            links,
            abs_hreflang_en,
            abs_hreflang_pt,
            data: self.data,
            specific,
        };

        Ok(tmpl.render(ctx)?)
    }

    pub fn render_blog_index(&self, lang: Lang, posts: &[Post]) -> Result<String> {
        let links = BilingualLinks::resolve(lang, "blog.html", true, true, "blog.html");
        let page_title = format!("Blog - {}", self.cfg.site_title);
        let og_description = match lang {
            Lang::En => &self.cfg.subtitle_en,
            Lang::PtBr => &self.cfg.subtitle_pt,
        };

        self.render_document(
            "blog_index.html",
            None,
            lang,
            &links,
            PageMeta {
                page_title: &page_title,
                og_type: "website",
                og_title: &page_title,
                og_description,
                image: None,
            },
            BlogIndexExtra { posts },
        )
    }

    pub fn render_post(&self, post: &Post) -> Result<String> {
        let page_title = format!("{} - {}", post.meta.title, self.cfg.site_title);

        self.render_document(
            "post.html",
            None,
            post.lang,
            &post.links,
            PageMeta {
                page_title: &page_title,
                og_type: "article",
                og_title: &post.meta.title,
                og_description: &post.meta.summary,
                image: post.meta.image.as_deref(),
            },
            PostExtra { post },
        )
    }

    pub fn render_page(&self, page: &Page, posts: &[Post]) -> Result<String> {
        let og_type = page.meta.og_type.as_deref().unwrap_or("website");
        let og_description = page.meta.description.as_deref().unwrap_or(match page.lang {
            Lang::En => &self.cfg.subtitle_en,
            Lang::PtBr => &self.cfg.subtitle_pt,
        });

        self.render_document(
            &page.meta.template,
            Some(&page.links.rel_path),
            page.lang,
            &page.links,
            PageMeta {
                page_title: &page.meta.title,
                og_type,
                og_title: &page.meta.title,
                og_description,
                image: page.meta.image.as_deref(),
            },
            PageExtra { page, posts },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minijinja::context;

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
    fn test_undefined_template_variable_errors_but_optional_if_allowed() {
        let tmp = std::env::temp_dir().join(format!(
            "daydream_test_templates_strict_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("typo.html"), r#"<p>{{ missing_var }}</p>"#).unwrap();
        fs::write(
            tmp.join("optional.html"),
            r#"{% if extra.cta %}<p>{{ extra.cta }}</p>{% else %}<p>none</p>{% endif %}"#,
        )
        .unwrap();

        let renderer = Renderer::new(&tmp).unwrap();

        assert!(
            renderer
                .env
                .get_template("typo.html")
                .unwrap()
                .render(context! {})
                .is_err()
        );

        let rendered = renderer
            .env
            .get_template("optional.html")
            .unwrap()
            .render(context! { extra => context! {} })
            .unwrap();
        assert_eq!(rendered, "<p>none</p>");

        let _ = fs::remove_dir_all(&tmp);
    }
}
