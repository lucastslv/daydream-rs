<p align="center">
  <img src="assets/logo.svg" alt="Daydream logo" width="128" />
</p>

<h1 align="center">Daydream</h1>

<p align="center">A minimalist bilingual static site &amp; blog generator written in Rust.</p>

`daydream-rs` is a small personal SSG built to generate bilingual (`en` and `pt-BR`) websites, blogs, and multi-variant themes from a single source of truth ([lucastslv.com](https://lucastslv.com)).

## Features

- **Bilingual blog & static pages:** Markdown with `+++` TOML frontmatter under `content/{en,pt-br}/` (posts) and `content/pages/{en,pt-br}/` (static pages), with automatic EN/PT-BR linking.
- **Structured TOML data:** Any `.toml` file under `data/` is loaded recursively into the template context as `data.<name>`.
- **Dynamic MiniJinja templates & partials:** All `.html`/`.jinja` files under `templates_dir` (including nested `partials/`) are loaded automatically, with built-in fallbacks for `base.html`, `blog_index.html`, and `post.html`.
- **Multi-variant builds:** Define `[variants.<name>]` in `daydream.toml` to render the same content and data into separate themes/subdomains with shared and per-variant static asset directories.
- **SEO & social metadata:** Automatic OpenGraph, Twitter Cards, `canonical_url`, and absolute `hreflang` URLs (`abs_hreflang_en`, `abs_hreflang_pt`).
- **Local dev server:** Built-in HTTP server with auto-rebuild and LiveReload watching content, pages, data, templates, and static assets.

## Installation

### Pre-built Binary (Linux `x86_64`, static `musl`)

Download a pinned release from [GitHub Releases](https://github.com/lucastslv/daydream-rs/releases):

```bash
curl -fsSL "https://github.com/lucastslv/daydream-rs/releases/download/v0.2.0/daydream-x86_64-unknown-linux-musl.tar.gz" | tar -xz
./daydream --version
```

Example Cloudflare Pages build command:

```bash
DAYDREAM_VERSION="${DAYDREAM_VERSION:-v0.2.0}"
curl -fsSL "https://github.com/lucastslv/daydream-rs/releases/download/${DAYDREAM_VERSION}/daydream-x86_64-unknown-linux-musl.tar.gz" | tar -xz -C /tmp
/tmp/daydream --version
/tmp/daydream build --variant classic
```

### From Source

```bash
cargo install --path .
```

## Usage

1. Copy [`daydream.example.toml`](daydream.example.toml) to `daydream.toml` inside your website directory and adjust your metadata.
2. Create a new post (generates Markdown skeletons in `content/en/` and `content/pt-br/`):
   ```bash
   daydream new my-first-post --title "My First Post"
   ```
   *(Use `--lang en` or `--lang pt-br` to create a single-language post.)*
3. Build the site:
   ```bash
   # Build default config, or all configured [variants.*]
   daydream build

   # Build a single variant (e.g. for a Cloudflare Pages project)
   daydream build --variant workbench
   ```
   *(Pass `--drafts` to include draft posts and pages, or `--all` to explicitly build every variant.)*
4. Serve locally with auto-rebuild and LiveReload (defaults to `http://127.0.0.1:2005`):
   ```bash
   daydream serve
   daydream serve --variant workbench
   ```
   *(Supports `--drafts`, `--variant <NAME>`, `--port <PORT>`, and `--bind <ADDR>`.)*

## Content Formats

### Blog Posts (`content/{en,pt-br}/*.md`)

Posts use TOML frontmatter delimited by `+++` followed by standard Markdown:

```markdown
+++
title = "Hello World"
slug = "hello-world"
date = "2026-11-12"
summary = "Short description of the post."
# Optional OpenGraph / social preview image (falls back to first post image, then default_og_image)
# image = "img/blog/cover.png"
tags = ["rust", "notes"]
draft = false
+++

Write your content here...

![Figure 1: Visible caption below the image.](img/blog/chart.png "Accessible alt description for screen readers")
```

Posts sharing the same `slug` across `content/en/` and `content/pt-br/` are automatically linked together via the language switcher.

### Static Pages (`content/pages/{en,pt-br}/*.md`)

Static pages use the same `+++` frontmatter format and render through any template in `templates_dir`:

```markdown
+++
title = "Projects - Your Name"
output = "projects.html" # defaults to <filename>.html
template = "projects.html" # defaults to "page.html"
description = "Selected software projects."
[extra]
cta = "Optional arbitrary fields available as page.meta.extra"
+++

Optional Markdown body rendered as `page.html_body`.
```

### Structured Data (`data/*.toml`)

TOML files in `data_dir` are exposed recursively under `data` in every template (for example, `data/projects.toml` is available as `data.projects`).

### Multi-Variant Builds (`[variants.<name>]`)

```toml
site_title = "Your Name"
author = "Your Name"
base_url = "https://example.com"
canonical_base_url = "https://example.com"
default_variant = "classic"
shared_static_dirs = ["shared"]

[variants.classic]
base_url = "https://example.com"
templates_dir = "variants/classic/templates"
static_dirs = ["variants/classic/static"]
output_dir = "dist/classic"
blog_enabled = true

[variants.workbench]
base_url = "https://workbench.example.com"
templates_dir = "variants/workbench/templates"
static_dirs = ["variants/workbench/static"]
output_dir = "dist/workbench"
blog_enabled = false
```

Each variant receives `variant` (its name), `variants` (a map of all variants with `base_url`, `blog_enabled`, and merged `extra`), `extra`, `url_path`, and `canonical_url` in template context. When `output_dir` is separate from source directories (such as `dist/<variant>`), Daydream safely cleans `output_dir` before copying `shared_static_dirs`, then variant `static_dirs`, and writing rendered HTML.
