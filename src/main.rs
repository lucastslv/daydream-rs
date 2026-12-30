use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Result;
use chrono::Local;
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;

use daydream_rs::content::{Lang, create_post_skeleton, humanize_slug};
use daydream_rs::{build, check, config, inspect, serve};

const REFERENCE_MD: &str = include_str!("../docs/reference.md");

#[derive(Debug, Parser)]
#[command(
    name = "daydream",
    version,
    about = "A minimalist bilingual static site and blog generator"
)]
struct Cli {
    /// Path to daydream.toml configuration file
    #[arg(short, long, default_value = "daydream.toml")]
    config: PathBuf,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum NewLang {
    En,
    PtBr,
    Both,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Build site and blog pages into output directory
    Build {
        /// Include draft posts and pages in the output
        #[arg(long)]
        drafts: bool,
        /// Build a specific variant defined under [variants.<name>]
        #[arg(short, long, conflicts_with = "all")]
        variant: Option<String>,
        /// Build all variants defined under [variants.<name>]
        #[arg(long)]
        all: bool,
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Validate config, content, data, paths, and templates without writing output
    Check {
        /// Include draft posts and pages in validation
        #[arg(long)]
        drafts: bool,
        /// Check a specific variant defined under [variants.<name>]
        #[arg(short, long, conflicts_with = "all")]
        variant: Option<String>,
        /// Check all variants defined under [variants.<name>]
        #[arg(long)]
        all: bool,
        /// Fail (non-zero exit code) if any warnings are emitted
        #[arg(long)]
        strict: bool,
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Inspect resolved config, variants, content, templates, and missing translations
    Inspect {
        /// Include draft posts and pages when computing missing translations
        #[arg(long)]
        drafts: bool,
        /// Inspect a specific variant defined under [variants.<name>]
        #[arg(short, long)]
        variant: Option<String>,
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Serve the site locally with live reload on changes
    Serve {
        /// Include draft posts and pages in the output
        #[arg(long)]
        drafts: bool,
        /// Variant defined under [variants.<name>] to serve
        #[arg(short, long)]
        variant: Option<String>,
        /// Port to listen on (use 0 for an ephemeral port)
        #[arg(short, long, default_value_t = 2005)]
        port: u16,
        /// Address to bind to
        #[arg(short, long, default_value = "127.0.0.1")]
        bind: String,
    },
    /// Create a new markdown post skeleton
    New {
        /// Post slug (e.g. writing-an-ssg-in-rust)
        slug: String,
        /// Post title (defaults to capitalized slug)
        #[arg(short, long)]
        title: Option<String>,
        /// Target language(s) to create
        #[arg(short, long, value_enum, default_value_t = NewLang::Both)]
        lang: NewLang,
        /// Create the post as published (draft = false) instead of a draft
        #[arg(long)]
        publish: bool,
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Print the embedded technical reference for this Daydream binary
    Docs {
        /// Wrap reference text in a JSON envelope
        #[arg(long)]
        json: bool,
    },
}

fn command_meta(cmd: &Command) -> (&'static str, bool) {
    match cmd {
        Command::Build { json, .. } => ("build", *json),
        Command::Check { json, .. } => ("check", *json),
        Command::Inspect { json, .. } => ("inspect", *json),
        Command::Serve { .. } => ("serve", false),
        Command::New { json, .. } => ("new", *json),
        Command::Docs { json } => ("docs", *json),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let command = cli.command.unwrap_or(Command::Build {
        drafts: false,
        variant: None,
        all: false,
        json: false,
    });
    let (cmd_name, json_mode) = command_meta(&command);

    match run(&cli.config, command) {
        Ok(code) => code,
        Err(err) => {
            if json_mode {
                let payload =
                    json!({ "ok": false, "command": cmd_name, "error": format!("{:#}", err) });
                println!("{}", serde_json::to_string_pretty(&payload).unwrap());
            } else {
                eprintln!("Error: {:#}", err);
            }
            ExitCode::FAILURE
        }
    }
}

fn run(config_path: &Path, command: Command) -> Result<ExitCode> {
    match command {
        Command::Build {
            drafts,
            variant,
            all,
            json: json_out,
        } => {
            let results = build::build_site_targets_with_report(
                config_path,
                variant.as_deref(),
                all,
                drafts,
            )?;

            if json_out {
                let targets: Vec<_> = results
                    .into_iter()
                    .map(|item| {
                        json!({
                            "variant": item.config.active_variant,
                            "base_url": item.config.base_url,
                            "output_dir": item.config.output_dir.display().to_string(),
                            "blog_enabled": item.config.blog_enabled,
                            "cleaned_output_dir": item.report.cleaned_output_dir,
                            "counts": {
                                "en_posts": item.index.en_posts.len(),
                                "pt_posts": item.index.pt_posts.len(),
                                "en_pages": item.index.en_pages.len(),
                                "pt_pages": item.index.pt_pages.len(),
                                "static_files": item.report.static_files_copied,
                                "html_files": item.report.generated_files.len(),
                            },
                            "generated_files": item.report.generated_files,
                        })
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "ok": true, "command": "build", "drafts": drafts, "targets": targets
                    }))?
                );
            } else {
                for item in results {
                    let prefix = item
                        .config
                        .active_variant
                        .as_deref()
                        .map(|v| format!("[{}] ", v))
                        .unwrap_or_default();
                    let pages = item.index.en_pages.len() + item.index.pt_pages.len();
                    let pages_part = if pages > 0 {
                        format!("{} page(s), ", pages)
                    } else {
                        String::new()
                    };
                    println!(
                        "{}Built {}{} EN post(s) and {} PT-BR post(s) into '{}'",
                        prefix,
                        pages_part,
                        item.index.en_posts.len(),
                        item.index.pt_posts.len(),
                        item.config.output_dir.display()
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Check {
            drafts,
            variant,
            all,
            strict,
            json: json_out,
        } => {
            let report = check::check_site(config_path, variant.as_deref(), all, drafts, strict)?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "ok": report.ok,
                        "command": "check",
                        "drafts": report.drafts,
                        "strict": report.strict,
                        "error_count": report.error_count,
                        "warning_count": report.warning_count,
                        "targets": report.targets,
                    }))?
                );
            } else {
                for target in &report.targets {
                    let prefix = target
                        .variant
                        .as_deref()
                        .map(|v| format!("[{}] ", v))
                        .unwrap_or_default();
                    for (level, list) in [("ERROR", &target.errors), ("WARN ", &target.warnings)] {
                        for d in list {
                            let loc = d
                                .path
                                .as_deref()
                                .map(|p| format!(" ({})", p))
                                .unwrap_or_default();
                            eprintln!("{}{} [{}]{}: {}", prefix, level, d.code, loc, d.message);
                        }
                    }
                }
                println!(
                    "Check {}: {} error(s), {} warning(s) across {} target(s)",
                    if report.ok { "passed" } else { "failed" },
                    report.error_count,
                    report.warning_count,
                    report.targets.len()
                );
            }
            Ok(if report.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Command::Inspect {
            drafts,
            variant,
            json: json_out,
        } => {
            let report = inspect::inspect_site(config_path, variant.as_deref(), drafts)?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "ok": true,
                        "command": "inspect",
                        "config": report.config,
                        "variants": report.variants,
                        "posts": report.posts,
                        "pages": report.pages,
                        "missing_translations": report.missing_translations,
                        "templates": report.templates,
                        "data_keys": report.data_keys,
                    }))?
                );
            } else {
                println!(
                    "Site: {} ({}) | variant: {} | posts: {} | pages: {} | missing translations: {} post(s), {} page(s) | templates: {} user, {} builtin | data: {}",
                    report.config.site_title,
                    report.config.base_url,
                    report.config.active_variant.as_deref().unwrap_or("default"),
                    report.posts.len(),
                    report.pages.len(),
                    report.missing_translations.posts.len(),
                    report.missing_translations.pages.len(),
                    report.templates.user.len(),
                    report.templates.builtin_fallbacks.len(),
                    if report.data_keys.is_empty() {
                        "none".to_string()
                    } else {
                        report.data_keys.join(", ")
                    }
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Serve {
            drafts,
            variant,
            port,
            bind,
        } => {
            serve::run_serve(config_path, variant.as_deref(), drafts, &bind, port)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::New {
            slug,
            title,
            lang,
            publish,
            json: json_out,
        } => {
            let cfg = config::Config::load(config_path)?;
            let date_str = Local::now().format("%Y-%m-%d").to_string();
            let title = title.unwrap_or_else(|| humanize_slug(&slug));
            let draft = !publish;
            let langs: &[Lang] = match lang {
                NewLang::En => &[Lang::En],
                NewLang::PtBr => &[Lang::PtBr],
                NewLang::Both => &[Lang::En, Lang::PtBr],
            };

            let mut created = Vec::with_capacity(langs.len());
            for &l in langs {
                let path =
                    create_post_skeleton(&cfg.content_dir, l, &slug, &title, &date_str, draft)?;
                created.push(json!({ "lang": l, "path": path.display().to_string() }));
            }

            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "ok": true,
                        "command": "new",
                        "slug": slug,
                        "title": title,
                        "date": date_str,
                        "draft": draft,
                        "created": created,
                    }))?
                );
            } else {
                for item in created {
                    println!("Created {}", item["path"].as_str().unwrap_or_default());
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Docs { json: json_out } => {
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "ok": true,
                        "command": "docs",
                        "version": env!("CARGO_PKG_VERSION"),
                        "markdown": REFERENCE_MD,
                    }))?
                );
            } else {
                print!("{}", REFERENCE_MD);
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}
