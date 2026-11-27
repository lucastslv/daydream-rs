package daydream

import "core:fmt"
import "core:strings"

// Minimal pure-Odin Markdown renderer for the PoC (zero external C libs needed).
// Once libcmark is installed on the system, this can be swapped for:
//     import cm "vendor:commonmark"
// walking cm.iter_new(root) to rewrite .Image nodes into <figure> HTML blocks.

Rendered_Markdown :: struct {
	html:             string,
	reading_time_min: int,
	first_image:      string,
}

render_markdown :: proc(md: string, root_prefix: string, allocator := context.allocator) -> Rendered_Markdown {
	b := strings.builder_make(allocator)
	first_image := ""

	rest := md
	in_paragraph := false

	close_paragraph :: proc(b: ^strings.Builder, in_p: ^bool) {
		if in_p^ {
			strings.write_string(b, "</p>\n")
			in_p^ = false
		}
	}

	for raw_line in strings.split_lines_iterator(&rest) {
		line := strings.trim_space(raw_line)
		if line == "" {
			close_paragraph(&b, &in_paragraph)
			continue
		}

		// Headings: #, ##, ###
		if strings.has_prefix(line, "### ") {
			close_paragraph(&b, &in_paragraph)
			strings.write_string(&b, "<h3>")
			write_inline_markdown(&b, line[4:])
			strings.write_string(&b, "</h3>\n")
			continue
		}
		if strings.has_prefix(line, "## ") {
			close_paragraph(&b, &in_paragraph)
			strings.write_string(&b, "<h2>")
			write_inline_markdown(&b, line[3:])
			strings.write_string(&b, "</h2>\n")
			continue
		}
		if strings.has_prefix(line, "# ") {
			close_paragraph(&b, &in_paragraph)
			strings.write_string(&b, "<h1>")
			write_inline_markdown(&b, line[2:])
			strings.write_string(&b, "</h1>\n")
			continue
		}

		// Standalone image: ![figcaption](url "alt") -> <figure class="post-figure">
		if fig, img_url, ok := try_parse_figure(line, root_prefix, allocator); ok {
			close_paragraph(&b, &in_paragraph)
			if first_image == "" && img_url != "" {
				first_image = img_url
			}
			strings.write_string(&b, fig)
			strings.write_byte(&b, '\n')
			continue
		}

		if !in_paragraph {
			strings.write_string(&b, "<p>")
			in_paragraph = true
		} else {
			strings.write_byte(&b, ' ')
		}
		write_inline_markdown(&b, line)
	}

	close_paragraph(&b, &in_paragraph)

	words := count_words(md)
	reading_time := max(words / 200, 1)

	return Rendered_Markdown{
		html             = strings.to_string(b),
		reading_time_min = reading_time,
		first_image      = first_image,
	}
}

@(private)
try_parse_figure :: proc(line: string, root_prefix: string, allocator := context.allocator) -> (html: string, raw_url: string, ok: bool) {
	if !strings.has_prefix(line, "![") || !strings.has_suffix(line, ")") {
		return "", "", false
	}
	mid := strings.index(line, "](")
	if mid < 0 {
		return "", "", false
	}

	caption := line[2:mid]
	inside := strings.trim_space(line[mid + 2 : len(line) - 1])

	url := inside
	alt := ""

	// Optional "alt" title inside parentheses: url "alt text"
	if q_start := strings.index_byte(inside, '"'); q_start > 0 && strings.has_suffix(inside, "\"") {
		url = strings.trim_space(inside[:q_start])
		alt = inside[q_start + 1 : len(inside) - 1]
	}

	if alt == "" {
		alt = strings.trim_space(caption)
	}

	resolved := resolve_image_url(url, root_prefix, allocator)
	escaped_url := escape_html(resolved, allocator)
	escaped_alt := escape_html(alt, allocator)

	if strings.trim_space(caption) == "" {
		html = fmt.aprintf(
			`<figure class="post-figure"><img src="%s" alt="%s" loading="lazy"></figure>`,
			escaped_url, escaped_alt,
			allocator = allocator,
		)
	} else {
		cap_b := strings.builder_make(allocator)
		write_inline_markdown(&cap_b, caption)
		html = fmt.aprintf(
			`<figure class="post-figure"><img src="%s" alt="%s" loading="lazy"><figcaption>%s</figcaption></figure>`,
			escaped_url, escaped_alt, strings.to_string(cap_b),
			allocator = allocator,
		)
	}

	return html, url, true
}

@(private)
resolve_image_url :: proc(url: string, root_prefix: string, allocator := context.allocator) -> string {
	prefixes := []string{"http://", "https://", "data:", "/", "./", "../", "#"}
	for p in prefixes {
		if strings.has_prefix(url, p) {
			return url
		}
	}
	return strings.concatenate({root_prefix, url}, allocator)
}

@(private)
write_inline_markdown :: proc(b: ^strings.Builder, s: string) {
	i := 0
	for i < len(s) {
		// **bold**
		if i + 1 < len(s) && s[i] == '*' && s[i + 1] == '*' {
			if end := strings.index(s[i + 2:], "**"); end >= 0 {
				strings.write_string(b, "<strong>")
				write_escaped_html(b, s[i + 2 : i + 2 + end])
				strings.write_string(b, "</strong>")
				i += 4 + end
				continue
			}
		}
		// *italic*
		if s[i] == '*' {
			if end := strings.index_byte(s[i + 1:], '*'); end > 0 {
				strings.write_string(b, "<em>")
				write_escaped_html(b, s[i + 1 : i + 1 + end])
				strings.write_string(b, "</em>")
				i += 2 + end
				continue
			}
		}
		// `inline code`
		if s[i] == '`' {
			if end := strings.index_byte(s[i + 1:], '`'); end > 0 {
				strings.write_string(b, "<code>")
				write_escaped_html(b, s[i + 1 : i + 1 + end])
				strings.write_string(b, "</code>")
				i += 2 + end
				continue
			}
		}
		write_escaped_byte(b, s[i])
		i += 1
	}
}

escape_html :: proc(s: string, allocator := context.allocator) -> string {
	b := strings.builder_make(allocator)
	write_escaped_html(&b, s)
	return strings.to_string(b)
}

write_escaped_html :: proc(b: ^strings.Builder, s: string) {
	for i in 0 ..< len(s) {
		write_escaped_byte(b, s[i])
	}
}

@(private)
write_escaped_byte :: proc(b: ^strings.Builder, c: byte) {
	switch c {
	case '&': strings.write_string(b, "&amp;")
	case '<': strings.write_string(b, "&lt;")
	case '>': strings.write_string(b, "&gt;")
	case '"': strings.write_string(b, "&quot;")
	case:     strings.write_byte(b, c)
	}
}

@(private)
count_words :: proc(s: string) -> int {
	count := 0
	in_word := false
	for i in 0 ..< len(s) {
		is_space := s[i] == ' ' || s[i] == '\t' || s[i] == '\n' || s[i] == '\r'
		if !is_space && !in_word {
			count += 1
			in_word = true
		} else if is_space {
			in_word = false
		}
	}
	return count
}
