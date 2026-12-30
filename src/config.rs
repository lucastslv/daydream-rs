use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VariantConfig {
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub canonical_base_url: Option<String>,
    #[serde(default)]
    pub templates_dir: Option<PathBuf>,
    #[serde(default)]
    pub output_dir: Option<PathBuf>,
    #[serde(default)]
    pub static_dirs: Vec<PathBuf>,
    #[serde(default)]
    pub blog_enabled: Option<bool>,
    #[serde(default)]
    pub default_og_image: Option<String>,
    #[serde(default)]
    pub footer_text: Option<String>,
    #[serde(default)]
    pub subtitle_en: Option<String>,
    #[serde(default)]
    pub subtitle_pt: Option<String>,
    #[serde(default)]
    pub extra: toml::Table,
}

#[derive(Debug, Clone, Serialize)]
pub struct VariantInfo {
    pub name: String,
    pub base_url: String,
    pub blog_enabled: bool,
    pub extra: toml::Table,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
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
    #[serde(default = "default_blog_enabled")]
    pub blog_enabled: bool,
    #[serde(default)]
    pub default_variant: Option<String>,
    #[serde(default)]
    pub shared_static_dirs: Vec<PathBuf>,
    #[serde(default)]
    pub static_dirs: Vec<PathBuf>,
    #[serde(default)]
    pub extra: toml::Table,
    #[serde(default)]
    pub variants: BTreeMap<String, VariantConfig>,
    #[serde(skip)]
    pub active_variant: Option<String>,
    #[serde(skip)]
    pub config_dir: PathBuf,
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

fn default_blog_enabled() -> bool {
    true
}

fn resolve_rel_path(base_dir: &Path, path: &mut PathBuf) {
    if path.is_relative() {
        *path = base_dir.join(&*path);
    }
}

impl Config {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let raw = fs::read_to_string(path)
            .with_context(|| format!("failed to read config file at '{}'", path.display()))?;
        let mut config: Self = toml::from_str(&raw)
            .with_context(|| format!("failed to parse TOML config at '{}'", path.display()))?;

        // Resolve relative directories against the directory containing daydream.toml
        let base_dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        config.config_dir = base_dir.clone();

        if let Some(base_dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            resolve_rel_path(base_dir, &mut config.content_dir);
            if let Some(ref mut pages_dir) = config.pages_dir {
                resolve_rel_path(base_dir, pages_dir);
            }
            resolve_rel_path(base_dir, &mut config.data_dir);
            resolve_rel_path(base_dir, &mut config.templates_dir);
            resolve_rel_path(base_dir, &mut config.output_dir);
            for dir in &mut config.shared_static_dirs {
                resolve_rel_path(base_dir, dir);
            }
            for dir in &mut config.static_dirs {
                resolve_rel_path(base_dir, dir);
            }
            for variant in config.variants.values_mut() {
                if let Some(ref mut templates_dir) = variant.templates_dir {
                    resolve_rel_path(base_dir, templates_dir);
                }
                if let Some(ref mut output_dir) = variant.output_dir {
                    resolve_rel_path(base_dir, output_dir);
                }
                for dir in &mut variant.static_dirs {
                    resolve_rel_path(base_dir, dir);
                }
            }
        }

        Ok(config)
    }

    pub fn resolve_variant(&self, name: &str) -> Result<Self> {
        let Some(variant) = self.variants.get(name) else {
            if self.variants.is_empty() {
                bail!(
                    "variant '{}' requested, but no [variants.<name>] sections are defined in config",
                    name
                );
            }
            let available: Vec<&str> = self.variants.keys().map(String::as_str).collect();
            bail!(
                "unknown variant '{}'; available variants: {}",
                name,
                available.join(", ")
            );
        };

        let mut resolved = self.clone();
        resolved.active_variant = Some(name.to_string());

        if let Some(ref base_url) = variant.base_url {
            resolved.base_url = base_url.clone();
        }
        if let Some(ref canonical_base_url) = variant.canonical_base_url {
            resolved.canonical_base_url = Some(canonical_base_url.clone());
        }
        if let Some(ref templates_dir) = variant.templates_dir {
            resolved.templates_dir = templates_dir.clone();
        }
        if let Some(ref output_dir) = variant.output_dir {
            resolved.output_dir = output_dir.clone();
        }
        if let Some(blog_enabled) = variant.blog_enabled {
            resolved.blog_enabled = blog_enabled;
        }
        if let Some(ref default_og_image) = variant.default_og_image {
            resolved.default_og_image = Some(default_og_image.clone());
        }
        if let Some(ref footer_text) = variant.footer_text {
            resolved.footer_text = footer_text.clone();
        }
        if let Some(ref subtitle_en) = variant.subtitle_en {
            resolved.subtitle_en = subtitle_en.clone();
        }
        if let Some(ref subtitle_pt) = variant.subtitle_pt {
            resolved.subtitle_pt = subtitle_pt.clone();
        }
        for (k, v) in &variant.extra {
            resolved.extra.insert(k.clone(), v.clone());
        }
        resolved
            .static_dirs
            .extend(variant.static_dirs.iter().cloned());

        Ok(resolved)
    }

    pub fn resolve_build_targets(
        &self,
        variant: Option<&str>,
        _build_all: bool,
    ) -> Result<Vec<Self>> {
        if let Some(name) = variant {
            return Ok(vec![self.resolve_variant(name)?]);
        }
        if self.variants.is_empty() {
            return Ok(vec![self.clone()]);
        }
        let mut targets = Vec::with_capacity(self.variants.len());
        for name in self.variants.keys() {
            targets.push(self.resolve_variant(name)?);
        }
        Ok(targets)
    }

    pub fn resolve_serve_target(&self, variant: Option<&str>) -> Result<Self> {
        if let Some(name) = variant {
            return self.resolve_variant(name);
        }
        if self.variants.is_empty() {
            return Ok(self.clone());
        }
        if let Some(ref default_name) = self.default_variant {
            return self.resolve_variant(default_name);
        }
        if self.variants.len() == 1 {
            let only = self.variants.keys().next().unwrap();
            return self.resolve_variant(only);
        }
        let available: Vec<&str> = self.variants.keys().map(String::as_str).collect();
        bail!(
            "multiple variants configured ({}); specify one with --variant <name> or set default_variant in config",
            available.join(", ")
        )
    }

    pub fn all_static_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = self.shared_static_dirs.clone();
        dirs.extend(self.static_dirs.iter().cloned());
        dirs
    }

    pub fn variant_infos(&self) -> BTreeMap<String, VariantInfo> {
        let mut map = BTreeMap::new();
        for (name, v) in &self.variants {
            let mut extra = self.extra.clone();
            for (k, val) in &v.extra {
                extra.insert(k.clone(), val.clone());
            }
            let base_url = v
                .base_url
                .as_deref()
                .unwrap_or(&self.base_url)
                .trim_end_matches('/')
                .to_string();
            let blog_enabled = v.blog_enabled.unwrap_or(self.blog_enabled);
            map.insert(
                name.clone(),
                VariantInfo {
                    name: name.clone(),
                    base_url,
                    blog_enabled,
                    extra,
                },
            );
        }
        map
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
        assert!(cfg.blog_enabled);
    }

    #[test]
    fn test_resolve_variants_and_infos() {
        let raw = r#"
            site_title = "Example Site"
            author = "Jane Doe"
            base_url = "https://example.com"
            canonical_base_url = "https://example.com"
            default_variant = "classic"
            shared_static_dirs = ["shared"]

            [extra]
            theme_color = "teal"

            [variants.classic]
            base_url = "https://example.com"
            templates_dir = "variants/classic/templates"
            static_dirs = ["variants/classic/static"]
            output_dir = "dist/classic"
            blog_enabled = true

            [variants.workbench]
            base_url = "https://workbench.example.com"
            templates_dir = "variants/workbench/templates"
            static_dirs = ["variants/workbench/static"]
            output_dir = "dist/workbench"
            blog_enabled = false

            [variants.workbench.extra]
            theme_color = "green"
            badge = "cool"
        "#;
        let cfg: Config = toml::from_str(raw).unwrap();

        let all_targets = cfg.resolve_build_targets(None, false).unwrap();
        assert_eq!(all_targets.len(), 2);

        let wb = cfg.resolve_variant("workbench").unwrap();
        assert_eq!(wb.active_variant.as_deref(), Some("workbench"));
        assert_eq!(wb.base_url, "https://workbench.example.com");
        assert_eq!(wb.canonical_url("index.html"), "https://example.com/");
        assert!(!wb.blog_enabled);
        assert_eq!(
            wb.extra.get("theme_color").and_then(|v| v.as_str()),
            Some("green")
        );
        assert_eq!(wb.extra.get("badge").and_then(|v| v.as_str()), Some("cool"));
        assert_eq!(
            wb.all_static_dirs(),
            vec![
                PathBuf::from("shared"),
                PathBuf::from("variants/workbench/static")
            ]
        );

        let serve_default = cfg.resolve_serve_target(None).unwrap();
        assert_eq!(serve_default.active_variant.as_deref(), Some("classic"));

        let infos = wb.variant_infos();
        assert_eq!(infos["classic"].base_url, "https://example.com");
        assert_eq!(infos["workbench"].base_url, "https://workbench.example.com");
        assert!(!infos["workbench"].blog_enabled);

        assert!(cfg.resolve_variant("unknown").is_err());
    }

    #[test]
    fn test_reject_unknown_config_and_variant_fields() {
        let bad_top_level = r#"
            site_title = "Example Site"
            author = "Jane Doe"
            base_url = "https://example.com"
            template_dir = "templates"
        "#;
        assert!(toml::from_str::<Config>(bad_top_level).is_err());

        let bad_variant = r#"
            site_title = "Example Site"
            author = "Jane Doe"
            base_url = "https://example.com"

            [variants.classic]
            template_dir = "variants/classic/templates"
        "#;
        assert!(toml::from_str::<Config>(bad_variant).is_err());
    }
}
