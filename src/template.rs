use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct TemplateEngine {
    root: PathBuf,
    cache: HashMap<String, String>,
}

impl TemplateEngine {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            cache: HashMap::new(),
        }
    }

    pub fn load(&mut self, name: &str) -> Result<String, Box<dyn std::error::Error>> {
        if let Some(tpl) = self.cache.get(name) {
            return Ok(tpl.clone());
        }
        let path = self.root.join(name);
        let content = fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read template {}: {}", path.display(), e))?;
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
