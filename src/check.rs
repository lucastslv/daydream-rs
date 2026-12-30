use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Serialize;

use crate::build::{find_blog_page_collisions, is_safe_output_dir_to_clean};
use crate::config::Config;
use crate::content::{self, Lang};
use crate::render::Renderer;
use crate::site;

#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub variant: Option<String>,
    pub path: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetCheckReport {
    pub variant: Option<String>,
    pub output_dir: String,
    pub blog_enabled: bool,
    pub checked_posts: usize,
    pub checked_pages: usize,
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
}

impl TargetCheckReport {
    fn new(cfg: &Config) -> Self {
        Self {
            variant: cfg.active_variant.clone(),
            output_dir: cfg.output_dir.display().to_string(),
            blog_enabled: cfg.blog_enabled,
            checked_posts: 0,
            checked_pages: 0,
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn err(&mut self, code: &'static str, path: Option<String>, message: impl Into<String>) {
        self.errors.push(Diagnostic {
            code,
            variant: self.variant.clone(),
            path,
            message: message.into(),
        });
    }

    fn warn(&mut self, code: &'static str, path: Option<String>, message: impl Into<String>) {
        self.warnings.push(Diagnostic {
            code,
            variant: self.variant.clone(),
            path,
            message: message.into(),
        });
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckReport {
    pub ok: bool,
    pub drafts: bool,
    pub strict: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub targets: Vec<TargetCheckReport>,
}

pub fn check_site(
    config_path: &Path,
    variant: Option<&str>,
    build_all: bool,
    drafts: bool,
    strict: bool,
) -> Result<CheckReport> {
    let base_cfg = Config::load(config_path)?;
    let targets: Vec<TargetCheckReport> = base_cfg
        .resolve_build_targets(variant, build_all)?
        .iter()
        .map(|cfg| check_target(cfg, drafts))
        .collect();

    let error_count: usize = targets.iter().map(|t| t.errors.len()).sum();
    let warning_count: usize = targets.iter().map(|t| t.warnings.len()).sum();
    let ok = error_count == 0 && (!strict || warning_count == 0);

    Ok(CheckReport {
        ok,
        drafts,
        strict,
        error_count,
        warning_count,
        targets,
    })
}

fn check_target(cfg: &Config, drafts: bool) -> TargetCheckReport {
    let mut report = TargetCheckReport::new(cfg);

    for static_dir in cfg.all_static_dirs() {
        if !static_dir.exists() {
            let p = static_dir.display().to_string();
            report.err(
                "missing_static_dir",
                Some(p.clone()),
                format!("configured static directory '{}' does not exist", p),
            );
        }
    }

    let (data, data_errors) = content::load_data_dir_collecting(&cfg.data_dir);
    for e in data_errors {
        report.err("data_error", Some(e.path.display().to_string()), e.message);
    }

    let (raw_posts, post_errors) = if cfg.blog_enabled {
        content::load_all_posts_collecting(&cfg.content_dir)
    } else {
        (Vec::new(), Vec::new())
    };
    for e in post_errors {
        report.err(
            "post_frontmatter",
            Some(e.path.display().to_string()),
            e.message,
        );
    }

    let (raw_pages, page_errors) = content::load_all_pages_collecting(cfg.resolved_pages_dir());
    for e in page_errors {
        report.err(
            "page_frontmatter",
            Some(e.path.display().to_string()),
            e.message,
        );
    }

    let (dedup_posts, post_sources) = deduplicate_by_key(
        raw_posts,
        |p| (p.lang, p.meta.slug.clone()),
        |p| &p.source_path,
        "duplicate_slug",
        "post slug",
        &mut report,
    );
    let (dedup_pages, page_sources) = deduplicate_by_key(
        raw_pages,
        |p| (p.lang, p.output.clone()),
        |p| &p.source_path,
        "duplicate_page_output",
        "page output",
        &mut report,
    );

    let index =
        site::build_site_index_with_pages(dedup_posts, dedup_pages, drafts).unwrap_or_else(|err| {
            report.err("site_index", None, format!("{:#}", err));
            site::SiteIndex {
                en_posts: Vec::new(),
                pt_posts: Vec::new(),
                en_pages: Vec::new(),
                pt_pages: Vec::new(),
            }
        });

    for page in find_blog_page_collisions(cfg, &index) {
        let source = page_sources.get(&(page.lang, page.output.clone())).cloned();
        report.err(
            "output_collision",
            source,
            format!(
                "static page '{}' writes to '{}', which conflicts with generated blog output",
                page.meta.title, page.links.rel_path
            ),
        );
    }

    let (renderer, tmpl_errors) = Renderer::new_collecting(&cfg.templates_dir);
    for e in tmpl_errors {
        report.err(
            "template_compile",
            Some(e.path.display().to_string()),
            e.message,
        );
    }

    let session = renderer.session(cfg, &data);

    if cfg.blog_enabled {
        for &(lang, index_rel, posts) in &[
            (Lang::En, "blog.html", &index.en_posts),
            (Lang::PtBr, "pt-br/blog.html", &index.pt_posts),
        ] {
            if let Err(err) = session.render_blog_index(lang, posts) {
                report.err(
                    "template_render",
                    Some(index_rel.to_string()),
                    format!("failed to render {}: {:#}", index_rel, err),
                );
            }
            for post in posts {
                let source = post_sources
                    .get(&(post.lang, post.meta.slug.clone()))
                    .cloned();
                if let Err(err) = session.render_post(post) {
                    report.err(
                        "template_render",
                        source.clone(),
                        format!("failed to render post '{}': {:#}", post.links.rel_path, err),
                    );
                }
                if !post.links.has_translation {
                    report.warn(
                        "missing_translation",
                        source.clone(),
                        format!(
                            "{} post '{}' has no {} translation",
                            post.lang.dir_name(),
                            post.meta.slug,
                            other_lang(post.lang)
                        ),
                    );
                }
                if let Some(ref img) = post.meta.image {
                    check_local_asset(cfg, img, source, &mut report);
                }
            }
        }
    }

    for &(posts, pages) in &[
        (&index.en_posts, &index.en_pages),
        (&index.pt_posts, &index.pt_pages),
    ] {
        for page in pages {
            let source = page_sources.get(&(page.lang, page.output.clone())).cloned();
            if !renderer.has_template(&page.meta.template) {
                report.err(
                    "missing_template",
                    source.clone(),
                    format!(
                        "template '{}' referenced by page '{}' not found",
                        page.meta.template, page.links.rel_path
                    ),
                );
            } else if let Err(err) = session.render_page(page, posts) {
                report.err(
                    "template_render",
                    source.clone(),
                    format!("failed to render page '{}': {:#}", page.links.rel_path, err),
                );
            }
            if !page.links.has_translation {
                report.warn(
                    "missing_translation",
                    source.clone(),
                    format!(
                        "{} page '{}' has no {} translation",
                        page.lang.dir_name(),
                        page.output,
                        other_lang(page.lang)
                    ),
                );
            }
            if let Some(ref img) = page.meta.image {
                check_local_asset(cfg, img, source, &mut report);
            }
        }
    }

    if let Some(ref default_og) = cfg.default_og_image {
        check_local_asset(cfg, default_og, None, &mut report);
    }

    report.checked_posts = index.en_posts.len() + index.pt_posts.len();
    report.checked_pages = index.en_pages.len() + index.pt_pages.len();
    report
}

fn other_lang(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "pt-br",
        Lang::PtBr => "en",
    }
}

fn deduplicate_by_key<T>(
    items: Vec<T>,
    key_fn: impl Fn(&T) -> (Lang, String),
    source_fn: impl Fn(&T) -> &PathBuf,
    code: &'static str,
    label: &str,
    report: &mut TargetCheckReport,
) -> (Vec<T>, HashMap<(Lang, String), String>) {
    let mut seen: HashMap<(Lang, String), String> = HashMap::new();
    let mut kept = Vec::with_capacity(items.len());
    for item in items {
        let key = key_fn(&item);
        let src = source_fn(&item).display().to_string();
        if let Some(prev) = seen.get(&key) {
            report.err(
                code,
                Some(src),
                format!(
                    "duplicate {} '{}' for language '{}' (already defined in '{}')",
                    label,
                    key.1,
                    key.0.dir_name(),
                    prev
                ),
            );
        } else {
            seen.insert(key, src);
            kept.push(item);
        }
    }
    (kept, seen)
}

fn check_local_asset(
    cfg: &Config,
    asset: &str,
    source_path: Option<String>,
    report: &mut TargetCheckReport,
) {
    if asset.is_empty()
        || asset.starts_with("http://")
        || asset.starts_with("https://")
        || asset.starts_with("data:")
        || asset.starts_with('#')
    {
        return;
    }

    let mut clean = asset;
    while let Some(rest) = clean
        .strip_prefix("../")
        .or_else(|| clean.strip_prefix("./"))
        .or_else(|| clean.strip_prefix('/'))
    {
        clean = rest;
    }
    if clean.is_empty() {
        return;
    }

    let mut roots = cfg.all_static_dirs();
    if !is_safe_output_dir_to_clean(cfg) {
        roots.push(cfg.output_dir.clone());
    }
    if !roots.is_empty() && !roots.iter().any(|r| r.join(clean).exists()) {
        report.warn(
            "missing_asset",
            source_path,
            format!(
                "referenced local image '{}' not found in static directories",
                asset
            ),
        );
    }
}
