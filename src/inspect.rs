use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use serde::Serialize;

use crate::config::{Config, VariantInfo};
use crate::content::{self, Lang};
use crate::render::Renderer;
use crate::site;

#[derive(Debug, Clone, Serialize)]
pub struct PostSummary {
    pub lang: Lang,
    pub slug: String,
    pub title: String,
    pub date: String,
    pub draft: bool,
    pub tags: Vec<String>,
    pub has_translation: bool,
    pub reading_time_min: usize,
    pub source_path: String,
    pub rel_path: String,
    pub url_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PageSummary {
    pub lang: Lang,
    pub title: String,
    pub output: String,
    pub template: String,
    pub draft: bool,
    pub has_translation: bool,
    pub source_path: String,
    pub rel_path: String,
    pub url_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MissingTranslation {
    pub id: String,
    pub present_in: Lang,
    pub missing_in: Lang,
}

#[derive(Debug, Clone, Serialize)]
pub struct MissingTranslations {
    pub posts: Vec<MissingTranslation>,
    pub pages: Vec<MissingTranslation>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TemplateInventory {
    pub user: Vec<String>,
    pub builtin_fallbacks: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InspectReport {
    pub config: Config,
    pub variants: BTreeMap<String, VariantInfo>,
    pub posts: Vec<PostSummary>,
    pub pages: Vec<PageSummary>,
    pub missing_translations: MissingTranslations,
    pub templates: TemplateInventory,
    pub data_keys: Vec<String>,
}

pub fn inspect_site(
    config_path: &Path,
    variant: Option<&str>,
    include_drafts: bool,
) -> Result<InspectReport> {
    let base_cfg = Config::load(config_path)?;
    let active_cfg = if let Some(name) = variant {
        base_cfg.resolve_variant(name)?
    } else if let Some(ref default_name) = base_cfg.default_variant {
        base_cfg.resolve_variant(default_name)?
    } else if let Some(first) = base_cfg.variants.keys().next() {
        base_cfg.resolve_variant(first)?
    } else {
        base_cfg.clone()
    };

    let raw_posts = content::load_all_posts(&active_cfg.content_dir)?;
    let raw_pages = content::load_all_pages(active_cfg.resolved_pages_dir())?;

    let post_sources: HashMap<(Lang, String), String> = raw_posts
        .iter()
        .map(|p| {
            (
                (p.lang, p.meta.slug.clone()),
                p.source_path.display().to_string(),
            )
        })
        .collect();
    let page_sources: HashMap<(Lang, String), String> = raw_pages
        .iter()
        .map(|p| {
            (
                (p.lang, p.output.clone()),
                p.source_path.display().to_string(),
            )
        })
        .collect();

    let index = site::build_site_index_with_pages(raw_posts, raw_pages, true)?;

    let posts: Vec<PostSummary> = index
        .en_posts
        .into_iter()
        .chain(index.pt_posts)
        .map(|p| {
            let source_path = post_sources
                .get(&(p.lang, p.meta.slug.clone()))
                .cloned()
                .unwrap_or_default();
            PostSummary {
                lang: p.lang,
                slug: p.meta.slug,
                title: p.meta.title,
                date: p.iso_date,
                draft: p.meta.draft,
                tags: p.meta.tags,
                has_translation: p.links.has_translation,
                reading_time_min: p.reading_time_min,
                source_path,
                rel_path: p.links.rel_path,
                url_path: p.links.url_path,
            }
        })
        .collect();

    let pages: Vec<PageSummary> = index
        .en_pages
        .into_iter()
        .chain(index.pt_pages)
        .map(|p| {
            let source_path = page_sources
                .get(&(p.lang, p.output.clone()))
                .cloned()
                .unwrap_or_default();
            PageSummary {
                lang: p.lang,
                title: p.meta.title,
                output: p.output,
                template: p.meta.template,
                draft: p.meta.draft,
                has_translation: p.links.has_translation,
                source_path,
                rel_path: p.links.rel_path,
                url_path: p.links.url_path,
            }
        })
        .collect();

    let missing_translations = MissingTranslations {
        posts: find_missing_translations(
            posts
                .iter()
                .filter(|p| include_drafts || !p.draft)
                .map(|p| (p.lang, p.slug.as_str())),
        ),
        pages: find_missing_translations(
            pages
                .iter()
                .filter(|p| include_drafts || !p.draft)
                .map(|p| (p.lang, p.output.as_str())),
        ),
    };

    let renderer = Renderer::new(&active_cfg.templates_dir)?;
    let templates = TemplateInventory {
        user: renderer.user_templates().to_vec(),
        builtin_fallbacks: renderer.builtin_fallbacks().to_vec(),
    };
    let data_keys = content::list_data_keys(&active_cfg.data_dir);
    let variants = active_cfg.variant_infos();

    Ok(InspectReport {
        config: active_cfg,
        variants,
        posts,
        pages,
        missing_translations,
        templates,
        data_keys,
    })
}

fn find_missing_translations<'a>(
    items: impl Iterator<Item = (Lang, &'a str)>,
) -> Vec<MissingTranslation> {
    let mut by_id: BTreeMap<&'a str, HashSet<Lang>> = BTreeMap::new();
    for (lang, id) in items {
        by_id.entry(id).or_default().insert(lang);
    }

    by_id
        .into_iter()
        .filter_map(
            |(id, langs)| match (langs.contains(&Lang::En), langs.contains(&Lang::PtBr)) {
                (true, false) => Some(MissingTranslation {
                    id: id.to_string(),
                    present_in: Lang::En,
                    missing_in: Lang::PtBr,
                }),
                (false, true) => Some(MissingTranslation {
                    id: id.to_string(),
                    present_in: Lang::PtBr,
                    missing_in: Lang::En,
                }),
                _ => None,
            },
        )
        .collect()
}
