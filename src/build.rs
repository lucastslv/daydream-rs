use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::config::Config;
use crate::content::{self, Lang};
use crate::render::Renderer;
use crate::site::{self, SiteIndex};

pub fn build_target(cfg: &Config, drafts: bool) -> Result<SiteIndex> {
    let raw_posts = if cfg.blog_enabled {
        content::load_all_posts(&cfg.content_dir)?
    } else {
        Vec::new()
    };
    let raw_pages = content::load_all_pages(cfg.resolved_pages_dir())?;
    let data = content::load_data_dir(&cfg.data_dir)?;
    let index = site::build_site_index_with_pages(raw_posts, raw_pages, drafts)?;
    let renderer = Renderer::new(&cfg.templates_dir)?;
    write_site(&renderer, cfg, &index, &data)?;
    Ok(index)
}

pub fn build_site_targets(
    config_path: &Path,
    variant: Option<&str>,
    build_all: bool,
    drafts: bool,
) -> Result<Vec<(Config, SiteIndex)>> {
    let base_cfg = Config::load(config_path)?;
    let targets = base_cfg.resolve_build_targets(variant, build_all)?;
    let mut built = Vec::with_capacity(targets.len());
    for cfg in targets {
        let index = build_target(&cfg, drafts)?;
        built.push((cfg, index));
    }
    Ok(built)
}

pub fn build_site_for_serve(
    config_path: &Path,
    variant: Option<&str>,
    drafts: bool,
) -> Result<(Config, SiteIndex)> {
    let base_cfg = Config::load(config_path)?;
    let cfg = base_cfg.resolve_serve_target(variant)?;
    let index = build_target(&cfg, drafts)?;
    Ok((cfg, index))
}

pub fn write_site(
    renderer: &Renderer,
    cfg: &Config,
    index: &SiteIndex,
    data: &toml::Table,
) -> Result<()> {
    validate_output_collisions(cfg, index)?;

    let out_dir = &cfg.output_dir;

    if out_dir.exists() && is_safe_output_dir_to_clean(cfg) {
        clean_dir_contents(out_dir)?;
    }

    fs::create_dir_all(out_dir)
        .with_context(|| format!("failed to create directory '{}'", out_dir.display()))?;

    copy_static_dirs(cfg)?;

    let session = renderer.session(cfg, data);
    let lang_groups = [
        (Lang::En, "blog.html", &index.en_posts, &index.en_pages),
        (
            Lang::PtBr,
            "pt-br/blog.html",
            &index.pt_posts,
            &index.pt_pages,
        ),
    ];

    if cfg.blog_enabled {
        for dir in [out_dir.join("blog"), out_dir.join("pt-br/blog")] {
            fs::create_dir_all(&dir)
                .with_context(|| format!("failed to create directory '{}'", dir.display()))?;
        }

        for &(lang, index_rel, posts, _) in &lang_groups {
            let index_html = session.render_blog_index(lang, posts)?;
            write_html_file(&out_dir.join(index_rel), &index_html)?;

            for post in posts {
                let html = session.render_post(post)?;
                write_html_file(&out_dir.join(&post.links.rel_path), &html)?;
            }
        }
    }

    for &(_, _, posts, pages) in &lang_groups {
        for page in pages {
            let html = session.render_page(page, posts)?;
            write_html_file(&out_dir.join(&page.links.rel_path), &html)?;
        }
    }

    Ok(())
}

fn validate_output_collisions(cfg: &Config, index: &SiteIndex) -> Result<()> {
    let mut reserved: HashSet<&str> = HashSet::new();
    if cfg.blog_enabled {
        reserved.insert("blog.html");
        reserved.insert("pt-br/blog.html");
        for post in index.en_posts.iter().chain(index.pt_posts.iter()) {
            reserved.insert(&post.links.rel_path);
        }
    }

    for page in index.en_pages.iter().chain(index.pt_pages.iter()) {
        if reserved.contains(page.links.rel_path.as_str()) {
            bail!(
                "output path collision: static page '{}' writes to '{}', which conflicts with generated blog output",
                page.meta.title,
                page.links.rel_path
            );
        }
    }

    Ok(())
}

fn write_html_file(dest: &Path, html: &str) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create directory '{}'", parent.display()))?;
    }
    fs::write(dest, html).with_context(|| format!("failed to write '{}'", dest.display()))
}

fn normalize_abs_path(path: &Path) -> Option<PathBuf> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };

    let mut cur = abs;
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
