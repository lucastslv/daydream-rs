package daydream

import "core:fmt"
import "core:os"
import "core:strings"

// Code-driven HTML rendering: no external template engine needed for 3 small pages.

@(private)
write_page_shell :: proc(
	b: ^strings.Builder,
	cfg: Config,
	lang: Lang,
	page_title: string,
	root_prefix: string,
	lang_prefix: string,
	switch_href: string,
	body_html: string,
) {
	is_pt := lang == .Pt_Br
	subtitle := cfg.subtitle_pt if is_pt else cfg.subtitle_en
	flag_img := "img/en.png" if is_pt else "img/br.png"
	flag_alt := "English" if is_pt else "Português"
	projects_label := "Projetos" if is_pt else "Projects"

	fmt.sbprintf(b, `<!DOCTYPE html>
<html lang="%s">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>%s</title>
  <link rel="stylesheet" href="%sstyle.css">
</head>
<body>
  <div id="container">
    <main id="wrapper">
      <header id="banner">
        <a class="language-switch" href="%s" title="%s">
          <img src="%s%s" alt="%s">
        </a>
        <h1>%s</h1>
        <p>%s</p>
      </header>
      <nav id="nav">
        <ul>
          <li><a href="%sindex.html">Home</a></li>
          <li><a href="%sprojects.html">%s</a></li>
          <li><a class="current" href="%sblog.html">Blog</a></li>
        </ul>
      </nav>
      <section id="page">
%s
      </section>
    </main>
    <footer id="footer">
      <p>%s</p>
    </footer>
  </div>
</body>
</html>
`,
		LANG_CODE[lang],
		escape_html(page_title, b.buf.allocator),
		root_prefix,
		switch_href, flag_alt,
		root_prefix, flag_img, flag_alt,
		escape_html(cfg.site_title, b.buf.allocator),
		escape_html(subtitle, b.buf.allocator),
		lang_prefix, lang_prefix, projects_label, lang_prefix,
		body_html,
		escape_html(cfg.footer_text, b.buf.allocator),
	)
}

render_blog_index :: proc(cfg: Config, lang: Lang, posts: []Post, allocator := context.allocator) -> string {
	is_pt := lang == .Pt_Br
	body := strings.builder_make(allocator)

	heading := "Artigos e Notas" if is_pt else "Posts &amp; Notes"
	read_suffix := "de leitura" if is_pt else "read"

	fmt.sbprintf(&body, "        <div id=\"content\">\n          <h2>%s</h2>\n", heading)
	if len(posts) == 0 {
		empty_msg := "Nenhum artigo publicado ainda." if is_pt else "No posts published yet."
		fmt.sbprintf(&body, "          <p>%s</p>\n", empty_msg)
	} else {
		for post in posts {
			tags_str := strings.join(post.meta.tags, ", ", allocator)
			fmt.sbprintf(&body,
`          <article class="project post-card">
            <h3><a href="%s">%s</a></h3>
            <p class="post-meta">
              <time datetime="%s">%s</time> &middot; %d min %s`,
				post.index_href,
				escape_html(post.meta.title, allocator),
				post.meta.date, post.meta.date,
				post.reading_time_min, read_suffix,
			)
			if tags_str != "" {
				fmt.sbprintf(&body, " &middot; %s", escape_html(tags_str, allocator))
			}
			fmt.sbprintf(&body, "\n            </p>\n            <p>%s</p>\n          </article>\n",
				escape_html(post.meta.summary, allocator),
			)
		}
	}
	strings.write_string(&body, "        </div>")

	root_prefix := "../" if is_pt else ""
	switch_href := "../blog.html" if is_pt else "pt-br/blog.html"
	page_title := fmt.aprintf("Blog - %s", cfg.site_title, allocator = allocator)

	page := strings.builder_make(allocator)
	write_page_shell(&page, cfg, lang, page_title, root_prefix, "", switch_href, strings.to_string(body))
	return strings.to_string(page)
}

render_post :: proc(cfg: Config, post: Post, allocator := context.allocator) -> string {
	is_pt := post.lang == .Pt_Br
	read_suffix := "de leitura" if is_pt else "read"
	back_label := "Voltar para o Blog" if is_pt else "Back to Blog"
	tags_str := strings.join(post.meta.tags, ", ", allocator)

	body := strings.builder_make(allocator)
	fmt.sbprintf(&body,
`        <div id="content" class="post-view">
          <article class="post-article">
            <header class="post-header">
              <h2>%s</h2>
              <p class="post-meta">
                <time datetime="%s">%s</time> &middot; %d min %s`,
		escape_html(post.meta.title, allocator),
		post.meta.date, post.meta.date,
		post.reading_time_min, read_suffix,
	)
	if tags_str != "" {
		fmt.sbprintf(&body, " &middot; %s", escape_html(tags_str, allocator))
	}
	fmt.sbprintf(&body,
`
              </p>
            </header>
            <div class="post-body">
%s
            </div>
            <p class="post-back">
              <a href="%sblog.html">&larr; %s</a>
            </p>
          </article>
        </div>`,
		post.html_body,
		post.lang_prefix, back_label,
	)

	page_title := fmt.aprintf("%s - %s", post.meta.title, cfg.site_title, allocator = allocator)
	page := strings.builder_make(allocator)
	write_page_shell(
		&page,
		cfg,
		post.lang,
		page_title,
		post.root_prefix,
		post.lang_prefix,
		post.language_switch_href,
		strings.to_string(body),
	)
	return strings.to_string(page)
}

write_site :: proc(cfg: Config, index: Site_Index, allocator := context.allocator) -> (err: Error) {
	en_blog_dir := join_path({cfg.output_dir, "blog"}, allocator)
	pt_blog_dir := join_path({cfg.output_dir, "pt-br", "blog"}, allocator)

	if mk_err := os.mkdir_all(en_blog_dir); mk_err != nil {
		return fmt.tprintf("failed to create '%s': %v", en_blog_dir, mk_err)
	}
	if mk_err := os.mkdir_all(pt_blog_dir); mk_err != nil {
		return fmt.tprintf("failed to create '%s': %v", pt_blog_dir, mk_err)
	}

	// Blog indexes
	index_paths := [Lang]string {
		.En    = join_path({cfg.output_dir, "blog.html"}, allocator),
		.Pt_Br = join_path({cfg.output_dir, "pt-br", "blog.html"}, allocator),
	}

	for lang in Lang {
		html := render_blog_index(cfg, lang, index.posts[lang][:], allocator)
		if w_err := os.write_entire_file(index_paths[lang], html); w_err != nil {
			return fmt.tprintf("failed to write '%s': %v", index_paths[lang], w_err)
		}

		for post in index.posts[lang] {
			post_html := render_post(cfg, post, allocator)
			dest := join_path({cfg.output_dir, post.rel_path}, allocator)
			if w_err := os.write_entire_file(dest, post_html); w_err != nil {
				return fmt.tprintf("failed to write '%s': %v", dest, w_err)
			}
		}
	}

	return nil
}
