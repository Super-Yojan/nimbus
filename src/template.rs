use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct TemplateEngine {
    root: PathBuf,
    builtin: Option<String>,
    cache: HashMap<String, String>,
}

impl TemplateEngine {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            builtin: None,
            cache: HashMap::new(),
        }
    }

    pub fn with_builtin(root: &Path, builtin: impl Into<String>) -> Self {
        Self {
            root: root.to_path_buf(),
            builtin: Some(builtin.into()),
            cache: HashMap::new(),
        }
    }

    pub fn load(&mut self, name: &str) -> Result<String, Box<dyn std::error::Error>> {
        if let Some(tpl) = self.cache.get(name) {
            return Ok(tpl.clone());
        }
        let path = self.root.join(name);
        let content = match fs::read_to_string(&path) {
            Ok(c) => c,
            Err(err) => {
                if err.kind() == std::io::ErrorKind::NotFound {
                    if let Some(embedded) = self
                        .builtin
                        .as_deref()
                        .and_then(|t| builtin_template(t, name))
                    {
                        let s = embedded.to_string();
                        self.cache.insert(name.to_string(), s.clone());
                        return Ok(s);
                    }
                }
                return Err(format!("Failed to read template {}: {}", path.display(), err).into());
            }
        };
        self.cache.insert(name.to_string(), content.clone());
        Ok(content)
    }

    pub fn render(
        &mut self,
        name: &str,
        vars: &[(&str, &str)],
    ) -> Result<String, Box<dyn std::error::Error>> {
        let mut out = self.load(name)?;
        for (key, val) in vars {
            let token = format!("{{{{ {} }}}}", key);
            out = out.replace(&token, val);
        }
        Ok(out)
    }

    pub fn render_with_base(
        &mut self,
        template: &str,
        page_title: &str,
        root_prefix: &str,
        vars: &[(&str, &str)],
    ) -> Result<String, Box<dyn std::error::Error>> {
        let content = self.render(template, vars)?;
        self.render(
            "base.html",
            &[
                ("page_title", page_title),
                ("root_prefix", root_prefix),
                ("content", &content),
            ],
        )
    }
}

fn builtin_template(template_name: &str, file_name: &str) -> Option<&'static str> {
    match (template_name, file_name) {
        ("editorial", "base.html") => Some(include_str!("../templates/editorial/base.html")),
        ("editorial", "index.html") => Some(include_str!("../templates/editorial/index.html")),
        ("editorial", "post.html") => Some(include_str!("../templates/editorial/post.html")),
        ("editorial", "partials/post_item.html") => {
            Some(include_str!("../templates/editorial/partials/post_item.html"))
        }
        ("developer", "base.html") => Some(include_str!("../templates/developer/base.html")),
        ("developer", "index.html") => Some(include_str!("../templates/developer/index.html")),
        ("developer", "post.html") => Some(include_str!("../templates/developer/post.html")),
        ("developer", "partials/post_item.html") => {
            Some(include_str!("../templates/developer/partials/post_item.html"))
        }
        ("business", "base.html") => Some(include_str!("../templates/business/base.html")),
        ("business", "index.html") => Some(include_str!("../templates/business/index.html")),
        ("business", "post.html") => Some(include_str!("../templates/business/post.html")),
        ("business", "partials/post_item.html") => {
            Some(include_str!("../templates/business/partials/post_item.html"))
        }
        ("hobby", "base.html") => Some(include_str!("../templates/hobby/base.html")),
        ("hobby", "index.html") => Some(include_str!("../templates/hobby/index.html")),
        ("hobby", "post.html") => Some(include_str!("../templates/hobby/post.html")),
        ("hobby", "partials/post_item.html") => {
            Some(include_str!("../templates/hobby/partials/post_item.html"))
        }
        ("notes", "base.html") => Some(include_str!("../templates/notes/base.html")),
        ("notes", "index.html") => Some(include_str!("../templates/notes/index.html")),
        ("notes", "post.html") => Some(include_str!("../templates/notes/post.html")),
        ("notes", "partials/post_item.html") => {
            Some(include_str!("../templates/notes/partials/post_item.html"))
        }
        _ => None,
    }
}
