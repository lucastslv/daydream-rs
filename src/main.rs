use std::path::PathBuf;

use anyhow::Result;
use chrono::Local;
use clap::{Parser, Subcommand, ValueEnum};

use daydream_rs::content::{Lang, create_post_skeleton, humanize_slug};
use daydream_rs::{build, config, serve};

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
    },
    /// Serve the site locally with live reload on changes
    Serve {
        /// Include draft posts and pages in the output
        #[arg(long)]
        drafts: bool,
        /// Variant defined under [variants.<name>] to serve
        #[arg(short, long)]
        variant: Option<String>,
        /// Port to listen on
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
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command.unwrap_or(Command::Build {
        drafts: false,
        variant: None,
        all: false,
    }) {
        Command::Build {
            drafts,
            variant,
            all,
        } => {
            let results = build::build_site_targets(&cli.config, variant.as_deref(), all, drafts)?;

            for (cfg, index) in results {
                let prefix = cfg
                    .active_variant
                    .as_deref()
                    .map(|v| format!("[{}] ", v))
                    .unwrap_or_default();
                let total_pages = index.en_pages.len() + index.pt_pages.len();
                if total_pages > 0 {
                    println!(
                        "{}Built {} page(s), {} EN post(s), and {} PT-BR post(s) into '{}'",
                        prefix,
                        total_pages,
                        index.en_posts.len(),
                        index.pt_posts.len(),
                        cfg.output_dir.display()
                    );
                } else {
                    println!(
                        "{}Built {} EN post(s) and {} PT-BR post(s) into '{}'",
                        prefix,
                        index.en_posts.len(),
                        index.pt_posts.len(),
                        cfg.output_dir.display()
                    );
                }
            }
        }
        Command::Serve {
            drafts,
            variant,
            port,
            bind,
        } => {
            serve::run_serve(&cli.config, variant.as_deref(), drafts, &bind, port)?;
        }
        Command::New {
            slug,
            title,
            lang,
            publish,
        } => {
            let cfg = config::Config::load(&cli.config)?;
            let date_str = Local::now().format("%Y-%m-%d").to_string();
            let title = title.unwrap_or_else(|| humanize_slug(&slug));

            let langs: &[Lang] = match lang {
                NewLang::En => &[Lang::En],
                NewLang::PtBr => &[Lang::PtBr],
                NewLang::Both => &[Lang::En, Lang::PtBr],
            };

            for &l in langs {
                let created =
                    create_post_skeleton(&cfg.content_dir, l, &slug, &title, &date_str, !publish)?;
                println!("Created {}", created.display());
            }
        }
    }

    Ok(())
}
