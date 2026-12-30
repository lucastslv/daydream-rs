use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::markdown::render_markdown;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Lang {
    En,
    PtBr,
}

impl Lang {
    pub fn code(&self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::PtBr => "pt-BR",
        }
    }

    pub fn dir_name(&self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::PtBr => "pt-br",
        }
    }

    pub fn post_root_prefix(&self) -> &'static str {
        match self {
            Lang::En => "../",
            Lang::PtBr => "../../",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Frontmatter {
    pub title: String,
    pub slug: String,
    pub date: NaiveDate,
    pub summary: String,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub draft: bool,
}

#[derive(Debug, Clone)]
pub struct LoadError {
    pub path: PathBuf,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RawPost {
    pub meta: Frontmatter,
    pub lang: Lang,
    pub source_path: PathBuf,
    pub html_body: String,
    pub reading_time_min: usize,
}

fn default_page_template() -> String {
    "page.html".to_string()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PageFrontmatter {
    pub title: String,
    #[serde(default)]
    pub output: Option<String>,
    #[serde(default = "default_page_template")]
    pub template: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub og_type: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub extra: toml::Table,
}

#[derive(Debug, Clone, Serialize)]
pub struct RawPage {
    pub meta: PageFrontmatter,
    /// Normalized output path relative to the language root (e.g. "index.html", "projects.html")
    pub output: String,
    pub lang: Lang,
    pub source_path: PathBuf,
    pub html_body: String,
}

pub fn validate_slug(slug: &str) -> Result<()> {
    let trimmed = slug.trim();
    if trimmed.is_empty() || trimmed != slug {
        bail!(
            "invalid post slug '{}': slug must be non-empty without leading or trailing whitespace",
            slug
        );
    }
    if slug.contains('/') || slug.contains('\\') || slug.chars().any(|c| c.is_control()) {
        bail!(
            "invalid post slug '{}': slug must be a single path segment without slashes or control characters",
            slug
        );
    }
    let mut components = Path::new(slug).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => bail!(
            "invalid post slug '{}': slug must be a single normal path segment",
            slug
        ),
    }
}

fn normalize_and_validate_output_path(raw: &str) -> Result<String> {
    let normalized = raw.replace('\\', "/");
    let mut trimmed = normalized.as_str();
    while let Some(rest) = trimmed
        .strip_prefix("./")
        .or_else(|| trimmed.strip_prefix('/'))
    {
        trimmed = rest;
    }
    if trimmed.is_empty() || trimmed.ends_with('/') {
        bail!(
            "invalid page output path '{}': must be a relative file path",
            raw
        );
    }
    if trimmed.chars().any(|c| c.is_control()) {
        bail!(
            "invalid page output path '{}': contains control characters",
            raw
        );
    }

    let mut segments = Vec::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(part) => segments.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!(
                    "invalid page output path '{}': path traversal and absolute prefixes are not allowed",
                    raw
                );
            }
        }
    }

    if segments.is_empty() {
        bail!(
            "invalid page output path '{}': must be a relative file path",
            raw
        );
    }

    Ok(segments.join("/"))
}

pub fn root_prefix_for_rel_path(rel_path: &str) -> String {
    let depth = rel_path.matches('/').count();
    "../".repeat(depth)
}

pub fn parse_page_str(
    input: &str,
    lang: Lang,
    source_path: PathBuf,
    default_output: &str,
) -> Result<RawPage> {
    let (fm_str, markdown_body) = split_frontmatter(input)
        .with_context(|| format!("invalid frontmatter in '{}'", source_path.display()))?;

    let mut meta: PageFrontmatter = toml::from_str(fm_str).with_context(|| {
        format!(
            "failed to parse TOML frontmatter in '{}'",
            source_path.display()
        )
    })?;

    let output =
        normalize_and_validate_output_path(meta.output.as_deref().unwrap_or(default_output))
            .with_context(|| format!("invalid output path in page '{}'", source_path.display()))?;

    let rel_path = match lang {
        Lang::En => output.clone(),
        Lang::PtBr => format!("pt-br/{}", output),
    };
    let root_prefix = root_prefix_for_rel_path(&rel_path);
    let rendered = render_markdown(markdown_body, &root_prefix);
    if meta.image.is_none() {
        meta.image = rendered.first_image;
    }

    Ok(RawPage {
        meta,
        output,
        lang,
        source_path,
        html_body: rendered.html,
    })
}

pub(crate) fn read_sorted_entries(dir: &Path, label: &str) -> Result<Vec<fs::DirEntry>> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .with_context(|| format!("failed to read {} directory '{}'", label, dir.display()))?
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("failed to iterate {} directory '{}'", label, dir.display()))?;
    entries.sort_by_key(|e| e.path());
    Ok(entries)
}

fn first_err_or<T>(value: T, errors: Vec<LoadError>) -> Result<T> {
    if let Some(err) = errors.into_iter().next() {
        bail!("{}", err.message);
    }
    Ok(value)
}

fn collect_pages_recursive(
    lang_root: &Path,
    dir: &Path,
    lang: Lang,
    pages: &mut Vec<RawPage>,
    errors: &mut Vec<LoadError>,
) {
    let entries = match read_sorted_entries(dir, "pages") {
        Ok(v) => v,
        Err(err) => {
            errors.push(LoadError {
                path: dir.to_path_buf(),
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
            collect_pages_recursive(lang_root, &path, lang, pages, errors);
        } else if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("md") {
            let parsed = (|| -> Result<RawPage> {
                let rel = path.strip_prefix(lang_root).with_context(|| {
                    format!(
                        "failed to compute relative page path for '{}'",
                        path.display()
                    )
                })?;
                let default_output = rel
                    .with_extension("html")
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                let raw = fs::read_to_string(&path)
                    .with_context(|| format!("failed to read page file '{}'", path.display()))?;
                parse_page_str(&raw, lang, path.clone(), &default_output)
            })();
            match parsed {
                Ok(page) => pages.push(page),
                Err(err) => errors.push(LoadError {
                    path,
                    message: format!("{:#}", err),
                }),
            }
        }
    }
}

pub fn load_all_pages(pages_dir: impl AsRef<Path>) -> Result<Vec<RawPage>> {
    let (pages, errors) = load_all_pages_collecting(pages_dir);
    first_err_or(pages, errors)
}

pub fn load_all_pages_collecting(pages_dir: impl AsRef<Path>) -> (Vec<RawPage>, Vec<LoadError>) {
    let pages_dir = pages_dir.as_ref();
    let mut pages = Vec::new();
    let mut errors = Vec::new();
    if !pages_dir.exists() {
        return (pages, errors);
    }

    for lang in [Lang::En, Lang::PtBr] {
        let lang_dir = pages_dir.join(lang.dir_name());
        if lang_dir.exists() {
            collect_pages_recursive(&lang_dir, &lang_dir, lang, &mut pages, &mut errors);
        }
    }

    (pages, errors)
}

fn load_data_recursive(dir: &Path, errors: &mut Vec<LoadError>) -> toml::Table {
    let mut table = toml::Table::new();
    let entries = match read_sorted_entries(dir, "data") {
        Ok(v) => v,
        Err(err) => {
            errors.push(LoadError {
                path: dir.to_path_buf(),
                message: format!("{:#}", err),
            });
            return table;
        }
    };

    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || name_str.ends_with('~') {
            continue;
        }

        let key = if path.is_dir() {
            Some(name_str.into_owned())
        } else if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("toml") {
            match path.file_stem().and_then(|s| s.to_str()) {
                Some(stem) => Some(stem.to_string()),
                None => {
                    errors.push(LoadError {
                        path: path.clone(),
                        message: format!("invalid data filename '{}'", path.display()),
                    });
                    None
                }
            }
        } else {
            None
        };

        let Some(key) = key else { continue };
        if table.contains_key(&key) {
            errors.push(LoadError {
                path,
                message: format!(
                    "duplicate data key '{}' in '{}' (colliding file and directory)",
                    key,
                    dir.display()
                ),
            });
            continue;
        }

        if path.is_dir() {
            let sub = load_data_recursive(&path, errors);
            table.insert(key, toml::Value::Table(sub));
        } else {
            let parsed = fs::read_to_string(&path)
                .with_context(|| format!("failed to read data file '{}'", path.display()))
                .and_then(|raw| {
                    toml::from_str::<toml::Value>(&raw).with_context(|| {
                        format!("failed to parse TOML data file '{}'", path.display())
                    })
                });
            match parsed {
                Ok(value) => {
                    table.insert(key, value);
                }
                Err(err) => errors.push(LoadError {
                    path,
                    message: format!("{:#}", err),
                }),
            }
        }
    }

    table
}

pub fn load_data_dir(data_dir: impl AsRef<Path>) -> Result<toml::Table> {
    let (table, errors) = load_data_dir_collecting(data_dir);
    first_err_or(table, errors)
}

pub fn load_data_dir_collecting(data_dir: impl AsRef<Path>) -> (toml::Table, Vec<LoadError>) {
    let data_dir = data_dir.as_ref();
    let mut errors = Vec::new();
    if !data_dir.exists() {
        return (toml::Table::new(), errors);
    }
    let table = load_data_recursive(data_dir, &mut errors);
    (table, errors)
}

fn collect_data_file_keys_recursive(dir: &Path, prefix: &str, keys: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.path());

    for entry in entries {
        let path = entry.path();
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();
        if name_str.starts_with('.') || name_str.ends_with('~') {
            continue;
        }
        if path.is_dir() {
            let next_prefix = if prefix.is_empty() {
                name_str.into_owned()
            } else {
                format!("{}.{}", prefix, name_str)
            };
            collect_data_file_keys_recursive(&path, &next_prefix, keys);
        } else if path.is_file()
            && path.extension().and_then(|e| e.to_str()) == Some("toml")
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        {
            let key = if prefix.is_empty() {
                stem.to_string()
            } else {
                format!("{}.{}", prefix, stem)
            };
            keys.push(key);
        }
    }
}

pub fn list_data_keys(data_dir: impl AsRef<Path>) -> Vec<String> {
    let data_dir = data_dir.as_ref();
    let mut keys = Vec::new();
    if data_dir.exists() {
        collect_data_file_keys_recursive(data_dir, "", &mut keys);
    }
    keys.sort();
    keys
}

pub fn split_frontmatter(input: &str) -> Result<(&str, &str)> {
    let trimmed = input.trim_start();
    let Some(rest) = trimmed.strip_prefix("+++") else {
        bail!("missing opening '+++' TOML frontmatter delimiter");
    };

    let Some(end_idx) = rest.find("\n+++") else {
        bail!("missing closing '+++' TOML frontmatter delimiter");
    };

    let fm_str = rest[..end_idx].trim();
    let after_delim = &rest[end_idx + 4..];
    let body = after_delim.strip_prefix('\r').unwrap_or(after_delim);
    let body = body.strip_prefix('\n').unwrap_or(body);

    Ok((fm_str, body))
}

pub fn parse_post_str(input: &str, lang: Lang, source_path: PathBuf) -> Result<RawPost> {
    let (fm_str, markdown_body) = split_frontmatter(input)
        .with_context(|| format!("invalid frontmatter in '{}'", source_path.display()))?;

    let mut meta: Frontmatter = toml::from_str(fm_str).with_context(|| {
        format!(
            "failed to parse TOML frontmatter in '{}'",
            source_path.display()
        )
    })?;

    validate_slug(&meta.slug)
        .with_context(|| format!("invalid slug in post '{}'", source_path.display()))?;

    let rendered = render_markdown(markdown_body, lang.post_root_prefix());
    if meta.image.is_none() {
        meta.image = rendered.first_image;
    }

    Ok(RawPost {
        meta,
        lang,
        source_path,
        html_body: rendered.html,
        reading_time_min: rendered.reading_time_min,
    })
}

pub fn load_post_file(path: impl AsRef<Path>, lang: Lang) -> Result<RawPost> {
    let path = path.as_ref();
    let raw = fs::read_to_string(path)
        .with_context(|| format!("failed to read post file '{}'", path.display()))?;
    parse_post_str(&raw, lang, path.to_path_buf())
}

pub fn load_all_posts(content_dir: impl AsRef<Path>) -> Result<Vec<RawPost>> {
    let (posts, errors) = load_all_posts_collecting(content_dir);
    first_err_or(posts, errors)
}

pub fn load_all_posts_collecting(content_dir: impl AsRef<Path>) -> (Vec<RawPost>, Vec<LoadError>) {
    let content_dir = content_dir.as_ref();
    let mut posts = Vec::new();
    let mut errors = Vec::new();

    for lang in [Lang::En, Lang::PtBr] {
        let lang_dir = content_dir.join(lang.dir_name());
        if !lang_dir.exists() {
            continue;
        }
        let entries = match read_sorted_entries(&lang_dir, "content") {
            Ok(v) => v,
            Err(err) => {
                errors.push(LoadError {
                    path: lang_dir,
                    message: format!("{:#}", err),
                });
                continue;
            }
        };

        for entry in entries {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("md") {
                match load_post_file(&path, lang) {
                    Ok(post) => posts.push(post),
                    Err(err) => errors.push(LoadError {
                        path,
                        message: format!("{:#}", err),
                    }),
                }
            }
        }
    }

    (posts, errors)
}

pub fn create_post_skeleton(
    content_dir: &Path,
    lang: Lang,
    slug: &str,
    title: &str,
    date_str: &str,
    draft: bool,
) -> Result<PathBuf> {
    validate_slug(slug)?;

    let dir = content_dir.join(lang.dir_name());
    fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create directory '{}'", dir.display()))?;

    let filename = format!("{}-{}.md", date_str, slug);
    let path = dir.join(filename);
    if path.exists() {
        bail!("post file '{}' already exists", path.display());
    }

    let summary_placeholder = match lang {
        Lang::En => "Short summary of the post.",
        Lang::PtBr => "Breve resumo do artigo.",
    };

    let title_toml = toml::Value::String(title.to_string());
    let slug_toml = toml::Value::String(slug.to_string());
    let date_toml = toml::Value::String(date_str.to_string());
    let summary_toml = toml::Value::String(summary_placeholder.to_string());

    let template = format!(
        r#"+++
title = {title_toml}
slug = {slug_toml}
date = {date_toml}
summary = {summary_toml}
tags = []
draft = {draft}
+++

Write your post here...
"#
    );

    fs::write(&path, template)
        .with_context(|| format!("failed to write post skeleton to '{}'", path.display()))?;

    Ok(path)
}

pub fn humanize_slug(slug: &str) -> String {
    let mut words: Vec<String> = slug
        .split('-')
        .filter(|s| !s.is_empty())
        .map(|w| w.to_string())
        .collect();
    if let Some(first) = words.first_mut() {
        let mut chars = first.chars();
        if let Some(c) = chars.next() {
            *first = c.to_uppercase().collect::<String>() + chars.as_str();
        }
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_post_frontmatter_and_body() {
        let raw = r#"+++
title = "Writing an SSG in Rust"
slug = "writing-an-ssg-in-rust"
date = "2026-11-12"
summary = "Minimalist static site generator."
tags = ["rust", "ssg"]
draft = false
+++

Hello **world**!
"#;
        let post = parse_post_str(raw, Lang::En, PathBuf::from("test.md")).unwrap();
        assert_eq!(post.meta.title, "Writing an SSG in Rust");
        assert_eq!(post.meta.slug, "writing-an-ssg-in-rust");
        assert_eq!(
            post.meta.date,
            NaiveDate::from_ymd_opt(2026, 11, 12).unwrap()
        );
        assert_eq!(post.meta.tags, vec!["rust", "ssg"]);
        assert!(!post.meta.draft);
        assert!(
            post.html_body
                .contains("<p>Hello <strong>world</strong>!</p>")
        );
    }

    #[test]
    fn test_parse_page_and_load_data_dir() {
        let raw = r#"+++
title = "About"
template = "home.html"
description = "About page."
[extra]
cta = "Check projects"
+++

Hello from **About**!
"#;
        let page = parse_page_str(raw, Lang::En, PathBuf::from("index.md"), "index.html").unwrap();
        assert_eq!(page.output, "index.html");
        assert_eq!(page.meta.template, "home.html");
        assert_eq!(
            page.meta.extra.get("cta").and_then(|v| v.as_str()),
            Some("Check projects")
        );
        assert!(page.html_body.contains("<strong>About</strong>"));

        let tmp = std::env::temp_dir().join(format!("daydream_test_data_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("nested")).unwrap();
        fs::write(tmp.join("site.toml"), r#"email = "a@b.com""#).unwrap();
        fs::write(tmp.join("nested/nav.toml"), r#"items = ["Home", "Blog"]"#).unwrap();

        let data = load_data_dir(&tmp).unwrap();
        assert_eq!(
            data.get("site")
                .and_then(|v| v.get("email"))
                .and_then(|v| v.as_str()),
            Some("a@b.com")
        );
        assert_eq!(
            data.get("nested")
                .and_then(|v| v.get("nav"))
                .and_then(|v| v.get("items"))
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(2)
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_reject_unknown_frontmatter_and_unsafe_paths() {
        let bad_post_field = r#"+++
title = "Hello"
slug = "hello"
date = "2026-11-12"
summary = "Short"
description = "typo field"
+++
Body
"#;
        assert!(parse_post_str(bad_post_field, Lang::En, PathBuf::from("bad.md")).is_err());

        let bad_post_slug = r#"+++
title = "Hello"
slug = "../escape"
date = "2026-11-12"
summary = "Short"
+++
Body
"#;
        assert!(parse_post_str(bad_post_slug, Lang::En, PathBuf::from("bad.md")).is_err());

        let bad_page_field = r#"+++
title = "About"
summary = "typo field"
+++
Body
"#;
        assert!(
            parse_page_str(
                bad_page_field,
                Lang::En,
                PathBuf::from("about.md"),
                "about.html"
            )
            .is_err()
        );

        let bad_page_output = r#"+++
title = "About"
output = "../escape.html"
+++
Body
"#;
        assert!(
            parse_page_str(
                bad_page_output,
                Lang::En,
                PathBuf::from("about.md"),
                "about.html"
            )
            .is_err()
        );
    }

    #[test]
    fn test_load_data_dir_rejects_file_and_dir_collision() {
        let tmp = std::env::temp_dir().join(format!(
            "daydream_test_data_collision_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("projects")).unwrap();
        fs::write(tmp.join("projects/list.toml"), r#"items = []"#).unwrap();
        fs::write(tmp.join("projects.toml"), r#"title = "Projects""#).unwrap();

        let err = load_data_dir(&tmp).unwrap_err();
        assert!(err.to_string().contains("duplicate data key 'projects'"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_create_post_skeleton_escapes_toml_and_respects_draft() {
        let tmp =
            std::env::temp_dir().join(format!("daydream_test_skeleton_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        assert!(
            create_post_skeleton(&tmp, Lang::En, "../evil", "Title", "2026-11-12", true).is_err()
        );

        let created = create_post_skeleton(
            &tmp,
            Lang::En,
            "quoted-post",
            r#"Using "Daydream" \ Rust"#,
            "2026-11-12",
            true,
        )
        .unwrap();

        let parsed = load_post_file(&created, Lang::En).unwrap();
        assert_eq!(parsed.meta.title, r#"Using "Daydream" \ Rust"#);
        assert_eq!(parsed.meta.slug, "quoted-post");
        assert!(parsed.meta.draft);

        let _ = fs::remove_dir_all(&tmp);
    }
}
