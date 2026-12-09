use std::fs;
use std::path::Path;

use crate::config::SiteConfig;
use crate::markdown::{Post, escape_html, format_date, parse_post, render_blocks};
use crate::template::TemplateEngine;

pub fn clean(cfg: &SiteConfig) -> Result<(), Box<dyn std::error::Error>> {
    if cfg.out_dir.exists() {
        fs::remove_dir_all(&cfg.out_dir)?;
    }
    Ok(())
}

pub fn build(cfg: &SiteConfig) -> Result<(), Box<dyn std::error::Error>> {
    clean(cfg)?;
    let posts_out = cfg.out_dir.join("posts");
    fs::create_dir_all(&posts_out)?;

    // Copy static asset directories (fonts/, images/, etc.) into out_dir
    for dir in &cfg.static_dirs {
        if dir.exists() {
            if let Some(name) = dir.file_name() {
                let dest = cfg.out_dir.join(name);
                copy_dir_all(dir, &dest)?;
            }
        }
    }

    // Add .nojekyll and optional CNAME for GitHub Pages
    fs::write(cfg.out_dir.join(".nojekyll"), "")?;
    if let Some(cname) = &cfg.cname {
        fs::write(cfg.out_dir.join("CNAME"), format!("{}\n", cname))?;
    }

    // Parse all markdown posts in content_dir
    let mut posts: Vec<Post> = Vec::new();
    if cfg.content_dir.exists() {
        for entry in fs::read_dir(&cfg.content_dir)? {
            let path = entry?.path();
            if path.extension().and_then(|s| s.to_str()) == Some("md") {
                posts.push(parse_post(&path)?);
            }
        }
    }

    // Sort newest first by ISO date, then by title
    posts.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.title.cmp(&b.title)));

    let mut templates = TemplateEngine::new(&cfg.templates_dir);

    // Build individual post pages -> dist/posts/<slug>.html
    for (idx, post) in posts.iter().enumerate() {
        let body = render_blocks(&post.blocks);
        let display_date = format_date(&post.date);
        let page_title = format!("{} — {}", post.title, cfg.title);
        let title_esc = escape_html(&post.title);
        let date_esc = escape_html(&post.date);
        let author_esc = escape_html(&cfg.author);

        let next_link = match posts.get(idx + 1) {
            Some(next) => format!(
                r#"<a href="./{}.html" class="underline underline-offset-4 hover:text-neutral-950">{} →</a>"#,
                next.slug,
                escape_html(&next.title)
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
                ("body", &body),
                ("next_link", &next_link),
            ],
        )?;

        let out_path = posts_out.join(format!("{}.html", post.slug));
        fs::write(&out_path, html)?;
        println!("  post  -> {}", out_path.display());
    }

    // Build index page -> dist/index.html
    let mut post_items = Vec::new();
    for post in &posts {
        let url = format!("./posts/{}.html", post.slug);
        let title_esc = escape_html(&post.title);
        let summary_esc = escape_html(&post.summary);
        let date_esc = escape_html(&post.date);
        let display_date = format_date(&post.date);

        let item = templates.render(
            "partials/post_item.html",
            &[
                ("url", &url),
                ("title", &title_esc),
                ("summary", &summary_esc),
                ("iso_date", &date_esc),
                ("display_date", &display_date),
            ],
        )?;
        post_items.push(item);
    }

    let author_esc = escape_html(&cfg.author);
    let title_esc = escape_html(&cfg.title);
    let tagline_esc = escape_html(&cfg.tagline);
    let post_items_html = post_items.join("\n");
    let index_html = templates.render_with_base(
        "index.html",
        &cfg.title,
        "./",
        &[
            ("root_prefix", "./"),
            ("title", &title_esc),
            ("author", &author_esc),
            ("tagline", &tagline_esc),
            ("post_items", &post_items_html),
        ],
    )?;

    let index_path = cfg.out_dir.join("index.html");
    fs::write(&index_path, index_html)?;
    println!(
        "  index -> {} ({} post{})",
        index_path.display(),
        posts.len(),
        if posts.len() == 1 { "" } else { "s" }
    );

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
