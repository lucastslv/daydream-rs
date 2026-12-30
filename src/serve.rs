use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use chrono::Local;

use crate::config::Config;
use crate::{content, render, site};

const LIVE_RELOAD_ENDPOINT: &str = "/__daydream_version";

const LIVE_RELOAD_SNIPPET: &str = r#"<script>
(() => {
  let currentVersion = null;
  setInterval(async () => {
    try {
      const res = await fetch('/__daydream_version', { cache: 'no-store' });
      if (!res.ok) return;
      const v = (await res.text()).trim();
      if (currentVersion !== null && v !== currentVersion) {
        location.reload();
      }
      currentVersion = v;
    } catch (_) {}
  }, 500);
})();
</script>"#;

pub fn build_target(cfg: &Config, drafts: bool) -> Result<site::SiteIndex> {
    let raw_posts = if cfg.blog_enabled {
        content::load_all_posts(&cfg.content_dir)?
    } else {
        Vec::new()
    };
    let raw_pages = content::load_all_pages(cfg.resolved_pages_dir())?;
    let data = content::load_data_dir(&cfg.data_dir)?;
    let index = site::build_site_index_with_pages(raw_posts, raw_pages, drafts);
    let renderer = render::Renderer::new(&cfg.templates_dir)?;
    renderer.write_site(cfg, &index, &data)?;
    Ok(index)
}

pub fn build_site_targets(
    config_path: &Path,
    variant: Option<&str>,
    build_all: bool,
    drafts: bool,
) -> Result<Vec<(Config, site::SiteIndex)>> {
    let base_cfg = Config::load(config_path)?;
    let targets = base_cfg.resolve_build_targets(variant, build_all)?;
    let mut built = Vec::with_capacity(targets.len());
    for cfg in targets {
        let index = build_target(&cfg, drafts)?;
        built.push((cfg, index));
    }
    Ok(built)
}

pub fn build_site_for_serve(
    config_path: &Path,
    variant: Option<&str>,
    drafts: bool,
) -> Result<(Config, site::SiteIndex)> {
    let base_cfg = Config::load(config_path)?;
    let cfg = base_cfg.resolve_serve_target(variant)?;
    let index = build_target(&cfg, drafts)?;
    Ok((cfg, index))
}

pub fn run_serve(
    config_path: &Path,
    variant: Option<&str>,
    drafts: bool,
    bind: &str,
    port: u16,
) -> Result<()> {
    let (initial_cfg, initial_index) = build_site_for_serve(config_path, variant, drafts)?;
    let variant_label = initial_cfg
        .active_variant
        .as_deref()
        .map(|v| format!(" [{}]", v))
        .unwrap_or_default();
    println!(
        "[{}]{} Built {} page(s), {} EN post(s), and {} PT-BR post(s) into '{}'",
        Local::now().format("%H:%M:%S"),
        variant_label,
        initial_index.en_pages.len() + initial_index.pt_pages.len(),
        initial_index.en_posts.len(),
        initial_index.pt_posts.len(),
        initial_cfg.output_dir.display()
    );

    let addr = format!("{}:{}", bind, port);
    let listener = TcpListener::bind(&addr)
        .with_context(|| format!("failed to bind HTTP server to '{}'", addr))?;

    println!(
        "[{}] Serving '{}' at http://{}/ (LiveReload enabled, Ctrl+C to stop)",
        Local::now().format("%H:%M:%S"),
        initial_cfg.output_dir.display(),
        addr
    );

    let version = Arc::new(AtomicU64::new(1));
    let output_dir = Arc::new(std::sync::RwLock::new(initial_cfg.output_dir.clone()));

    // Spawn file watcher thread
    {
        let config_path = config_path.to_path_buf();
        let variant_owned = variant.map(str::to_string);
        let version = Arc::clone(&version);
        let output_dir_lock = Arc::clone(&output_dir);
        let initial_cfg_clone = initial_cfg.clone();

        thread::spawn(move || {
            watch_loop(
                config_path,
                variant_owned,
                drafts,
                initial_cfg_clone,
                version,
                output_dir_lock,
            );
        });
    }

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let version = Arc::clone(&version);
                let out_dir = output_dir
                    .read()
                    .map(|d| d.clone())
                    .unwrap_or_else(|_| initial_cfg.output_dir.clone());
                thread::spawn(move || {
                    let _ = handle_client(stream, &out_dir, &version);
                });
            }
            Err(e) => {
                eprintln!("Connection error: {}", e);
            }
        }
    }

    Ok(())
}

fn watch_loop(
    config_path: PathBuf,
    variant: Option<String>,
    drafts: bool,
    mut current_cfg: Config,
    version: Arc<AtomicU64>,
    output_dir_lock: Arc<std::sync::RwLock<PathBuf>>,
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
    if !render::is_safe_output_dir_to_clean(cfg) {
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

fn handle_client(mut stream: TcpStream, output_dir: &Path, version: &AtomicU64) -> Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut reader = BufReader::new(&stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }

    // Drain remaining request headers
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
    }

    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return send_response(&mut stream, "400 Bad Request", "text/plain", b"Bad Request");
    }

    let method = parts[0];
    let raw_target = parts[1];

    if method != "GET" && method != "HEAD" {
        return send_response(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            b"Method Not Allowed",
        );
    }

    let path_part = raw_target.split('?').next().unwrap_or("/");

    if path_part == LIVE_RELOAD_ENDPOINT {
        let ver_str = version.load(Ordering::SeqCst).to_string();
        return send_response(
            &mut stream,
            "200 OK",
            "text/plain; charset=utf-8",
            ver_str.as_bytes(),
        );
    }

    let Some(fs_path) = resolve_request_path(output_dir, path_part) else {
        return send_response(&mut stream, "404 Not Found", "text/plain", b"404 Not Found");
    };

    let content_type = content_type_for(&fs_path);
    let mut body = match fs::read(&fs_path) {
        Ok(bytes) => bytes,
        Err(_) => {
            return send_response(&mut stream, "404 Not Found", "text/plain", b"404 Not Found");
        }
    };

    if content_type.starts_with("text/html")
        && let Ok(html) = String::from_utf8(body.clone())
    {
        body = inject_live_reload(&html).into_bytes();
    }

    if method == "HEAD" {
        send_headers(&mut stream, "200 OK", content_type, body.len())
    } else {
        send_response(&mut stream, "200 OK", content_type, &body)
    }
}

pub fn inject_live_reload(html: &str) -> String {
    if let Some(idx) = html.rfind("</body>") {
        let mut out = String::with_capacity(html.len() + LIVE_RELOAD_SNIPPET.len() + 1);
        out.push_str(&html[..idx]);
        out.push_str(LIVE_RELOAD_SNIPPET);
        out.push_str(&html[idx..]);
        out
    } else {
        format!("{}\n{}", html, LIVE_RELOAD_SNIPPET)
    }
}

pub fn resolve_request_path(output_dir: &Path, url_path: &str) -> Option<PathBuf> {
    let trimmed = url_path.trim_start_matches('/');
    let rel_clean = sanitize_relative_path(trimmed)?;
    let candidate = output_dir.join(&rel_clean);

    if candidate.is_dir() {
        let index_html = candidate.join("index.html");
        if index_html.is_file() {
            return Some(index_html);
        }
        // Fallback to blog.html if serving root or /pt-br/ and index.html does not exist
        let blog_html = candidate.join("blog.html");
        if blog_html.is_file() {
            return Some(blog_html);
        }
        return None;
    }

    if candidate.is_file() {
        return Some(candidate);
    }

    // Support clean URLs (e.g. /blog/my-post -> /blog/my-post.html)
    if candidate.extension().is_none() {
        let with_html = candidate.with_extension("html");
        if with_html.is_file() {
            return Some(with_html);
        }
    }

    None
}

fn sanitize_relative_path(input: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for comp in Path::new(input).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "pdf" => "application/pdf",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn send_headers(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    content_length: usize,
) -> Result<()> {
    write!(
        stream,
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status, content_type, content_length
    )?;
    stream.flush()?;
    Ok(())
}

fn send_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> Result<()> {
    send_headers(stream, status, content_type, body.len())?;
    stream.write_all(body)?;
    stream.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inject_live_reload_before_body_close() {
        let html = "<html><body><h1>Hello</h1></body></html>";
        let injected = inject_live_reload(html);
        assert!(injected.contains("/__daydream_version"));
        assert!(injected.ends_with("</body></html>"));
    }

    #[test]
    fn test_sanitize_relative_path_blocks_traversal() {
        assert!(sanitize_relative_path("../secret").is_none());
        assert!(sanitize_relative_path("blog/../../secret").is_none());
        assert_eq!(
            sanitize_relative_path("blog/post.html"),
            Some(PathBuf::from("blog/post.html"))
        );
    }
}
