use std::fs;
use std::path::{Path, PathBuf};

pub const NIMBUS_DIR: &str = ".nimbus";

/// The site the top-level settings describe; `publish: true` sends a note there.
pub const DEFAULT_SITE: &str = "default";

/// One place notes publish to: the default site (top-level settings) or a `[sites.NAME]`
/// section of `site.toml`. A named site inherits the top-level title, author, tagline and
/// template unless it sets its own; its CNAME, repo and output folder are its own.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteTarget {
    pub name: String,
    pub title: String,
    pub author: String,
    pub tagline: String,
    pub cname: Option<String>,
    pub template: String,
    pub templates_dir: PathBuf,
    /// Git remote the compiled site is pushed to; `None` builds only.
    pub repo: Option<String>,
    pub branch: String,
    pub out_dir: PathBuf,
}

impl SiteTarget {
    pub fn is_default(&self) -> bool {
        self.name == DEFAULT_SITE
    }
}

#[derive(Debug, Clone)]
pub struct SiteConfig {
    pub site_dir: PathBuf,
    pub title: String,
    pub author: String,
    pub tagline: String,
    pub cname: Option<String>,
    pub template: String,
    pub publish_repo: Option<String>,
    pub publish_branch: String,
    pub content_dir: PathBuf,
    pub templates_dir: PathBuf,
    pub out_dir: PathBuf,
    pub static_dirs: Vec<PathBuf>,
    /// The `[sites.NAME]` sections, in file order.
    pub sites: Vec<SiteTarget>,
}

impl SiteConfig {
    pub fn default_for(site_dir: &Path) -> Self {
        let nimbus_dir = site_dir.join(NIMBUS_DIR);
        Self {
            site_dir: site_dir.to_path_buf(),
            title: site_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("My Site")
                .to_string(),
            author: String::new(),
            tagline: String::new(),
            cname: None,
            template: "editorial".to_string(),
            publish_repo: None,
            publish_branch: "main".to_string(),
            content_dir: site_dir.to_path_buf(),
            templates_dir: nimbus_dir.join("templates"),
            out_dir: nimbus_dir.join("dist"),
            static_dirs: vec![nimbus_dir.join("fonts"), nimbus_dir.join("images")],
            sites: Vec::new(),
        }
    }

    pub fn load(site_dir: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let nimbus_dir = site_dir.join(NIMBUS_DIR);
        if !nimbus_dir.is_dir() {
            return Err(format!(
                "`{}` is not a Nimbus workspace (missing `.nimbus/`). Run `nimbus init` first.",
                site_dir.display()
            )
            .into());
        }

        let mut cfg = Self::default_for(site_dir);
        let config_path = cfg.config_path();

        // Keys of each `[sites.NAME]` section, applied once the top level is known.
        let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();

        if config_path.exists() {
            let raw = fs::read_to_string(&config_path)?;
            for line in raw.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if line.starts_with('[') && line.ends_with(']') {
                    let header = line[1..line.len() - 1].trim();
                    let Some(name) = header.strip_prefix("sites.") else {
                        return Err(format!("site.toml: unknown section `[{header}]`").into());
                    };
                    let name = unquote(name);
                    validate_site_name(&name)?;
                    if sections.iter().any(|(n, _)| *n == name) {
                        return Err(format!("site.toml: `[sites.{name}]` appears twice").into());
                    }
                    sections.push((name, Vec::new()));
                    continue;
                }
                if let Some((name, keys)) = sections.last_mut() {
                    let Some((key, val)) = line.split_once('=') else {
                        continue;
                    };
                    let key = key.trim().to_string();
                    if !SITE_KEYS.contains(&key.as_str()) {
                        return Err(format!("site.toml: unknown key `{key}` in `[sites.{name}]`").into());
                    }
                    keys.push((key, unquote(val)));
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
                        "publish_repo" => {
                            let v = unquote(val);
                            cfg.publish_repo = if v.is_empty() { None } else { Some(v) };
                        }
                        "publish_branch" => {
                            let v = unquote(val);
                            if !v.is_empty() {
                                cfg.publish_branch = v;
                            }
                        }
                        "content_dir" => cfg.content_dir = resolve(site_dir, &unquote(val)),
                        "templates_dir" => {
                            cfg.templates_dir = resolve(&nimbus_dir, &unquote(val))
                        }
                        "out_dir" => cfg.out_dir = resolve(&nimbus_dir, &unquote(val)),
                        "static_dirs" => {
                            cfg.static_dirs = parse_string_list(val)
                                .into_iter()
                                .map(|p| resolve(&nimbus_dir, &p))
                                .collect();
                        }
                        _ => {}
                    }
                }
            }
        }

        if !cfg.templates_dir.exists() {
            if let Some(builtin) = find_builtin_template(&cfg.template) {
                cfg.templates_dir = builtin;
            }
        }

        for (name, keys) in sections {
            let site = cfg.named_site(&nimbus_dir, name, &keys);
            cfg.sites.push(site);
        }

        Ok(cfg)
    }

    fn named_site(&self, nimbus_dir: &Path, name: String, keys: &[(String, String)]) -> SiteTarget {
        let get = |k: &str| keys.iter().rev().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        let template = get("template").unwrap_or_else(|| self.template.clone());
        let templates_dir = match get("templates_dir") {
            Some(dir) => resolve(nimbus_dir, &dir),
            None if template == self.template => self.templates_dir.clone(),
            None => {
                let local = nimbus_dir.join("templates").join(&template);
                if local.exists() {
                    local
                } else {
                    find_builtin_template(&template).unwrap_or(local)
                }
            }
        };
        let non_empty = |v: Option<String>| v.filter(|v| !v.is_empty());
        SiteTarget {
            title: get("title").unwrap_or_else(|| self.title.clone()),
            author: get("author").unwrap_or_else(|| self.author.clone()),
            tagline: get("tagline").unwrap_or_else(|| self.tagline.clone()),
            cname: non_empty(get("cname")),
            template,
            templates_dir,
            repo: non_empty(get("repo").or_else(|| get("publish_repo"))),
            branch: non_empty(get("branch").or_else(|| get("publish_branch")))
                .unwrap_or_else(|| "main".to_string()),
            out_dir: match get("out_dir") {
                Some(dir) => resolve(nimbus_dir, &dir),
                None => nimbus_dir.join("sites").join(&name),
            },
            name,
        }
    }

    /// The site the top-level settings describe.
    pub fn default_site(&self) -> SiteTarget {
        SiteTarget {
            name: DEFAULT_SITE.to_string(),
            title: self.title.clone(),
            author: self.author.clone(),
            tagline: self.tagline.clone(),
            cname: self.cname.clone(),
            template: self.template.clone(),
            templates_dir: self.templates_dir.clone(),
            repo: self.publish_repo.clone(),
            branch: self.publish_branch.clone(),
            out_dir: self.out_dir.clone(),
        }
    }

    /// Every site: the default first, then the named ones.
    pub fn targets(&self) -> Vec<SiteTarget> {
        let mut all = vec![self.default_site()];
        all.extend(self.sites.iter().cloned());
        all
    }

    pub fn target(&self, name: &str) -> Option<SiteTarget> {
        self.targets().into_iter().find(|t| t.name == name)
    }

    pub fn config_path(&self) -> PathBuf {
        self.site_dir.join(NIMBUS_DIR).join("site.toml")
    }
}

/// Keys a `[sites.NAME]` section may set.
const SITE_KEYS: &[&str] = &[
    "title",
    "author",
    "tagline",
    "cname",
    "template",
    "templates_dir",
    "repo",
    "publish_repo",
    "branch",
    "publish_branch",
    "out_dir",
];

fn validate_site_name(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    if name == DEFAULT_SITE || name == "true" || name == "false" {
        return Err(format!(
            "site.toml: `{name}` can't name a site (the top-level settings are the default site)"
        )
        .into());
    }
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !ok {
        return Err(format!(
            "site.toml: site name `{name}` may only use letters, digits, `-` and `_`"
        )
        .into());
    }
    Ok(())
}

pub fn toml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

pub fn is_ignored_dir(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "dist" | "target" | "node_modules")
}

pub fn init_workspace(site_dir: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let nimbus_dir = site_dir.join(NIMBUS_DIR);
    fs::create_dir_all(nimbus_dir.join("images"))?;
    let config_path = nimbus_dir.join("site.toml");
    if !config_path.exists() {
        let title = toml_escape(
            site_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("My Nimbus Site"),
        );
        let default_config = format!(
            "title = \"{title}\"\nauthor = \"\"\ntagline = \"\"\ntemplate = \"editorial\"\n"
        );
        fs::write(&config_path, default_config)?;
    }
    ensure_pages_workflow(site_dir, "main", ".nimbus/dist")?;
    Ok(nimbus_dir)
}

pub fn pages_workflow_yaml(branch: &str, deploy_path: &str) -> String {
    format!(
        r#"name: Deploy Nimbus site to GitHub Pages

on:
  push:
    branches: ["{branch}"]
  workflow_dispatch:

permissions:
  contents: read
  pages: write
  id-token: write

concurrency:
  group: "pages"
  cancel-in-progress: false

jobs:
  deploy:
    environment:
      name: github-pages
      url: ${{{{ steps.deployment.outputs.page_url }}}}
    runs-on: ubuntu-latest
    steps:
      - name: Checkout
        uses: actions/checkout@v4
      - name: Setup Pages
        uses: actions/configure-pages@v5
      - name: Upload artifact
        uses: actions/upload-pages-artifact@v3
        with:
          path: "{deploy_path}"
      - name: Deploy to GitHub Pages
        id: deployment
        uses: actions/deploy-pages@v4
"#
    )
}

pub fn ensure_pages_workflow(
    repo_root: &Path,
    branch: &str,
    deploy_path: &str,
) -> std::io::Result<PathBuf> {
    let workflows_dir = repo_root.join(".github").join("workflows");
    let workflow_path = workflows_dir.join("pages.yml");
    if !workflow_path.exists() {
        fs::create_dir_all(&workflows_dir)?;
        fs::write(&workflow_path, pages_workflow_yaml(branch, deploy_path))?;
    }
    Ok(workflow_path)
}

fn find_builtin_template(name: &str) -> Option<PathBuf> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(toml: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nimbus-cfg-{}-{}",
            std::process::id(),
            toml.len()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(NIMBUS_DIR)).unwrap();
        fs::write(dir.join(NIMBUS_DIR).join("site.toml"), toml).unwrap();
        dir
    }

    #[test]
    fn parses_named_sites_with_inheritance() {
        let dir = workspace(
            "title = \"Main\"\nauthor = \"Ana\"\npublish_repo = \"git@x:me/me.github.io.git\"\ncname = \"me.dev\"\n\n[sites.work]\nrepo = \"git@x:me/work.git\"\ntitle = \"Work notes\"\n\n[sites.lab]\nbranch = \"gh-pages\"\n",
        );
        let cfg = SiteConfig::load(&dir).unwrap();
        let t = cfg.targets();
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].name, DEFAULT_SITE);
        assert_eq!(t[0].cname.as_deref(), Some("me.dev"));
        assert_eq!(t[1].name, "work");
        assert_eq!(t[1].title, "Work notes");
        assert_eq!(t[1].author, "Ana");
        assert_eq!(t[1].cname, None);
        assert_eq!(t[1].repo.as_deref(), Some("git@x:me/work.git"));
        assert_eq!(t[1].out_dir, dir.join(".nimbus/sites/work"));
        assert_eq!(t[2].title, "Main");
        assert_eq!(t[2].repo, None);
        assert_eq!(t[2].branch, "gh-pages");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_site_sections() {
        for bad in ["[sites.default]\n", "[sites.a b]\n", "[other]\n", "[sites.w]\nrepoo = \"x\"\n"] {
            let dir = workspace(bad);
            assert!(SiteConfig::load(&dir).is_err(), "{bad}");
            let _ = fs::remove_dir_all(&dir);
        }
    }
}
