use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SiteConfig {
    pub site_dir: PathBuf,
    pub title: String,
    pub author: String,
    pub tagline: String,
    pub cname: Option<String>,
    pub template: String,
    pub content_dir: PathBuf,
    pub templates_dir: PathBuf,
    pub out_dir: PathBuf,
    pub static_dirs: Vec<PathBuf>,
}

impl SiteConfig {
    pub fn default_for(site_dir: &Path) -> Self {
        Self {
            site_dir: site_dir.to_path_buf(),
            title: "My Site".to_string(),
            author: "Author".to_string(),
            tagline: String::new(),
            cname: None,
            template: "editorial".to_string(),
            content_dir: site_dir.join("content"),
            templates_dir: site_dir.join("templates"),
            out_dir: site_dir.join("dist"),
            static_dirs: vec![site_dir.join("fonts"), site_dir.join("images")],
        }
    }

    pub fn load(site_dir: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let mut cfg = Self::default_for(site_dir);
        let config_path = site_dir.join("site.toml");
        if !config_path.exists() {
            return Ok(cfg);
        }

        let raw = fs::read_to_string(&config_path)?;
        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, val)) = line.split_once('=') {
                let key = key.trim();
                let val = val.trim();
                match key {
                    "title" => cfg.title = unquote(val),
                    "author" => cfg.author = unquote(val),
                    "tagline" => cfg.tagline = unquote(val),
                    "cname" => {
                        let v = unquote(val);
                        cfg.cname = if v.is_empty() { None } else { Some(v) };
                    }
                    "template" => cfg.template = unquote(val),
                    "content_dir" => cfg.content_dir = resolve(site_dir, &unquote(val)),
                    "templates_dir" => cfg.templates_dir = resolve(site_dir, &unquote(val)),
                    "out_dir" => cfg.out_dir = resolve(site_dir, &unquote(val)),
                    "static_dirs" => {
                        cfg.static_dirs = parse_string_list(val)
                            .into_iter()
                            .map(|p| resolve(site_dir, &p))
                            .collect();
                    }
                    _ => {}
                }
            }
        }

        // Fall back to Nimbus's built-in templates/<template> if the site has no local templates_dir
        if !cfg.templates_dir.exists() {
            if let Some(builtin) = find_builtin_template(&cfg.template) {
                cfg.templates_dir = builtin;
            }
        }

        Ok(cfg)
    }

    pub fn config_path(&self) -> PathBuf {
        self.site_dir.join("site.toml")
    }
}

fn find_builtin_template(name: &str) -> Option<PathBuf> {
    // 1. Relative to Cargo manifest dir (dev) or executable dir
    let candidates = [
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("templates")
            .join(name),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("templates").join(name)))
            .unwrap_or_default(),
    ];
    candidates.into_iter().find(|p| p.exists())
}

fn resolve(base: &Path, rel: &str) -> PathBuf {
    let p = PathBuf::from(rel);
    if p.is_absolute() { p } else { base.join(p) }
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('"').trim_matches('\'').to_string()
}

fn parse_string_list(s: &str) -> Vec<String> {
    let inner = s.trim().trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(unquote)
        .filter(|v| !v.is_empty())
        .collect()
}
