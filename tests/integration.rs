use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use chrono::NaiveDate;
use daydream_rs::build::{build_site_targets, is_safe_output_dir_to_clean, write_site};
use daydream_rs::config::Config;
use daydream_rs::content::{Frontmatter, Lang, PageFrontmatter, RawPage, RawPost};
use daydream_rs::render::Renderer;
use daydream_rs::site::{build_site_index, build_site_index_with_pages};
use serde_json::Value;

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
        variants: BTreeMap::new(),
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

    let index = build_site_index(raw_posts, false).unwrap();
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
        en_index_html.contains(r#"<link rel="canonical" href="https://example.com/blog.html">"#)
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
    assert!(pt_post_html.contains(r#"<meta name="twitter:card" content="summary_large_image">"#));
}

#[test]
fn test_render_bilingual_pages_with_data_and_canonical() {
    let tmp = std::env::temp_dir().join(format!("daydream_test_pages_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    fs::write(
        tmp.join("home.html"),
        r#"<html lang="{{ lang_code }}"><head><title>{{ page_title }}</title><link rel="canonical" href="{{ canonical_url | safe }}"><link rel="alternate" hreflang="en" href="{{ abs_hreflang_en | safe }}"><link rel="alternate" hreflang="pt-BR" href="{{ abs_hreflang_pt | safe }}"></head><body><a href="{{ language_switch_href | safe }}">lang</a><main>{{ page.html_body | safe }}</main><ul>{% for p in data.projects.items %}<li>{{ p.name }}</li>{% endfor %}</ul><span>{{ url_path | safe }}</span><small>{{ page.rel_path | safe }}</small></body></html>"#,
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
        variants: BTreeMap::new(),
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

    let index = build_site_index_with_pages(vec![], raw_pages, false).unwrap();
    let renderer = Renderer::new(&tmp).unwrap();

    let en_html = renderer
        .render_page(&cfg, &index.en_pages[0], &index.en_posts, &data)
        .unwrap();
    assert!(en_html.contains(r#"<link rel="canonical" href="https://example.com/">"#));
    assert!(
        en_html.contains(
            r#"<link rel="alternate" hreflang="en" href="https://workbench.example.com/">"#
        )
    );
    assert!(en_html.contains(
        r#"<link rel="alternate" hreflang="pt-BR" href="https://workbench.example.com/pt-br/">"#
    ));
    assert!(en_html.contains(r#"<a href="pt-br/index.html">lang</a>"#));
    assert!(en_html.contains("<li>Halta</li><li>Daydream</li>"));
    assert!(en_html.contains("<small>index.html</small>"));

    let pt_html = renderer
        .render_page(&cfg, &index.pt_pages[0], &index.pt_posts, &data)
        .unwrap();
    assert!(pt_html.contains(r#"<link rel="canonical" href="https://example.com/pt-br/">"#));
    assert!(pt_html.contains(r#"<a href="../index.html">lang</a>"#));
    assert!(pt_html.contains("<span>pt-br/</span>"));
    assert!(pt_html.contains("<small>pt-br/index.html</small>"));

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
    let index = build_site_index_with_pages(vec![], raw_pages, false).unwrap();
    let renderer = Renderer::new(&wb_cfg.templates_dir).unwrap();
    write_site(&renderer, &wb_cfg, &index, &toml::Table::new()).unwrap();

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

#[test]
fn test_build_site_targets_end_to_end() {
    let tmp = std::env::temp_dir().join(format!("daydream_test_e2e_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);

    fs::create_dir_all(tmp.join("content/en")).unwrap();
    fs::create_dir_all(tmp.join("content/pt-br")).unwrap();
    fs::write(
        tmp.join("content/en/2026-11-12-hello.md"),
        r#"+++
title = "Hello"
slug = "hello"
date = "2026-11-12"
summary = "Summary EN"
+++

Hello **world**!
"#,
    )
    .unwrap();
    fs::write(
        tmp.join("content/pt-br/2026-11-12-hello.md"),
        r#"+++
title = "Olá"
slug = "hello"
date = "2026-11-12"
summary = "Resumo PT"
+++

Olá **mundo**!
"#,
    )
    .unwrap();

    let config_path = tmp.join("daydream.toml");
    fs::write(
        &config_path,
        r#"
        site_title = "E2E Site"
        author = "Tester"
        base_url = "https://example.com"
        output_dir = "dist"
        "#,
    )
    .unwrap();

    let results = build_site_targets(&config_path, None, false, false).unwrap();
    assert_eq!(results.len(), 1);
    let (cfg, index) = &results[0];
    assert_eq!(index.en_posts.len(), 1);
    assert_eq!(index.pt_posts.len(), 1);

    let out = &cfg.output_dir;
    assert!(out.join("blog.html").is_file());
    assert!(out.join("pt-br/blog.html").is_file());
    assert!(out.join("blog/hello.html").is_file());
    assert!(out.join("pt-br/blog/hello.html").is_file());

    let post_html = fs::read_to_string(out.join("blog/hello.html")).unwrap();
    assert!(post_html.contains("<strong>world</strong>"));
    assert!(post_html.contains("../pt-br/blog/hello.html"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_write_site_rejects_page_colliding_with_blog_when_enabled() {
    let tmp = std::env::temp_dir().join(format!(
        "daydream_test_blog_collision_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);

    let templates = tmp.join("templates");
    let out_dir = tmp.join("dist");
    fs::create_dir_all(&templates).unwrap();
    fs::create_dir_all(&out_dir).unwrap();
    fs::write(
        templates.join("page.html"),
        r#"<p>{{ page.meta.title }}</p>"#,
    )
    .unwrap();
    fs::write(out_dir.join("keep.txt"), "existing").unwrap();

    let cfg = Config {
        site_title: "Collision Test".to_string(),
        author: "Tester".to_string(),
        base_url: "https://example.com".to_string(),
        canonical_base_url: None,
        subtitle_en: "EN".to_string(),
        subtitle_pt: "PT".to_string(),
        footer_text: "Footer".to_string(),
        default_og_image: None,
        content_dir: tmp.join("content"),
        pages_dir: None,
        data_dir: tmp.join("data"),
        templates_dir: templates.clone(),
        output_dir: out_dir.clone(),
        blog_enabled: true,
        default_variant: None,
        shared_static_dirs: vec![],
        static_dirs: vec![],
        extra: toml::Table::new(),
        variants: BTreeMap::new(),
        active_variant: None,
        config_dir: tmp.clone(),
    };

    let raw_pages = vec![RawPage {
        meta: PageFrontmatter {
            title: "Custom Blog".to_string(),
            output: Some("blog.html".to_string()),
            template: "page.html".to_string(),
            description: None,
            image: None,
            og_type: None,
            draft: false,
            extra: toml::Table::new(),
        },
        output: "blog.html".to_string(),
        lang: Lang::En,
        source_path: PathBuf::from("blog.md"),
        html_body: String::new(),
    }];

    let index = build_site_index_with_pages(vec![], raw_pages, false).unwrap();
    let renderer = Renderer::new(&templates).unwrap();
    let err = write_site(&renderer, &cfg, &index, &toml::Table::new()).unwrap_err();
    assert!(err.to_string().contains("output path collision"));
    // Existing output directory should remain untouched on validation failure
    assert!(out_dir.join("keep.txt").exists());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_cli_check_aggregates_errors_and_warnings_without_touching_dist() {
    let tmp = std::env::temp_dir().join(format!("daydream_test_cli_check_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);

    fs::create_dir_all(tmp.join("content/en")).unwrap();
    fs::create_dir_all(tmp.join("content/pages/en")).unwrap();
    fs::create_dir_all(tmp.join("data")).unwrap();
    fs::create_dir_all(tmp.join("templates")).unwrap();
    fs::create_dir_all(tmp.join("static")).unwrap();
    fs::create_dir_all(tmp.join("dist")).unwrap();
    fs::write(tmp.join("dist/sentinel.txt"), "untouched").unwrap();

    // 1. Valid EN-only post referencing missing image (triggers missing_translation + missing_asset warnings)
    fs::write(
        tmp.join("content/en/2026-11-12-good.md"),
        r#"+++
title = "Good Post"
slug = "good"
date = "2026-11-12"
summary = "Summary"
image = "img/missing.png"
+++
Hello!
"#,
    )
    .unwrap();
    // 2. Broken post frontmatter (unknown field)
    fs::write(
        tmp.join("content/en/2026-11-13-bad.md"),
        r#"+++
title = "Bad Post"
slug = "bad"
date = "2026-11-13"
summary = "Summary"
extra_typo = true
+++
Body
"#,
    )
    .unwrap();
    // 3. Broken data file
    fs::write(tmp.join("data/broken.toml"), "not valid toml = [").unwrap();
    // 4. Page referencing missing template
    fs::write(
        tmp.join("content/pages/en/about.md"),
        r#"+++
title = "About"
template = "does_not_exist.html"
+++
Body
"#,
    )
    .unwrap();

    let config_path = tmp.join("daydream.toml");
    fs::write(
        &config_path,
        r#"
site_title = "Check Site"
author = "Tester"
base_url = "https://example.com"
static_dirs = ["static", "missing-static"]
output_dir = "dist"
"#,
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_daydream");
    let output = Command::new(bin)
        .args(["-c", config_path.to_str().unwrap(), "check", "--json"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["ok"], false);
    assert_eq!(json["command"], "check");
    // Should aggregate all 4 errors in one pass (missing_static_dir, data_error, post_frontmatter, missing_template)
    assert_eq!(json["error_count"], 4);
    assert!(json["warning_count"].as_u64().unwrap() >= 2);
    // dist must remain completely untouched
    assert!(tmp.join("dist/sentinel.txt").exists());
    assert!(!tmp.join("dist/blog.html").exists());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_cli_check_strict_and_inspect_build_new_schema_json() {
    let tmp =
        std::env::temp_dir().join(format!("daydream_test_cli_agentic_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);

    fs::create_dir_all(tmp.join("data/nested")).unwrap();
    fs::create_dir_all(tmp.join("static/img")).unwrap();
    fs::create_dir_all(tmp.join("templates/partials")).unwrap();
    fs::write(tmp.join("data/projects.toml"), r#"items = ["Daydream"]"#).unwrap();
    fs::write(tmp.join("data/nested/nav.toml"), r#"links = ["Home"]"#).unwrap();
    fs::write(tmp.join("static/img/ok.png"), b"png").unwrap();
    fs::write(tmp.join("templates/partials/tag.html"), "<span>ok</span>").unwrap();

    let config_path = tmp.join("daydream.toml");
    fs::write(
        &config_path,
        r#"
site_title = "Agentic Site"
author = "Tester"
base_url = "https://example.com"
static_dirs = ["static"]
output_dir = "dist"
"#,
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_daydream");

    // 1. `new --json` creates draft EN post (only EN, so missing PT-BR translation)
    let new_out = Command::new(bin)
        .args([
            "-c",
            config_path.to_str().unwrap(),
            "new",
            "hello-agent",
            "--title",
            r#"Hello "Agent""#,
            "--lang",
            "en",
            "--publish",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(new_out.status.success());
    let new_json: Value = serde_json::from_slice(&new_out.stdout).unwrap();
    assert_eq!(new_json["ok"], true);
    assert_eq!(new_json["draft"], false);
    assert_eq!(new_json["created"].as_array().unwrap().len(), 1);

    // 2. `check --json` passes with 1 warning (missing translation); `--strict` fails
    let check_ok = Command::new(bin)
        .args(["-c", config_path.to_str().unwrap(), "check", "--json"])
        .output()
        .unwrap();
    assert!(check_ok.status.success());
    let check_json: Value = serde_json::from_slice(&check_ok.stdout).unwrap();
    assert_eq!(check_json["ok"], true);
    assert_eq!(check_json["error_count"], 0);
    assert_eq!(check_json["warning_count"], 1);

    let check_strict = Command::new(bin)
        .args([
            "-c",
            config_path.to_str().unwrap(),
            "check",
            "--strict",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!check_strict.status.success());
    let strict_json: Value = serde_json::from_slice(&check_strict.stdout).unwrap();
    assert_eq!(strict_json["ok"], false);
    assert_eq!(strict_json["strict"], true);

    // 3. `inspect --json` reports posts, missing translations, templates, and data keys
    let inspect_out = Command::new(bin)
        .args(["-c", config_path.to_str().unwrap(), "inspect", "--json"])
        .output()
        .unwrap();
    assert!(inspect_out.status.success());
    let inspect_json: Value = serde_json::from_slice(&inspect_out.stdout).unwrap();
    assert_eq!(inspect_json["ok"], true);
    assert_eq!(inspect_json["posts"].as_array().unwrap().len(), 1);
    assert_eq!(
        inspect_json["missing_translations"]["posts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        inspect_json["data_keys"],
        serde_json::json!(["nested.nav", "projects"])
    );
    assert_eq!(
        inspect_json["templates"]["user"],
        serde_json::json!(["partials/tag.html"])
    );

    // 4. `build --json` returns counts and generated_files
    let build_out = Command::new(bin)
        .args(["-c", config_path.to_str().unwrap(), "build", "--json"])
        .output()
        .unwrap();
    assert!(build_out.status.success());
    let build_json: Value = serde_json::from_slice(&build_out.stdout).unwrap();
    assert_eq!(build_json["ok"], true);
    let target = &build_json["targets"][0];
    assert_eq!(target["counts"]["en_posts"], 1);
    assert_eq!(target["counts"]["static_files"], 1);
    assert_eq!(
        target["generated_files"],
        serde_json::json!(["blog.html", "blog/hello-agent.html", "pt-br/blog.html"])
    );

    // 5. `docs` (embedded reference Markdown + `--json`)
    let docs_out = Command::new(bin).args(["docs"]).output().unwrap();
    assert!(docs_out.status.success());
    assert!(String::from_utf8_lossy(&docs_out.stdout).contains("# Daydream Reference"));

    let docs_json_out = Command::new(bin).args(["docs", "--json"]).output().unwrap();
    assert!(docs_json_out.status.success());
    let docs_json: Value = serde_json::from_slice(&docs_json_out.stdout).unwrap();
    assert_eq!(docs_json["ok"], true);
    assert_eq!(docs_json["command"], "docs");
    assert!(
        docs_json["markdown"]
            .as_str()
            .unwrap()
            .contains("daydream check --json")
    );

    // 6. `--json` error envelope on missing config
    let err_out = Command::new(bin)
        .args(["-c", "/nonexistent/daydream.toml", "build", "--json"])
        .output()
        .unwrap();
    assert!(!err_out.status.success());
    let err_json: Value = serde_json::from_slice(&err_out.stdout).unwrap();
    assert_eq!(err_json["ok"], false);
    assert_eq!(err_json["command"], "build");
    assert!(
        err_json["error"]
            .as_str()
            .unwrap()
            .contains("failed to read config")
    );

    let _ = fs::remove_dir_all(&tmp);
}
