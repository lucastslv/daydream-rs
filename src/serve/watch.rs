use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, SystemTime};

use chrono::Local;

use crate::build::{build_site_for_serve, is_safe_output_dir_to_clean};
use crate::config::Config;

pub(super) fn watch_loop(
    config_path: PathBuf,
    variant: Option<String>,
    drafts: bool,
    mut current_cfg: Config,
    version: Arc<AtomicU64>,
    output_dir_lock: Arc<RwLock<PathBuf>>,
) {
    let mut prev_state = snapshot_watched_files(&config_path, &current_cfg);

    loop {
        thread::sleep(Duration::from_millis(350));
        let next_state = snapshot_watched_files(&config_path, &current_cfg);

        if next_state != prev_state {
            let changed_needs_rebuild =
                has_source_changes(&prev_state, &next_state, &config_path, &current_cfg);
            prev_state = next_state;

            if changed_needs_rebuild {
                match build_site_for_serve(&config_path, variant.as_deref(), drafts) {
                    Ok((new_cfg, index)) => {
                        if let Ok(mut w) = output_dir_lock.write() {
                            *w = new_cfg.output_dir.clone();
                        }
                        current_cfg = new_cfg;
                        // Re-snapshot after build so generated files don't re-trigger
                        prev_state = snapshot_watched_files(&config_path, &current_cfg);
                        version.fetch_add(1, Ordering::SeqCst);
                        println!(
                            "[{}] Change detected -> rebuilt {} page(s), {} EN and {} PT-BR post(s)",
                            Local::now().format("%H:%M:%S"),
                            index.en_pages.len() + index.pt_pages.len(),
                            index.en_posts.len(),
                            index.pt_posts.len()
                        );
                    }
                    Err(err) => {
                        eprintln!(
                            "[{}] Build error: {:#}",
                            Local::now().format("%H:%M:%S"),
                            err
                        );
                    }
                }
            } else {
                // Static asset in output_dir changed (e.g. style.css or index.html)
                version.fetch_add(1, Ordering::SeqCst);
                println!(
                    "[{}] Static asset change detected -> reloading browser",
                    Local::now().format("%H:%M:%S")
                );
            }
        }
    }
}

fn has_source_changes(
    prev: &HashMap<PathBuf, SystemTime>,
    next: &HashMap<PathBuf, SystemTime>,
    config_path: &Path,
    cfg: &Config,
) -> bool {
    let mut changed_paths = Vec::new();
    for (k, v) in next {
        if prev.get(k) != Some(v) {
            changed_paths.push(k.as_path());
        }
    }
    for k in prev.keys() {
        if !next.contains_key(k) {
            changed_paths.push(k.as_path());
        }
    }

    let pages_dir = cfg.resolved_pages_dir();
    let static_dirs = cfg.all_static_dirs();

    changed_paths.iter().any(|p| {
        *p == config_path
            || p.starts_with(&cfg.content_dir)
            || p.starts_with(&pages_dir)
            || p.starts_with(&cfg.data_dir)
            || p.starts_with(&cfg.templates_dir)
            || static_dirs.iter().any(|sd| p.starts_with(sd))
    })
}

fn snapshot_watched_files(config_path: &Path, cfg: &Config) -> HashMap<PathBuf, SystemTime> {
    let mut map = HashMap::new();

    if let Ok(meta) = fs::metadata(config_path)
        && let Ok(mtime) = meta.modified()
    {
        map.insert(config_path.to_path_buf(), mtime);
    }

    collect_dir_mtimes(&cfg.content_dir, &cfg.output_dir, true, &mut map);
    let pages_dir = cfg.resolved_pages_dir();
    if !pages_dir.starts_with(&cfg.content_dir) {
        collect_dir_mtimes(&pages_dir, &cfg.output_dir, true, &mut map);
    }
    collect_dir_mtimes(&cfg.data_dir, &cfg.output_dir, true, &mut map);
    collect_dir_mtimes(&cfg.templates_dir, &cfg.output_dir, true, &mut map);
    for static_dir in cfg.all_static_dirs() {
        collect_dir_mtimes(&static_dir, &cfg.output_dir, true, &mut map);
    }

    // In legacy in-place mode (output_dir overlaps project sources, e.g. "."),
    // also watch static files inside output_dir while skipping generated blog pages.
    if !is_safe_output_dir_to_clean(cfg) {
        collect_dir_mtimes(&cfg.output_dir, &cfg.output_dir, false, &mut map);
    }

    map
}

fn is_generated_blog_path(path: &Path, output_dir: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(output_dir) else {
        return false;
    };
    if rel == Path::new("blog.html") || rel == Path::new("pt-br/blog.html") {
        return true;
    }
    if rel.starts_with("blog") || rel.starts_with("pt-br/blog") {
        return true;
    }
    false
}

fn collect_dir_mtimes(
    dir: &Path,
    output_dir: &Path,
    is_source_dir: bool,
    map: &mut HashMap<PathBuf, SystemTime>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();

        // Ignore hidden directories/files (.git, .DS_Store, swap files) and Cargo target/
        if name_str.starts_with('.') || name_str == "target" || name_str.ends_with('~') {
            continue;
        }

        if !is_source_dir && is_generated_blog_path(&path, output_dir) {
            continue;
        }

        let Ok(meta) = entry.metadata() else {
            continue;
        };

        if meta.is_dir() {
            collect_dir_mtimes(&path, output_dir, is_source_dir, map);
        } else if meta.is_file()
            && let Ok(mtime) = meta.modified()
        {
            map.insert(path, mtime);
        }
    }
}
