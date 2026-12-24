<p align="center">
  <img src="assets/logo.svg" alt="Daydream logo" width="128" />
</p>

<h1 align="center">Daydream</h1>

<p align="center">A minimalist static blog generator written in Rust.</p>

`daydream-rs` is a small personal tool built to generate the bilingual (`en` and `pt-BR`) blog section of my website ([lucastslv.com](https://lucastslv.com)), keeping its classic static HTML/CSS structure.

## Installation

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
3. Build the HTML pages (`blog.html`, `blog/<slug>.html`, and their `pt-br/` counterparts):
   ```bash
   daydream build
   ```
   *(Pass `--drafts` to include posts marked with `draft = true`.)*
4. Serve the site locally with auto-rebuild and LiveReload (defaults to `http://127.0.0.1:2005`):
   ```bash
   daydream serve
   ```
   *(Supports `--drafts`, `--port <PORT>`, and `--bind <ADDR>`.)*

## Post Format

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
