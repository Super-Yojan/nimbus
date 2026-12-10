use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{SiteConfig, SiteTarget, is_ignored_dir};
use crate::markdown::{
    LinkTargets, Post, escape_html, format_date, parse_post, render_blocks_with_links,
};
use crate::wikilinks::{LinkResolver, NoteKey};
use crate::template::TemplateEngine;

/// What a build wrote for one site.
#[derive(Debug, Clone)]
pub struct BuiltSite {
    pub target: SiteTarget,
    /// Notes published to it.
    pub posts: usize,
}

pub fn clean(cfg: &SiteConfig) -> Result<(), Box<dyn std::error::Error>> {
    for target in cfg.targets() {
        if target.out_dir.exists() {
            fs::remove_dir_all(&target.out_dir)?;
        }
    }
    Ok(())
}

/// Builds every site. The default site is skipped when named sites exist and no note
/// publishes to it; a named site is always built, even empty.
pub fn build(cfg: &SiteConfig) -> Result<Vec<BuiltSite>, Box<dyn std::error::Error>> {
    clean(cfg)?;
    let targets = cfg.targets();
    let out_dirs: Vec<PathBuf> = targets.iter().map(|t| t.out_dir.clone()).collect();

    let mut md_files = Vec::new();
    if cfg.content_dir.exists() {
        collect_markdown_files(&cfg.content_dir, &out_dirs, &mut md_files)?;
    }

    // Every note answers wiki links, published or not, so a link to a private note or to a
    // note on another site can be recognised and rendered as plain text.
    let mut notes: Vec<Post> = Vec::new();
    let mut keys: Vec<NoteKey> = Vec::new();
    for path in &md_files {
        let post = parse_post(path)?;
        keys.push(note_key(&cfg.content_dir, path, &post.title));
        for site in &post.sites {
            if !targets.iter().any(|t| &t.name == site) {
                eprintln!(
                    "  warning: `{}` publishes to `{site}`, which site.toml doesn't define; skipped there",
                    path.display()
                );
            }
        }
        notes.push(post);
    }

    let mut built = Vec::new();
    for target in targets {
        let on_site: Vec<usize> = (0..notes.len())
            .filter(|&i| notes[i].sites.contains(&target.name))
            .collect();
        if target.is_default() && !cfg.sites.is_empty() && on_site.is_empty() {
            continue;
        }
        build_site(cfg, &target, &notes, &keys, &on_site)?;
        built.push(BuiltSite {
            posts: on_site.len(),
            target,
        });
    }
    Ok(built)
}

fn build_site(
    cfg: &SiteConfig,
    target: &SiteTarget,
    notes: &[Post],
    keys: &[NoteKey],
    on_site: &[usize],
) -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = &target.out_dir;
    let posts_out = out_dir.join("posts");
    fs::create_dir_all(&posts_out)?;

    // Copy static asset directories (fonts/, images/, etc.) into the site
    for dir in &cfg.static_dirs {
        if dir.exists() {
            if let Some(name) = dir.file_name() {
                copy_dir_all(dir, &out_dir.join(name))?;
            }
        }
    }

    // Always ship the bundled OpenMono web fonts (unless the workspace provides its own)
    write_bundled_fonts(&out_dir.join("fonts"))?;

    // Add .nojekyll and optional CNAME for GitHub Pages
    fs::write(out_dir.join(".nojekyll"), "")?;
    if let Some(cname) = &target.cname {
        fs::write(out_dir.join("CNAME"), format!("{}\n", cname))?;
    }

    // Page slugs for this site's notes; a link to any other note renders as plain text.
    let mut slugs: Vec<Option<String>> = vec![None; notes.len()];
    let mut used_slugs = HashSet::new();
    for &i in on_site {
        let base = notes[i].slug.clone();
        let mut slug = base.clone();
        let mut n = 2usize;
        while !used_slugs.insert(slug.clone()) {
            slug = format!("{base}-{n}");
            n += 1;
        }
        slugs[i] = Some(slug);
    }

    // Newest first by ISO date, then by title
    let mut order: Vec<usize> = on_site.to_vec();
    order.sort_by(|&a, &b| {
        notes[b]
            .date
            .cmp(&notes[a].date)
            .then_with(|| notes[a].title.cmp(&notes[b].title))
    });

    let link_targets = LinkTargets {
        resolver: LinkResolver::new(keys),
        slugs: slugs.clone(),
    };
    let bodies: Vec<String> = order
        .iter()
        .map(|&i| render_blocks_with_links(&notes[i].blocks, Some(&link_targets)))
        .collect();

    let mut templates = TemplateEngine::with_builtin(&target.templates_dir, &target.template);
    let author_esc = escape_html(&target.author);
    let slug_of = |i: usize| slugs[i].clone().unwrap_or_default();

    // Individual post pages -> posts/<slug>.html
    for (pos, &i) in order.iter().enumerate() {
        let post = &notes[i];
        let display_date = format_date(&post.date);
        let page_title = format!("{} — {}", post.title, target.title);
        let title_esc = escape_html(&post.title);
        let date_esc = escape_html(&post.date);

        let next_link = match order.get(pos + 1) {
            Some(&next) => format!(
                r#"<a href="./{}.html" class="underline underline-offset-4 hover:text-neutral-950">{} →</a>"#,
                slug_of(next),
                escape_html(&notes[next].title)
            ),
            None => String::new(),
        };

        let html = templates.render_with_base(
            "post.html",
            &page_title,
            "../",
            &[
                ("root_prefix", "../"),
                ("author", &author_esc),
                ("title", &title_esc),
                ("iso_date", &date_esc),
                ("display_date", &display_date),
                ("body", &bodies[pos]),
                ("next_link", &next_link),
            ],
        )?;

        let out_path = posts_out.join(format!("{}.html", slug_of(i)));
        fs::write(&out_path, html)?;
        println!("  post  -> {}", out_path.display());
    }

    // Index page
    let mut post_items = Vec::new();
    for &i in &order {
        let post = &notes[i];
        let url = format!("./posts/{}.html", slug_of(i));
        let item = templates.render(
            "partials/post_item.html",
            &[
                ("url", &url),
                ("title", &escape_html(&post.title)),
                ("summary", &escape_html(&post.summary)),
                ("iso_date", &escape_html(&post.date)),
                ("display_date", &format_date(&post.date)),
            ],
        )?;
        post_items.push(item);
    }

    let index_html = templates.render_with_base(
        "index.html",
        &target.title,
        "./",
        &[
            ("root_prefix", "./"),
            ("title", &escape_html(&target.title)),
            ("author", &author_esc),
            ("tagline", &escape_html(&target.tagline)),
            ("post_items", &post_items.join("\n")),
        ],
    )?;

    let index_path = out_dir.join("index.html");
    fs::write(&index_path, index_html)?;
    println!(
        "  index -> {} ({} post{}, site `{}`)",
        index_path.display(),
        order.len(),
        if order.len() == 1 { "" } else { "s" },
        target.name
    );
    Ok(())
}

fn note_key(content_dir: &Path, path: &Path, title: &str) -> NoteKey {
    let rel = path
        .strip_prefix(content_dir)
        .unwrap_or(path)
        .with_extension("")
        .to_string_lossy()
        .replace('\\', "/");
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    NoteKey {
        rel,
        stem,
        title: title.to_string(),
    }
}

fn collect_markdown_files(
    dir: &Path,
    out_dirs: &[PathBuf],
    out: &mut Vec<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let path = entry.path();
        if out_dirs.contains(&path) {
            continue;
        }
        let ty = entry.file_type()?;
        if ty.is_dir() {
            if name.to_str().is_some_and(is_ignored_dir) {
                continue;
            }
            collect_markdown_files(&path, out_dirs, out)?;
        } else {
            if name.to_str().is_some_and(|s| s.starts_with('.')) {
                continue;
            }
            if path.extension().and_then(|s| s.to_str()) == Some("md") {
                out.push(path);
            }
        }
    }
    Ok(())
}

const BUNDLED_FONTS: &[(&str, &[u8])] = &[
    ("OpenMono-Regular.woff2", include_bytes!("../templates/editorial/fonts/OpenMono-Regular.woff2")),
    ("OpenMono-Italic.woff2", include_bytes!("../templates/editorial/fonts/OpenMono-Italic.woff2")),
    ("OpenMono-Medium.woff2", include_bytes!("../templates/editorial/fonts/OpenMono-Medium.woff2")),
    ("OpenMono-SemiBold.woff2", include_bytes!("../templates/editorial/fonts/OpenMono-SemiBold.woff2")),
    ("OpenMono-Bold.woff2", include_bytes!("../templates/editorial/fonts/OpenMono-Bold.woff2")),
];

fn write_bundled_fonts(fonts_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(fonts_dir)?;
    for (name, bytes) in BUNDLED_FONTS {
        let dest = fonts_dir.join(name);
        if !dest.exists() {
            fs::write(dest, bytes)?;
        }
    }
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(dir: &Path, file: &str, title: &str, publish: &str, body: &str) {
        fs::write(
            dir.join(file),
            format!("---\ntitle: {title}\ndate: 2026-12-01\npublish: {publish}\n---\n\n{body}\n"),
        )
        .unwrap();
    }

    #[test]
    fn builds_each_site_and_drops_cross_site_links() {
        let dir = std::env::temp_dir().join(format!("nimbus-multisite-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".nimbus")).unwrap();
        fs::write(
            dir.join(".nimbus/site.toml"),
            "title = \"Blog\"\n\n[sites.work]\ntitle = \"Work\"\ncname = \"work.example.com\"\n",
        )
        .unwrap();
        note(&dir, "a.md", "A", "true", "To [[B]], [[Both]], [[Hidden]].");
        note(&dir, "b.md", "B", "work", "To [[A]] and [[Both]].");
        note(&dir, "both.md", "Both", "[true, work]", "x");
        note(&dir, "hidden.md", "Hidden", "false", "x");

        let cfg = SiteConfig::load(&dir).unwrap();
        let built = build(&cfg).unwrap();
        assert_eq!(built.len(), 2);
        assert_eq!((built[0].target.name.as_str(), built[0].posts), ("default", 2));
        assert_eq!((built[1].target.name.as_str(), built[1].posts), ("work", 2));

        let a = fs::read_to_string(dir.join(".nimbus/dist/posts/a.html")).unwrap();
        assert!(a.contains(r#"href="./both.html""#));
        assert!(a.contains("To B, "));
        assert!(a.contains(", Hidden."));
        let b = fs::read_to_string(dir.join(".nimbus/sites/work/posts/b.html")).unwrap();
        assert!(b.contains("To A and "));
        assert!(b.contains(r#"href="./both.html""#));

        assert!(!dir.join(".nimbus/dist/posts/b.html").exists());
        assert!(!dir.join(".nimbus/sites/work/posts/a.html").exists());
        assert!(!dir.join(".nimbus/dist/CNAME").exists());
        assert!(dir.join(".nimbus/sites/work/CNAME").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn skips_empty_default_site_when_named_sites_exist() {
        let dir = std::env::temp_dir().join(format!("nimbus-onlynamed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".nimbus")).unwrap();
        fs::write(dir.join(".nimbus/site.toml"), "[sites.work]\n").unwrap();
        note(&dir, "b.md", "B", "work", "x");
        let built = build(&SiteConfig::load(&dir).unwrap()).unwrap();
        assert_eq!(built.len(), 1);
        assert_eq!(built[0].target.name, "work");
        let _ = fs::remove_dir_all(&dir);
    }
}
