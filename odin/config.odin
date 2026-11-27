package daydream

import "core:fmt"
import "core:os"
import "core:path/filepath"
import "core:strings"

Config :: struct {
	site_title:       string,
	author:           string,
	base_url:         string,
	subtitle_en:      string,
	subtitle_pt:      string,
	footer_text:      string,
	default_og_image: string,
	content_dir:      string,
	output_dir:       string,
}

default_config :: proc() -> Config {
	return Config{
		subtitle_en = "Personal Website & Blog",
		subtitle_pt = "Site Pessoal & Blog",
		footer_text = "Generated with daydream (Odin PoC).",
		content_dir = "content",
		output_dir  = ".",
	}
}

Error :: Maybe(string)

join_path :: proc(elems: []string, allocator := context.allocator) -> string {
	p, _ := filepath.join(elems, allocator)
	return p
}

load_config :: proc(path: string, allocator := context.allocator) -> (cfg: Config, err: Error) {
	data, read_err := os.read_entire_file(path, allocator)
	if read_err != nil {
		return {}, fmt.tprintf("failed to read config '%s': %v", path, read_err)
	}

	cfg = parse_config_str(string(data), allocator) or_return

	// Resolve relative directories against the directory containing daydream.toml
	base_dir := filepath.dir(path)
	if base_dir != "" && base_dir != "." {
		if !filepath.is_abs(cfg.content_dir) {
			cfg.content_dir = join_path({base_dir, cfg.content_dir}, allocator)
		}
		if !filepath.is_abs(cfg.output_dir) {
			cfg.output_dir = join_path({base_dir, cfg.output_dir}, allocator)
		}
	}

	return cfg, nil
}

parse_config_str :: proc(raw: string, allocator := context.allocator) -> (cfg: Config, err: Error) {
	cfg = default_config()
	kv := parse_flat_toml(raw, allocator)

	if v, ok := kv["site_title"]; ok       do cfg.site_title = unquote_toml_string(v)
	if v, ok := kv["author"]; ok           do cfg.author = unquote_toml_string(v)
	if v, ok := kv["base_url"]; ok         do cfg.base_url = unquote_toml_string(v)
	if v, ok := kv["subtitle_en"]; ok      do cfg.subtitle_en = unquote_toml_string(v)
	if v, ok := kv["subtitle_pt"]; ok      do cfg.subtitle_pt = unquote_toml_string(v)
	if v, ok := kv["footer_text"]; ok      do cfg.footer_text = unquote_toml_string(v)
	if v, ok := kv["default_og_image"]; ok do cfg.default_og_image = unquote_toml_string(v)
	if v, ok := kv["content_dir"]; ok      do cfg.content_dir = unquote_toml_string(v)
	if v, ok := kv["output_dir"]; ok       do cfg.output_dir = unquote_toml_string(v)

	if cfg.site_title == "" {
		return {}, "missing required field 'site_title' in daydream.toml"
	}
	return cfg, nil
}

// Minimal flat key = value parser for daydream.toml and +++ frontmatter.
parse_flat_toml :: proc(raw: string, allocator := context.allocator) -> map[string]string {
	kv := make(map[string]string, allocator = allocator)
	rest := raw
	for line in strings.split_lines_iterator(&rest) {
		trimmed := strings.trim_space(line)
		if trimmed == "" || strings.has_prefix(trimmed, "#") {
			continue
		}
		eq := strings.index_byte(trimmed, '=')
		if eq < 0 {
			continue
		}
		key := strings.trim_space(trimmed[:eq])
		val := strings.trim_space(trimmed[eq + 1:])
		kv[key] = val
	}
	return kv
}

unquote_toml_string :: proc(s: string) -> string {
	trimmed := strings.trim_space(s)
	if len(trimmed) >= 2 && trimmed[0] == '"' && trimmed[len(trimmed) - 1] == '"' {
		return trimmed[1 : len(trimmed) - 1]
	}
	return trimmed
}

parse_toml_string_array :: proc(s: string, allocator := context.allocator) -> []string {
	trimmed := strings.trim_space(s)
	if len(trimmed) < 2 || trimmed[0] != '[' || trimmed[len(trimmed) - 1] != ']' {
		return nil
	}
	inner := strings.trim_space(trimmed[1 : len(trimmed) - 1])
	if inner == "" {
		return nil
	}
	items := make([dynamic]string, allocator)
	rest := inner
	for part in strings.split_iterator(&rest, ",") {
		val := unquote_toml_string(part)
		if val != "" {
			append(&items, val)
		}
	}
	return items[:]
}
