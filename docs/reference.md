# Daydream Reference

Technical reference for `daydream-rs` configuration, content formats, MiniJinja template context, and CI builds. For a sample config, see [`daydream.example.toml`](../daydream.example.toml).

## CLI

```text
daydream [-c <PATH>] [COMMAND]
```

Omitting a subcommand runs `daydream build`.

| Command | Flags | Description |
| --- | --- | --- |
| `build` | `--drafts`, `-v/--variant <NAME>`, `--all`, `--json` | Render the site (or a single variant) into `output_dir`. |
| `check` | `--drafts`, `-v/--variant <NAME>`, `--all`, `--strict`, `--json` | Validate config, content, data, paths, and templates in memory without writing to `output_dir`. |
| `inspect` | `--drafts`, `-v/--variant <NAME>`, `--json` | Inspect resolved config, variants, posts, pages, missing translations, templates, and data keys. |
| `serve` | `--drafts`, `-v/--variant <NAME>`, `-p/--port <2005>`, `-b/--bind <127.0.0.1>` | Local HTTP server with auto-rebuild and LiveReload (`--port 0` binds an ephemeral port). |
| `new <slug>` | `-t/--title <TITLE>`, `-l/--lang <en\|pt-br\|both>`, `--publish`, `--json` | Create Markdown post skeleton(s) in `content_dir` (`draft = true` by default). |
| `docs` | `--json` | Print this embedded technical reference directly from the installed binary. |

When `--json` is passed, both successful results and errors are printed as structured JSON on stdout (`{"ok": true|false, ...}`) with standard exit codes (`0` on success, `1` on failure).

## Configuration (`daydream.toml`)

Relative paths are resolved against the directory containing `daydream.toml`.

### Global Keys

| Key | Default | Notes |
| --- | --- | --- |
| `site_title` | *(required)* | Site name. |
| `author` | *(required)* | Author name. |
| `base_url` | *(required)* | Public base URL (e.g. `https://example.com`). |
| `canonical_base_url` | `base_url` | Shared canonical domain for `<link rel="canonical">` across variants. |
| `subtitle_en` / `subtitle_pt` | `"Personal Website & Blog"` / `"Site Pessoal & Blog"` | Default localized descriptions. |
| `footer_text` | `"Generated with daydream-rs."` | Footer string exposed to templates. |
| `default_og_image` | `None` | Fallback OpenGraph/Twitter image (relative to site root or full URL). |
| `content_dir` | `"content"` | Root for blog posts (`en/`, `pt-br/`). |
| `pages_dir` | `"<content_dir>/pages"` | Root for bilingual static pages (`en/`, `pt-br/`). |
| `data_dir` | `"data"` | Directory of `.toml` files exposed under `data`. |
| `templates_dir` | `"templates"` | MiniJinja templates directory. |
| `output_dir` | `"."` | Build output directory. |
| `blog_enabled` | `true` | Set to `false` to skip loading/rendering blog posts and `blog.html`. |
| `default_variant` | `None` | Default variant used by `daydream serve` when multiple variants exist. |
| `shared_static_dirs` | `[]` | Static asset directories copied for every build/variant. |
| `static_dirs` | `[]` | Static asset directories copied after `shared_static_dirs`. |
| `[extra]` | `{}` | Arbitrary TOML table exposed as `extra` in templates. |

### Multi-Variant Builds (`[variants.<name>]`)

Define named `[variants.<name>]` sections to render the same content and data into separate themes or subdomains. A variant can override:

`base_url`, `canonical_base_url`, `templates_dir`, `output_dir`, `blog_enabled`, `default_og_image`, `footer_text`, `subtitle_en`, `subtitle_pt`, `static_dirs` (appended after top-level `shared_static_dirs` and `static_dirs`), and `[variants.<name>.extra]` (merged on top of global `[extra]`).

**Target resolution:**
- `daydream build` builds every configured variant (or the base config if none are defined); pass `--variant <name>` to build just one.
- `daydream serve` uses `--variant <name>`, falling back to `default_variant` (or the sole variant if only one is defined).

**Output cleaning & asset copy order:**
- When `output_dir` is strictly separate from `daydream.toml` and all configured source/static directories (e.g. `dist/classic`), Daydream cleans `output_dir` before building.
- Build order: clean (if safe) → copy `shared_static_dirs` → copy `static_dirs` (global, then variant) → write rendered HTML. `.git`, `.DS_Store`, `Thumbs.db`, and `*~` files are skipped.

## Content & Data

### Blog Posts (`content/{en,pt-br}/*.md`)

Frontmatter is delimited by `+++` (TOML):

| Field | Required | Default | Notes |
| --- | --- | --- | --- |
| `title` | yes | — | Post title. |
| `slug` | yes | — | Output becomes `blog/<slug>.html` (or `pt-br/blog/<slug>.html`). Matching slugs across languages link automatically. |
| `date` | yes | — | `YYYY-MM-DD`. |
| `summary` | yes | — | Short summary (also used for `og_description`). |
| `image` | no | first post image → `default_og_image` | Social preview image path or URL. |
| `tags` | no | `[]` | List of tag strings. |
| `draft` | no | `false` | Excluded unless `--drafts` is passed. |

Images with a title attribute render as `<figure>` with `<figcaption>`:

```markdown
![Accessible alt text](img/blog/chart.png "Figure 1: Visible caption.")
```

### Static Pages (`content/pages/{en,pt-br}/*.md`)

Static pages use the same `+++` frontmatter format and render through any template in `templates_dir`:

| Field | Required | Default | Notes |
| --- | --- | --- | --- |
| `title` | yes | — | Page title. |
| `output` | no | `<filename>.html` | Path relative to the language root (e.g. `projects.html`, `notes/index.html`). |
| `template` | no | `"page.html"` | Template name in `templates_dir`. |
| `description` | no | `subtitle_en` / `subtitle_pt` | Used for `og_description`. |
| `image` | no | first page image → `default_og_image` | Social preview image. |
| `og_type` | no | `"website"` | OpenGraph `og:type`. |
| `draft` | no | `false` | Excluded unless `--drafts` is passed. |
| `[extra]` | no | `{}` | Arbitrary fields exposed as `page.meta.extra`. |

```markdown
+++
title = "Projects - Your Name"
output = "projects.html"
template = "projects.html"
description = "Selected software projects."

[extra]
cta = "Optional arbitrary field"
+++

Optional Markdown body rendered as `page.html_body`.
```

### Structured Data (`data/*.toml`)

All `.toml` files under `data_dir` are loaded recursively into `data` in every template:
- `data/projects.toml` → `data.projects`
- `data/nested/nav.toml` → `data.nested.nav`

## Templates & Context (MiniJinja)

Every `.html`, `.htm`, `.jinja`, and `.j2` file under `templates_dir` (including nested subdirectories like `partials/`) is loaded automatically. Built-in fallbacks exist for `base.html`, `blog_index.html`, and `post.html` when not overridden. MiniJinja runs with `UndefinedBehavior::SemiStrict`: undefined variables fail when printed or iterated, while truthiness checks like `{% if extra.optional %}` evaluate to `false`.

### Global Context Variables

| Variable | Description |
| --- | --- |
| `lang_code`, `is_pt` | `"en"` / `"pt-BR"` and boolean flag for Portuguese. |
| `page_title`, `site_title`, `author`, `base_url` | Document title and site metadata. |
| `subtitle_en`, `subtitle_pt`, `footer_text` | Localized subtitles and footer text. |
| `blog_enabled` | Whether blog rendering is enabled for this build. |
| `variant` | Active variant name (or `none` when no variants are configured). |
| `variants` | Map of all variants (`name`, `base_url`, `blog_enabled`, merged `extra`). |
| `extra` | Global `[extra]` merged with active variant `[variants.<name>.extra]`. |
| `data` | Recursive map of all `.toml` files loaded from `data_dir`. |
| `og_type`, `og_title`, `og_description`, `og_url`, `og_locale`, `og_image` | OpenGraph metadata. |
| `canonical_url`, `twitter_card` | Canonical URL and `"summary_large_image"` / `"summary"`. |
| `abs_hreflang_en`, `abs_hreflang_pt` | Absolute `hreflang` URLs for EN and PT-BR counterparts. |

### Bilingual Link Variables (flattened into context, `post`, and `page`)

| Variable | Description |
| --- | --- |
| `rel_path` | Path from site root (e.g. `blog/hello.html`, `pt-br/projects.html`). |
| `url_path` | Clean URL path from site root (strips `index.html`, e.g. `""`, `"pt-br/"`). |
| `root_prefix` / `lang_prefix` | Relative `../` prefixes to site root and current language root. |
| `has_translation` | `true` when matching EN and PT-BR versions exist. |
| `language_switch_href` | Relative link to the counterpart (or language fallback). |
| `hreflang_en`, `hreflang_pt` | Relative links to EN and PT-BR versions. |
| `en_rel_path`, `pt_rel_path` | Site-root relative paths to EN and PT-BR counterparts. |

### Template-Specific Variables

- **`blog_index.html`**: `posts` (list of `Post` for the current language, newest first).
- **`post.html`**: `post` (`meta`, `lang`, `formatted_date`, `iso_date`, `html_body`, `reading_time_min`, `index_href`, plus all bilingual link fields).
- **Static page templates**: `page` (`meta`, `output`, `lang`, `html_body`, plus all bilingual link fields) and `posts` (current language posts).

## Agentic & Automated Workflows

Daydream is designed for non-interactive automation and AI coding agents:

1. Run `daydream docs` to read the exact reference embedded in the installed binary.
2. Run `daydream inspect --json` to discover variants, posts, pages, templates, `data` keys, and untranslated items.
3. Create drafts safely with `daydream new <slug> --title "..." --json`.
4. Run `daydream check --json` (optionally `--drafts` and `--strict`) to aggregate all schema, collision, template, translation, and local asset diagnostics without touching `output_dir`.
5. Run `daydream build --json` to build and inspect `counts` and `generated_files`.

## CI & Deployment

Example build command for Cloudflare Pages (or similar Linux `x86_64` CI runners) using a pinned release binary:

```bash
DAYDREAM_VERSION="${DAYDREAM_VERSION:-v0.3.0}"
curl -fsSL "https://github.com/lucastslv/daydream-rs/releases/download/${DAYDREAM_VERSION}/daydream-x86_64-unknown-linux-musl.tar.gz" | tar -xz -C /tmp
/tmp/daydream --version
/tmp/daydream build --variant classic
```
