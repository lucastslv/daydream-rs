use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    pub site_title: String,
    pub author: String,
    pub base_url: String,
    #[serde(default)]
    pub canonical_base_url: Option<String>,
    #[serde(default = "default_subtitle_en")]
    pub subtitle_en: String,
    #[serde(default = "default_subtitle_pt")]
    pub subtitle_pt: String,
    #[serde(default = "default_footer_text")]
    pub footer_text: String,
    #[serde(default)]
    pub default_og_image: Option<String>,
    #[serde(default = "default_content_dir")]
    pub content_dir: PathBuf,
    #[serde(default)]
    pub pages_dir: Option<PathBuf>,
    #[serde(default = "default_data_dir")]
    pub data_dir: PathBuf,
    #[serde(default = "default_templates_dir")]
    pub templates_dir: PathBuf,
    #[serde(default = "default_output_dir")]
    pub output_dir: PathBuf,
}

fn default_subtitle_en() -> String {
    "Personal Website & Blog".to_string()
}

fn default_subtitle_pt() -> String {
    "Site Pessoal & Blog".to_string()
}

fn default_footer_text() -> String {
    "Generated with daydream-rs.".to_string()
}

fn default_content_dir() -> PathBuf {
    PathBuf::from("content")
}

fn default_data_dir() -> PathBuf {
    PathBuf::from("data")
}

fn default_templates_dir() -> PathBuf {
    PathBuf::from("templates")
}

fn default_output_dir() -> PathBuf {
    PathBuf::from(".")
}

impl Config {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let raw = fs::read_to_string(path)
            .with_context(|| format!("failed to read config file at '{}'", path.display()))?;
        let mut config: Self = toml::from_str(&raw)
            .with_context(|| format!("failed to parse TOML config at '{}'", path.display()))?;

        // Resolve relative directories against the directory containing daydream.toml
        if let Some(base_dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            if config.content_dir.is_relative() {
                config.content_dir = base_dir.join(&config.content_dir);
            }
            if let Some(ref mut pages_dir) = config.pages_dir
                && pages_dir.is_relative()
            {
                *pages_dir = base_dir.join(&*pages_dir);
            }
            if config.data_dir.is_relative() {
                config.data_dir = base_dir.join(&config.data_dir);
            }
            if config.templates_dir.is_relative() {
                config.templates_dir = base_dir.join(&config.templates_dir);
            }
            if config.output_dir.is_relative() {
                config.output_dir = base_dir.join(&config.output_dir);
            }
        }

        Ok(config)
    }

    pub fn resolved_pages_dir(&self) -> PathBuf {
        self.pages_dir
            .clone()
            .unwrap_or_else(|| self.content_dir.join("pages"))
    }

    pub fn clean_url_path(rel_path: &str) -> String {
        let mut clean = rel_path;
        while let Some(rest) = clean
            .strip_prefix("../")
            .or_else(|| clean.strip_prefix("./"))
            .or_else(|| clean.strip_prefix('/'))
        {
            clean = rest;
        }
        if clean == "index.html" {
            String::new()
        } else if let Some(prefix) = clean.strip_suffix("/index.html") {
            format!("{}/", prefix)
        } else {
            clean.to_string()
        }
    }

    pub fn join_base_url(base_url: &str, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            return path.to_string();
        }
        let base = base_url.trim_end_matches('/');
        let mut clean_path = path;
        while let Some(rest) = clean_path
            .strip_prefix("../")
            .or_else(|| clean_path.strip_prefix("./"))
            .or_else(|| clean_path.strip_prefix('/'))
        {
            clean_path = rest;
        }
        if clean_path.is_empty() {
            base.to_string()
        } else {
            format!("{}/{}", base, clean_path)
        }
    }

    pub fn absolute_url(&self, path: &str) -> String {
        Self::join_base_url(&self.base_url, path)
    }

    pub fn page_url_with_base(base_url: &str, rel_path: &str) -> String {
        let base = base_url.trim_end_matches('/');
        let clean = Self::clean_url_path(rel_path);
        if clean.is_empty() {
            format!("{}/", base)
        } else {
            format!("{}/{}", base, clean)
        }
    }

    pub fn absolute_page_url(&self, rel_path: &str) -> String {
        Self::page_url_with_base(&self.base_url, rel_path)
    }

    pub fn canonical_url(&self, rel_path: &str) -> String {
        let base = self.canonical_base_url.as_deref().unwrap_or(&self.base_url);
        Self::page_url_with_base(base, rel_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_config() {
        let raw = r#"
            site_title = "Example Site"
            author = "Jane Doe"
            base_url = "https://example.com"
        "#;
        let cfg: Config = toml::from_str(raw).unwrap();
        assert_eq!(cfg.site_title, "Example Site");
        assert_eq!(cfg.content_dir, PathBuf::from("content"));
        assert_eq!(cfg.output_dir, PathBuf::from("."));
    }
}
