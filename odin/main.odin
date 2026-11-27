package daydream

import "core:fmt"
import "core:mem/virtual"
import "core:os"

main :: proc() {
	// Entire build lives in one virtual arena: zero per-string free() calls!
	arena: virtual.Arena
	if err := virtual.arena_init_growing(&arena); err != nil {
		fmt.eprintln("failed to initialize arena:", err)
		os.exit(1)
	}
	defer virtual.arena_destroy(&arena)

	arena_alloc := virtual.arena_allocator(&arena)

	args := os.args[1:]
	if len(args) == 0 || args[0] == "-h" || args[0] == "--help" {
		print_usage()
		return
	}

	switch args[0] {
	case "build":
		config_path := "daydream.toml"
		include_drafts := false

		for i := 1; i < len(args); i += 1 {
			switch args[i] {
			case "--drafts":
				include_drafts = true
			case "--config", "-c":
				if i + 1 < len(args) {
					i += 1
					config_path = args[i]
				}
			}
		}

		cfg, cfg_err := load_config(config_path, arena_alloc)
		if msg, has_err := cfg_err.?; has_err {
			fmt.eprintln("error:", msg)
			os.exit(1)
		}

		raw_posts, load_err := load_all_posts(cfg.content_dir, arena_alloc)
		if msg, has_err := load_err.?; has_err {
			fmt.eprintln("error:", msg)
			os.exit(1)
		}

		index := build_site_index(raw_posts[:], include_drafts, arena_alloc)
		if msg, has_err := write_site(cfg, index, arena_alloc).?; has_err {
			fmt.eprintln("error:", msg)
			os.exit(1)
		}

		fmt.printf(
			"Built %d EN post(s) and %d PT-BR post(s) into '%s'\n",
			len(index.posts[.En]),
			len(index.posts[.Pt_Br]),
			cfg.output_dir,
		)

	case:
		fmt.eprintf("unknown command: '%s'\n", args[0])
		print_usage()
		os.exit(1)
	}
}

print_usage :: proc() {
	fmt.println(`daydream (Odin PoC) - minimalist bilingual static blog generator

Usage:
  daydream build [--config <path>] [--drafts]`)
}
