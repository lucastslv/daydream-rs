use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anyhow::{Result, bail};
use chrono::{Datelike, NaiveDate};
use serde::Serialize;

use crate::config::Config;
use crate::content::{
    Frontmatter, Lang, PageFrontmatter, RawPage, RawPost, root_prefix_for_rel_path,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BilingualLinks {
    /// Relative path from site root (e.g. "blog/my-post.html" or "pt-br/blog/my-post.html")
    pub rel_path: String,
    /// Clean URL path from site root (e.g. "", "pt-br/", "blog/my-post.html")
    pub url_path: String,
    /// Prefix to reach the site root from this document
    pub root_prefix: String,
    /// Prefix to reach the current language root from this document
    pub lang_prefix: String,
    /// Whether this document has a matching translation in the other language
    pub has_translation: bool,
    /// Relative URL from this document to its translation (or fallback in the other language)
    pub language_switch_href: String,
    /// Relative URL to the English version of this document
    pub hreflang_en: String,
    /// Relative URL to the Portuguese version of this document
    pub hreflang_pt: String,
    /// Site-root relative path for the EN counterpart (or EN fallback)
    pub en_rel_path: String,
    /// Site-root relative path for the PT-BR counterpart (or PT-BR fallback)
    pub pt_rel_path: String,
}

impl BilingualLinks {
    /// Resolves all relative and site-root paths for a bilingual document whose path
    /// relative to its language root is `local_path` (e.g. `"index.html"` or `"blog/slug.html"`).
    pub fn resolve(
        lang: Lang,
        local_path: &str,
        has_en: bool,
        has_pt: bool,
        fallback_local: &str,
    ) -> Self {
        let has_translation = has_en && has_pt;
        let lang_prefix = root_prefix_for_rel_path(local_path);

        match lang {
            Lang::En => {
                let rel_path = local_path.to_string();
                let url_path = Config::clean_url_path(&rel_path);
                let root_prefix = root_prefix_for_rel_path(&rel_path);
                let en_rel_path = rel_path.clone();
                let pt_rel_path = if has_pt {
                    format!("pt-br/{}", local_path)
                } else {
                    format!("pt-br/{}", fallback_local)
                };
                let language_switch_href = format!("{}{}", root_prefix, pt_rel_path);
                let hreflang_en = format!("{}{}", root_prefix, en_rel_path);
                let hreflang_pt = language_switch_href.clone();

                Self {
                    rel_path,
                    url_path,
                    root_prefix,
                    lang_prefix,
                    has_translation,
                    language_switch_href,
                    hreflang_en,
                    hreflang_pt,
                    en_rel_path,
                    pt_rel_path,
                }
            }
            Lang::PtBr => {
                let rel_path = format!("pt-br/{}", local_path);
                let url_path = Config::clean_url_path(&rel_path);
                let root_prefix = root_prefix_for_rel_path(&rel_path);
                let pt_rel_path = rel_path.clone();
                let en_rel_path = if has_en {
                    local_path.to_string()
                } else {
                    fallback_local.to_string()
                };
                let language_switch_href = format!("{}{}", root_prefix, en_rel_path);
                let hreflang_en = language_switch_href.clone();
                let hreflang_pt = format!("{}{}", lang_prefix, local_path);

                Self {
                    rel_path,
                    url_path,
                    root_prefix,
                    lang_prefix,
                    has_translation,
                    language_switch_href,
                    hreflang_en,
                    hreflang_pt,
                    en_rel_path,
                    pt_rel_path,
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Post {
    pub meta: Frontmatter,
    pub lang: Lang,
    pub formatted_date: String,
    pub iso_date: String,
    pub html_body: String,
    pub reading_time_min: usize,
    /// Relative URL from the language blog index ("blog/my-post.html")
    pub index_href: String,
    #[serde(flatten)]
    pub links: BilingualLinks,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page {
    pub meta: PageFrontmatter,
    /// Output path relative to the language root (e.g. "index.html", "projects.html")
    pub output: String,
    pub lang: Lang,
    pub html_body: String,
    #[serde(flatten)]
    pub links: BilingualLinks,
}

#[derive(Debug, Clone, Serialize)]
pub struct SiteIndex {
    pub en_posts: Vec<Post>,
    pub pt_posts: Vec<Post>,
    pub en_pages: Vec<Page>,
    pub pt_pages: Vec<Page>,
}

pub fn format_date(date: NaiveDate, lang: Lang) -> String {
    match lang {
        Lang::En => {
            let month = match date.month() {
                1 => "Jan",
                2 => "Feb",
                3 => "Mar",
                4 => "Apr",
                5 => "May",
                6 => "Jun",
                7 => "Jul",
                8 => "Aug",
                9 => "Sep",
                10 => "Oct",
                11 => "Nov",
                12 => "Dec",
                _ => "",
            };
            format!("{} {:02}, {}", month, date.day(), date.year())
        }
        Lang::PtBr => {
            let month = match date.month() {
                1 => "jan.",
                2 => "fev.",
                3 => "mar.",
                4 => "abr.",
                5 => "mai.",
                6 => "jun.",
                7 => "jul.",
                8 => "ago.",
                9 => "set.",
                10 => "out.",
                11 => "nov.",
                12 => "dez.",
                _ => "",
            };
            format!("{:02} de {} de {}", date.day(), month, date.year())
        }
    }
}

pub fn build_site_index(raw_posts: Vec<RawPost>, include_drafts: bool) -> Result<SiteIndex> {
    build_site_index_with_pages(raw_posts, Vec::new(), include_drafts)
}

pub fn build_site_index_with_pages(
    raw_posts: Vec<RawPost>,
    raw_pages: Vec<RawPage>,
    include_drafts: bool,
) -> Result<SiteIndex> {
    let (en_posts, pt_posts) = build_posts(raw_posts, include_drafts)?;
    let (en_pages, pt_pages) = build_pages(raw_pages, include_drafts)?;

    Ok(SiteIndex {
        en_posts,
        pt_posts,
        en_pages,
        pt_pages,
    })
}

fn build_posts(raw_posts: Vec<RawPost>, include_drafts: bool) -> Result<(Vec<Post>, Vec<Post>)> {
    let mut seen_slugs: HashMap<(Lang, String), PathBuf> = HashMap::new();
    for raw in &raw_posts {
        let key = (raw.lang, raw.meta.slug.clone());
        if let Some(prev) = seen_slugs.insert(key, raw.source_path.clone()) {
            bail!(
                "duplicate post slug '{}' for language '{}' (found in '{}' and '{}')",
                raw.meta.slug,
                raw.lang.dir_name(),
                prev.display(),
                raw.source_path.display()
            );
        }
    }

    let filtered: Vec<RawPost> = raw_posts
        .into_iter()
        .filter(|p| include_drafts || !p.meta.draft)
        .collect();

    let en_slugs: HashSet<String> = filtered
        .iter()
        .filter(|p| p.lang == Lang::En)
        .map(|p| p.meta.slug.clone())
        .collect();
    let pt_slugs: HashSet<String> = filtered
        .iter()
        .filter(|p| p.lang == Lang::PtBr)
        .map(|p| p.meta.slug.clone())
        .collect();

    let mut en_posts = Vec::new();
    let mut pt_posts = Vec::new();

    for raw in filtered {
        let slug = &raw.meta.slug;
        let local_path = format!("blog/{}.html", slug);
        let links = BilingualLinks::resolve(
            raw.lang,
            &local_path,
            en_slugs.contains(slug),
            pt_slugs.contains(slug),
            "blog.html",
        );

        let formatted_date = format_date(raw.meta.date, raw.lang);
        let iso_date = raw.meta.date.format("%Y-%m-%d").to_string();

        let post = Post {
            meta: raw.meta,
            lang: raw.lang,
            formatted_date,
            iso_date,
            html_body: raw.html_body,
            reading_time_min: raw.reading_time_min,
            index_href: local_path,
            links,
        };

        match post.lang {
            Lang::En => en_posts.push(post),
            Lang::PtBr => pt_posts.push(post),
        }
    }

    let cmp_posts = |a: &Post, b: &Post| {
        b.meta
            .date
            .cmp(&a.meta.date)
            .then_with(|| a.meta.slug.cmp(&b.meta.slug))
    };
    en_posts.sort_by(cmp_posts);
    pt_posts.sort_by(cmp_posts);

    Ok((en_posts, pt_posts))
}

fn build_pages(raw_pages: Vec<RawPage>, include_drafts: bool) -> Result<(Vec<Page>, Vec<Page>)> {
    let mut seen_outputs: HashMap<(Lang, String), PathBuf> = HashMap::new();
    for raw in &raw_pages {
        let key = (raw.lang, raw.output.clone());
        if let Some(prev) = seen_outputs.insert(key, raw.source_path.clone()) {
            bail!(
                "duplicate page output '{}' for language '{}' (found in '{}' and '{}')",
                raw.output,
                raw.lang.dir_name(),
                prev.display(),
                raw.source_path.display()
            );
        }
    }

    let filtered: Vec<RawPage> = raw_pages
        .into_iter()
        .filter(|p| include_drafts || !p.meta.draft)
        .collect();

    let en_outputs: HashSet<String> = filtered
        .iter()
        .filter(|p| p.lang == Lang::En)
        .map(|p| p.output.clone())
        .collect();
    let pt_outputs: HashSet<String> = filtered
        .iter()
        .filter(|p| p.lang == Lang::PtBr)
        .map(|p| p.output.clone())
        .collect();

    let mut en_pages = Vec::new();
    let mut pt_pages = Vec::new();

    for raw in filtered {
        let links = BilingualLinks::resolve(
            raw.lang,
            &raw.output,
            en_outputs.contains(&raw.output),
            pt_outputs.contains(&raw.output),
            "index.html",
        );

        let page = Page {
            meta: raw.meta,
            output: raw.output,
            lang: raw.lang,
            html_body: raw.html_body,
            links,
        };

        match page.lang {
            Lang::En => en_pages.push(page),
            Lang::PtBr => pt_pages.push(page),
        }
    }

    en_pages.sort_by(|a, b| a.output.cmp(&b.output));
    pt_pages.sort_by(|a, b| a.output.cmp(&b.output));

    Ok((en_pages, pt_pages))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_raw_post(slug: &str, date: &str, lang: Lang, draft: bool) -> RawPost {
        RawPost {
            meta: Frontmatter {
                title: format!("Title {}", slug),
                slug: slug.to_string(),
                date: NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap(),
                summary: "Summary".to_string(),
                image: None,
                tags: vec!["rust".to_string()],
                draft,
            },
            lang,
            source_path: PathBuf::from("test.md"),
            html_body: "<p>Body</p>".to_string(),
            reading_time_min: 2,
        }
    }

    #[test]
    fn test_bilingual_linking_and_sorting() {
        let posts = vec![
            sample_raw_post("older", "2026-01-10", Lang::En, false),
            sample_raw_post("newer", "2026-11-12", Lang::En, false),
            sample_raw_post("newer", "2026-11-12", Lang::PtBr, false),
            sample_raw_post("secret", "2026-12-01", Lang::En, true),
        ];

        let index = build_site_index(posts, false).unwrap();
        assert_eq!(index.en_posts.len(), 2);
        assert_eq!(index.pt_posts.len(), 1);

        // Sorted descending by date
        assert_eq!(index.en_posts[0].meta.slug, "newer");
        assert_eq!(index.en_posts[1].meta.slug, "older");

        // "newer" exists in both languages, so it links directly to the translated post
        assert_eq!(
            index.en_posts[0].links.language_switch_href,
            "../pt-br/blog/newer.html"
        );
        assert_eq!(
            index.pt_posts[0].links.language_switch_href,
            "../../blog/newer.html"
        );

        // "older" only exists in EN, so its language switch falls back to pt-br/blog.html
        assert_eq!(
            index.en_posts[1].links.language_switch_href,
            "../pt-br/blog.html"
        );
    }

    #[test]
    fn test_bilingual_links_blog_index() {
        let en = BilingualLinks::resolve(Lang::En, "blog.html", true, true, "blog.html");
        assert_eq!(en.root_prefix, "");
        assert_eq!(en.lang_prefix, "");
        assert_eq!(en.language_switch_href, "pt-br/blog.html");
        assert_eq!(en.en_rel_path, "blog.html");
        assert_eq!(en.pt_rel_path, "pt-br/blog.html");

        let pt = BilingualLinks::resolve(Lang::PtBr, "blog.html", true, true, "blog.html");
        assert_eq!(pt.root_prefix, "../");
        assert_eq!(pt.lang_prefix, "");
        assert_eq!(pt.language_switch_href, "../blog.html");
        assert_eq!(pt.hreflang_pt, "blog.html");
    }

    #[test]
    fn test_duplicate_post_slug_and_page_output_fail() {
        let dup_posts = vec![
            sample_raw_post("same-slug", "2026-01-10", Lang::En, false),
            sample_raw_post("same-slug", "2026-02-10", Lang::En, true),
        ];
        let err = build_site_index(dup_posts, false).unwrap_err();
        assert!(err.to_string().contains("duplicate post slug 'same-slug'"));

        let page_a = RawPage {
            meta: PageFrontmatter {
                title: "A".to_string(),
                output: Some("about.html".to_string()),
                template: "page.html".to_string(),
                description: None,
                image: None,
                og_type: None,
                draft: false,
                extra: toml::Table::new(),
            },
            output: "about.html".to_string(),
            lang: Lang::En,
            source_path: PathBuf::from("a.md"),
            html_body: String::new(),
        };
        let mut page_b = page_a.clone();
        page_b.source_path = PathBuf::from("b.md");

        let err = build_site_index_with_pages(vec![], vec![page_a, page_b], false).unwrap_err();
        assert!(
            err.to_string()
                .contains("duplicate page output 'about.html'")
        );
    }
}
