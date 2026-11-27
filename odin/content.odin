package daydream

import "core:fmt"
import "core:os"
import "core:slice"
import "core:strings"

Lang :: enum {
	En,
	Pt_Br,
}

// Enumerated arrays: compile-time checked lookup tables indexed directly by enum!
LANG_CODE := [Lang]string {
	.En    = "en",
	.Pt_Br = "pt-BR",
}

LANG_DIR := [Lang]string {
	.En    = "en",
	.Pt_Br = "pt-br",
}

LANG_ROOT_PREFIX := [Lang]string {
	.En    = "../",
	.Pt_Br = "../../",
}

Frontmatter :: struct {
	title:   string,
	slug:    string,
	date:    string, // YYYY-MM-DD
	summary: string,
	image:   string,
	tags:    []string,
	draft:   bool,
}

Post :: struct {
	meta:                 Frontmatter,
	lang:                 Lang,
	html_body:            string,
	reading_time_min:     int,
	rel_path:             string,
	index_href:           string,
	root_prefix:          string,
	lang_prefix:          string,
	language_switch_href: string,
}

Site_Index :: struct {
	posts: [Lang][dynamic]Post,
}

split_frontmatter :: proc(input: string) -> (fm: string, body: string, err: Error) {
	trimmed := strings.trim_left_space(input)
	if !strings.has_prefix(trimmed, "+++") {
		return "", "", "missing opening '+++' frontmatter delimiter"
	}
	rest := trimmed[3:]
	end_idx := strings.index(rest, "\n+++")
	if end_idx < 0 {
		return "", "", "missing closing '+++' frontmatter delimiter"
	}
	fm = strings.trim_space(rest[:end_idx])
	body = strings.trim_left(rest[end_idx + 4:], "\r\n")
	return fm, body, nil
}

parse_post_str :: proc(input: string, lang: Lang, allocator := context.allocator) -> (post: Post, err: Error) {
	fm_str, md_body := split_frontmatter(input) or_return
	kv := parse_flat_toml(fm_str, allocator)

	meta := Frontmatter{
		title   = unquote_toml_string(kv["title"]),
		slug    = unquote_toml_string(kv["slug"]),
		date    = unquote_toml_string(kv["date"]),
		summary = unquote_toml_string(kv["summary"]),
		image   = unquote_toml_string(kv["image"]),
		tags    = parse_toml_string_array(kv["tags"], allocator),
		draft   = strings.trim_space(kv["draft"]) == "true",
	}

	if meta.title == "" || meta.slug == "" || meta.date == "" {
		return {}, "frontmatter requires 'title', 'slug', and 'date'"
	}

	rendered := render_markdown(md_body, LANG_ROOT_PREFIX[lang], allocator)
	if meta.image == "" {
		meta.image = rendered.first_image
	}

	return Post{
		meta             = meta,
		lang             = lang,
		html_body        = rendered.html,
		reading_time_min = rendered.reading_time_min,
	}, nil
}

load_all_posts :: proc(content_dir: string, allocator := context.allocator) -> (posts: [dynamic]Post, err: Error) {
	posts = make([dynamic]Post, allocator)

	for lang in Lang {
		lang_dir := join_path({content_dir, LANG_DIR[lang]}, allocator)
		if !os.exists(lang_dir) {
			continue
		}

		entries, dir_err := os.read_all_directory_by_path(lang_dir, allocator)
		if dir_err != nil {
			return nil, fmt.tprintf("failed to read directory '%s': %v", lang_dir, dir_err)
		}

		for entry in entries {
			if entry.type != .Regular || !strings.has_suffix(entry.name, ".md") {
				continue
			}
			raw, read_err := os.read_entire_file(entry.fullpath, allocator)
			if read_err != nil {
				return nil, fmt.tprintf("failed to read '%s': %v", entry.fullpath, read_err)
			}
			post, parse_err := parse_post_str(string(raw), lang, allocator)
			if msg, has_err := parse_err.?; has_err {
				return nil, fmt.tprintf("%s: %s", entry.fullpath, msg)
			}
			append(&posts, post)
		}
	}

	return posts, nil
}

build_site_index :: proc(raw_posts: []Post, include_drafts: bool, allocator := context.allocator) -> Site_Index {
	slugs: [Lang]map[string]struct{}
	for lang in Lang {
		slugs[lang] = make(map[string]struct{}, allocator = allocator)
	}

	for p in raw_posts {
		if !include_drafts && p.meta.draft do continue
		slugs[p.lang][p.meta.slug] = {}
	}

	index: Site_Index
	for lang in Lang {
		index.posts[lang] = make([dynamic]Post, allocator)
	}

	for p in raw_posts {
		if !include_drafts && p.meta.draft do continue

		post := p
		post.root_prefix = LANG_ROOT_PREFIX[p.lang]
		post.lang_prefix = "../"
		post.index_href = fmt.aprintf("blog/%s.html", p.meta.slug, allocator = allocator)

		switch p.lang {
		case .En:
			post.rel_path = fmt.aprintf("blog/%s.html", p.meta.slug, allocator = allocator)
			if p.meta.slug in slugs[.Pt_Br] {
				post.language_switch_href = fmt.aprintf("../pt-br/blog/%s.html", p.meta.slug, allocator = allocator)
			} else {
				post.language_switch_href = "../pt-br/blog.html"
			}
		case .Pt_Br:
			post.rel_path = fmt.aprintf("pt-br/blog/%s.html", p.meta.slug, allocator = allocator)
			if p.meta.slug in slugs[.En] {
				post.language_switch_href = fmt.aprintf("../../blog/%s.html", p.meta.slug, allocator = allocator)
			} else {
				post.language_switch_href = "../../blog.html"
			}
		}

		append(&index.posts[p.lang], post)
	}

	// Sort each language's posts descending by ISO date, then ascending by slug
	for lang in Lang {
		slice.sort_by(index.posts[lang][:], proc(a, b: Post) -> bool {
			if a.meta.date != b.meta.date {
				return a.meta.date > b.meta.date
			}
			return a.meta.slug < b.meta.slug
		})
	}

	return index
}
