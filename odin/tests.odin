package daydream

import "core:mem/virtual"
import "core:strings"
import "core:testing"

@(test)
test_parse_post_and_figure :: proc(t: ^testing.T) {
	arena: virtual.Arena
	_ = virtual.arena_init_growing(&arena)
	defer virtual.arena_destroy(&arena)
	alloc := virtual.arena_allocator(&arena)

	raw := `+++
title = "Hello Odin"
slug = "hello-odin"
date = "2026-11-26"
summary = "Testing Odin PoC."
tags = ["odin", "ssg"]
draft = false
+++

# Intro

This is **bold** and *italic* with ` + "`code`" + `.

![Figura 1: Gráfico](img/blog/chart.png "Descrição acessível")
`
	post, err := parse_post_str(raw, .Pt_Br, alloc)
	testing.expect_value(t, err, nil)
	testing.expect_value(t, post.meta.title, "Hello Odin")
	testing.expect_value(t, post.meta.slug, "hello-odin")
	testing.expect_value(t, len(post.meta.tags), 2)
	testing.expect_value(t, post.meta.image, "img/blog/chart.png")

	testing.expect(t, strings.contains(post.html_body, "<h1>Intro</h1>"))
	testing.expect(t, strings.contains(post.html_body, "<strong>bold</strong>"))
	testing.expect(t, strings.contains(post.html_body, "<em>italic</em>"))
	testing.expect(t, strings.contains(post.html_body, "<code>code</code>"))
	testing.expect(
		t,
		strings.contains(
			post.html_body,
			`<figure class="post-figure"><img src="../../img/blog/chart.png" alt="Descrição acessível" loading="lazy"><figcaption>Figura 1: Gráfico</figcaption></figure>`,
		),
	)
}

@(test)
test_bilingual_linking_and_sorting :: proc(t: ^testing.T) {
	arena: virtual.Arena
	_ = virtual.arena_init_growing(&arena)
	defer virtual.arena_destroy(&arena)
	alloc := virtual.arena_allocator(&arena)

	raw_posts := []Post{
		{meta = {title = "Older", slug = "older", date = "2026-01-10"}, lang = .En},
		{meta = {title = "Newer", slug = "newer", date = "2026-11-12"}, lang = .En},
		{meta = {title = "Mais Novo", slug = "newer", date = "2026-11-12"}, lang = .Pt_Br},
		{meta = {title = "Draft", slug = "secret", date = "2026-12-01", draft = true}, lang = .En},
	}

	index := build_site_index(raw_posts, false, alloc)
	testing.expect_value(t, len(index.posts[.En]), 2)
	testing.expect_value(t, len(index.posts[.Pt_Br]), 1)

	// Descending date sort
	testing.expect_value(t, index.posts[.En][0].meta.slug, "newer")
	testing.expect_value(t, index.posts[.En][1].meta.slug, "older")

	// Cross-language links
	testing.expect_value(t, index.posts[.En][0].language_switch_href, "../pt-br/blog/newer.html")
	testing.expect_value(t, index.posts[.Pt_Br][0].language_switch_href, "../../blog/newer.html")
	testing.expect_value(t, index.posts[.En][1].language_switch_href, "../pt-br/blog.html")
}

@(test)
test_render_index_and_post :: proc(t: ^testing.T) {
	arena: virtual.Arena
	_ = virtual.arena_init_growing(&arena)
	defer virtual.arena_destroy(&arena)
	alloc := virtual.arena_allocator(&arena)

	cfg := default_config()
	cfg.site_title = "Example Author"

	raw_posts := []Post{
		{
			meta             = {title = "Hello Odin", slug = "hello-odin", date = "2026-11-26", summary = "First post.", tags = {"odin"}},
			lang             = .En,
			html_body        = "<p>Hello world</p>",
			reading_time_min = 1,
		},
	}

	index := build_site_index(raw_posts, false, alloc)
	idx_html := render_blog_index(cfg, .En, index.posts[.En][:], alloc)
	testing.expect(t, strings.contains(idx_html, "Hello Odin"))
	testing.expect(t, strings.contains(idx_html, `href="blog/hello-odin.html"`))

	post_html := render_post(cfg, index.posts[.En][0], alloc)
	testing.expect(t, strings.contains(post_html, "<p>Hello world</p>"))
	testing.expect(t, strings.contains(post_html, `href="../blog.html"`))
}
