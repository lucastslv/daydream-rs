<p align="center">
  <img src="assets/logo.svg" alt="Daydream logo" width="128" />
</p>

<h1 align="center">Daydream</h1>

<p align="center">A minimalist bilingual static site &amp; blog generator written in Rust.</p>

`daydream-rs` is a small personal SSG for bilingual (`en` and `pt-BR`) websites and blogs with shared content across multiple themes and variants, built for my website ([lucastslv.com](https://lucastslv.com)).

## Installation

Download the latest static Linux (`x86_64`) binary from [GitHub Releases](https://github.com/lucastslv/daydream-rs/releases):

```bash
curl -fsSL https://github.com/lucastslv/daydream-rs/releases/latest/download/daydream-x86_64-unknown-linux-musl.tar.gz | tar -xz
```

Or build from source:

```bash
cargo install --path .
```

## Usage

1. Copy [`daydream.example.toml`](daydream.example.toml) to `daydream.toml` in your site directory.
2. Create a new bilingual post (created with `draft = true` by default; pass `--publish` for `draft = false`):
   ```bash
   daydream new my-first-post --title "My First Post"
   ```
3. Validate, build, or serve locally with LiveReload (`http://127.0.0.1:2005`):
   ```bash
   daydream check
   daydream build
   daydream serve --drafts
   ```

Run `daydream --help` for all options (`check`, `inspect`, `docs`, `--json`, `--strict`, `--drafts`, `--variant`, `--port`, etc.).

## Project Layout

```text
daydream.toml
content/{en,pt-br}/*.md         # blog posts
content/pages/{en,pt-br}/*.md   # static pages
data/*.toml                     # structured data (available as data.<name>)
templates/                      # MiniJinja templates & partials
```

## Post Format

Posts use TOML frontmatter delimited by `+++` followed by Markdown:

```markdown
+++
title = "Hello World"
slug = "hello-world"
date = "2026-11-12"
summary = "Short description of the post."
tags = ["rust", "notes"]
draft = false
+++

Write your content here...

![Accessible alt text](img/blog/chart.png "Figure 1: Visible caption below the image.")
```

Posts sharing the same `slug` across `en/` and `pt-br/` are linked automatically. Static pages under `content/pages/{en,pt-br}/` use the same `+++` format with `output` and `template`.

## Reference

See [`docs/reference.md`](docs/reference.md) for the full configuration schema, multi-variant builds, template context variables, and CI deployment examples.
