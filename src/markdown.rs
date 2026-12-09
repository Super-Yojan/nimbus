use std::fs;
use std::path::Path;

use crate::highlight::highlight_code;

pub struct Post {
    pub slug: String,
    pub title: String,
    pub date: String,
    pub summary: String,
    pub blocks: Vec<Block>,
}

pub enum Side {
    Left,
    Right,
}

pub struct Sidenote {
    pub side: Side,
    pub text: String,
}

#[derive(Clone)]
pub struct MarginNote {
    pub id: Option<String>,
    pub text: String,
}

pub enum Block {
    Heading {
        level: usize,
        text: String,
    },
    Paragraph {
        text: String,
        left_notes: Vec<MarginNote>,
        right_notes: Vec<MarginNote>,
    },
    Figure {
        caption: String,
        src: String,
    },
    List {
        ordered: bool,
        items: Vec<String>,
        left_notes: Vec<MarginNote>,
        right_notes: Vec<MarginNote>,
    },
    Code {
        lang: String,
        content: String,
    },
    Note {
        text: String,
    },
}

pub fn parse_post(path: &Path) -> Result<Post, Box<dyn std::error::Error>> {
    let raw = fs::read_to_string(path)?;
    let slug = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("post")
        .to_string();

    let (frontmatter, body) = split_frontmatter(&raw);

    let mut title = slug.replace('-', " ");
    let mut date = String::new();
    let mut summary = String::new();

    for line in frontmatter.lines() {
        if let Some((key, val)) = line.split_once(':') {
            let key = key.trim();
            let val = val.trim().trim_matches('"').trim_matches('\'');
            match key {
                "title" => title = val.to_string(),
                "date" => date = val.to_string(),
                "summary" => summary = val.to_string(),
                _ => {}
            }
        }
    }

    let blocks = parse_blocks(body);

    Ok(Post {
        slug,
        title,
        date,
        summary,
        blocks,
    })
}

pub fn render_blocks(blocks: &[Block]) -> String {
    let mut note_counter = 0usize;
    blocks
        .iter()
        .map(|b| render_block(b, &mut note_counter))
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub fn format_date(iso: &str) -> String {
    let parts: Vec<&str> = iso.split('-').collect();
    if parts.len() == 3 {
        let month = match parts[1] {
            "01" => "Jan",
            "02" => "Feb",
            "03" => "Mar",
            "04" => "Apr",
            "05" => "May",
            "06" => "Jun",
            "07" => "Jul",
            "08" => "Aug",
            "09" => "Sep",
            "10" => "Oct",
            "11" => "Nov",
            "12" => "Dec",
            _ => return iso.to_string(),
        };
        return format!("{} {}, {}", month, parts[2], parts[0]);
    }
    iso.to_string()
}

pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn split_frontmatter(raw: &str) -> (&str, &str) {
    let trimmed = raw.trim_start();
    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            let fm = &rest[..end];
            let body = &rest[end + 4..];
            return (fm.trim(), body.trim());
        }
    }
    ("", raw)
}

fn parse_blocks(body: &str) -> Vec<Block> {
    let lines: Vec<&str> = body.lines().collect();
    let mut blocks: Vec<Block> = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let trimmed = lines[i].trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block: ```lang
        if let Some(lang) = trimmed.strip_prefix("```") {
            let lang = lang.trim().to_string();
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push(Block::Code {
                lang,
                content: code_lines.join("\n"),
            });
            continue;
        }

        // Headings (#, ##, ###, ####)
        if let Some(text) = trimmed.strip_prefix("#### ") {
            blocks.push(Block::Heading {
                level: 4,
                text: text.trim().to_string(),
            });
            i += 1;
            continue;
        }
        if let Some(text) = trimmed.strip_prefix("### ") {
            blocks.push(Block::Heading {
                level: 3,
                text: text.trim().to_string(),
            });
            i += 1;
            continue;
        }
        if let Some(text) = trimmed.strip_prefix("## ") {
            blocks.push(Block::Heading {
                level: 2,
                text: text.trim().to_string(),
            });
            i += 1;
            continue;
        }
        if let Some(text) = trimmed.strip_prefix("# ") {
            blocks.push(Block::Heading {
                level: 1,
                text: text.trim().to_string(),
            });
            i += 1;
            continue;
        }

        // Standalone image figure: ![caption](src)
        if trimmed.starts_with("![") && trimmed.ends_with(')') {
            if let Some((caption, src)) = parse_image(trimmed) {
                blocks.push(Block::Figure { caption, src });
                i += 1;
                continue;
            }
        }

        // Sidenote or note: > [left] ..., > [right] ..., > [note] ...
        if trimmed.starts_with('>') {
            let mut quote_lines = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('>') {
                let q = lines[i].trim().trim_start_matches('>').trim();
                quote_lines.push(q);
                i += 1;
            }
            let joined = quote_lines.join(" ");
            if let Some(text) = joined.strip_prefix("[left]") {
                attach_sidenote(
                    &mut blocks,
                    Sidenote {
                        side: Side::Left,
                        text: text.trim().to_string(),
                    },
                );
            } else if let Some(text) = joined.strip_prefix("[right]") {
                attach_sidenote(
                    &mut blocks,
                    Sidenote {
                        side: Side::Right,
                        text: text.trim().to_string(),
                    },
                );
            } else if let Some(text) = joined.strip_prefix("[note]") {
                blocks.push(Block::Note {
                    text: text.trim().to_string(),
                });
            } else {
                blocks.push(Block::Note { text: joined });
            }
            continue;
        }

        // Ordered list
        if is_ordered_item(trimmed) {
            let mut items = Vec::new();
            while i < lines.len() && is_ordered_item(lines[i].trim()) {
                items.push(strip_ordered_prefix(lines[i].trim()).to_string());
                i += 1;
            }
            blocks.push(Block::List {
                ordered: true,
                items,
                left_notes: Vec::new(),
                right_notes: Vec::new(),
            });
            continue;
        }

        // Unordered list
        if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            let mut items = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim();
                if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
                    items.push(item.trim().to_string());
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(Block::List {
                ordered: false,
                items,
                left_notes: Vec::new(),
                right_notes: Vec::new(),
            });
            continue;
        }

        // Paragraph
        let mut para_lines = Vec::new();
        while i < lines.len() {
            let t = lines[i].trim();
            if t.is_empty()
                || t.starts_with("```")
                || t.starts_with("# ")
                || t.starts_with("## ")
                || t.starts_with("### ")
                || t.starts_with("#### ")
                || t.starts_with('>')
                || t.starts_with("- ")
                || t.starts_with("* ")
                || is_ordered_item(t)
                || (t.starts_with("![") && t.ends_with(')'))
            {
                break;
            }
            para_lines.push(t);
            i += 1;
        }
        blocks.push(Block::Paragraph {
            text: para_lines.join(" "),
            left_notes: Vec::new(),
            right_notes: Vec::new(),
        });
    }

    blocks
}

fn attach_sidenote(blocks: &mut Vec<Block>, sidenote: Sidenote) {
    let note = MarginNote {
        id: None,
        text: sidenote.text,
    };
    match blocks.last_mut() {
        Some(Block::Paragraph {
            left_notes,
            right_notes,
            ..
        })
        | Some(Block::List {
            left_notes,
            right_notes,
            ..
        }) => match sidenote.side {
            Side::Left => left_notes.push(note),
            Side::Right => right_notes.push(note),
        },
        _ => {
            blocks.push(Block::Note { text: note.text });
        }
    }
}

fn parse_image(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("![")?;
    let (caption, after) = rest.split_once("](")?;
    let src = after.strip_suffix(')')?;
    Some((caption.trim().to_string(), src.trim().to_string()))
}

fn is_ordered_item(s: &str) -> bool {
    if let Some((num, _)) = s.split_once(". ") {
        !num.is_empty() && num.chars().all(|c| c.is_ascii_digit())
    } else {
        false
    }
}

fn strip_ordered_prefix(s: &str) -> &str {
    s.split_once(". ").map(|(_, rest)| rest.trim()).unwrap_or(s)
}

fn resolve_post_asset_path(src: &str) -> String {
    if src.starts_with("http://")
        || src.starts_with("https://")
        || src.starts_with('/')
        || src.starts_with("../")
    {
        src.to_string()
    } else if let Some(stripped) = src.strip_prefix("./") {
        format!("../{}", stripped)
    } else {
        format!("../{}", src)
    }
}

fn render_inline(input: &str) -> String {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut counter = 0usize;
    render_inline_with_notes(input, &mut left, &mut right, &mut counter)
}

fn render_inline_with_notes(
    input: &str,
    left_notes: &mut Vec<MarginNote>,
    right_notes: &mut Vec<MarginNote>,
    note_counter: &mut usize,
) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::new();
    let mut i = 0;

    while i < chars.len() {
        // Inline code: `...`
        if chars[i] == '`' {
            if let Some(end) = find_char(&chars, i + 1, '`') {
                let code: String = chars[i + 1..end].iter().collect();
                out.push_str("<code class=\"rounded bg-neutral-100 px-1 py-0.5 text-[12px]\">");
                out.push_str(&escape_html(&code));
                out.push_str("</code>");
                i = end + 1;
                continue;
            }
        }

        // Highlighted term: ==...== with optional attached sidenote [[left|right] [...]]
        if i + 1 < chars.len() && chars[i] == '=' && chars[i + 1] == '=' {
            if let Some(end) = find_pair(&chars, i + 2, '=') {
                let inner: String = chars[i + 2..end].iter().collect();
                i = end + 2;

                if let Some((side, note, next_idx)) = parse_attached_sidenote(&chars, i) {
                    *note_counter += 1;
                    let note_id = format!("n{}", *note_counter);
                    let side_attr = match side {
                        Side::Left => "left",
                        Side::Right => "right",
                    };
                    let note_html = render_inline(&note);
                    out.push_str(&format!(
                        "<span data-note-id=\"{note_id}\" data-note-side=\"{side_attr}\" role=\"button\" tabindex=\"0\" onclick=\"toggleNote(this)\" onkeydown=\"if(event.key==='Enter'||event.key===' '){{event.preventDefault();toggleNote(this)}}\" class=\"text-[#a64b55] underline decoration-[#d8a3a8] underline-offset-4 cursor-pointer lg:cursor-default\">"
                    ));
                    out.push_str(&escape_html(&inner));
                    out.push_str("</span>");
                    out.push_str(
                        "<span data-mobile-note class=\"hidden lg:hidden my-2 block indent-0 border-l-2 border-[#d8a3a8] pl-3 text-[11px] leading-relaxed text-neutral-500\">",
                    );
                    out.push_str(&note_html);
                    out.push_str("</span>");

                    let margin_note = MarginNote {
                        id: Some(note_id),
                        text: note,
                    };
                    match side {
                        Side::Left => left_notes.push(margin_note),
                        Side::Right => right_notes.push(margin_note),
                    }
                    i = next_idx;
                } else {
                    out.push_str(
                        "<span class=\"text-[#a64b55] underline decoration-[#d8a3a8] underline-offset-4\">",
                    );
                    out.push_str(&escape_html(&inner));
                    out.push_str("</span>");
                }
                continue;
            }
        }

        // Bold: **...**
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = find_pair(&chars, i + 2, '*') {
                let inner: String = chars[i + 2..end].iter().collect();
                out.push_str("<strong class=\"font-semibold\">");
                out.push_str(&escape_html(&inner));
                out.push_str("</strong>");
                i = end + 2;
                continue;
            }
        }

        // Italic: *...*
        if chars[i] == '*' {
            if let Some(end) = find_char(&chars, i + 1, '*') {
                let inner: String = chars[i + 1..end].iter().collect();
                out.push_str("<em>");
                out.push_str(&escape_html(&inner));
                out.push_str("</em>");
                i = end + 1;
                continue;
            }
        }

        // Link: [text](url)
        if chars[i] == '[' {
            if let Some(close_bracket) = find_char(&chars, i + 1, ']') {
                if close_bracket + 1 < chars.len() && chars[close_bracket + 1] == '(' {
                    if let Some(close_paren) = find_char(&chars, close_bracket + 2, ')') {
                        let text: String = chars[i + 1..close_bracket].iter().collect();
                        let url: String = chars[close_bracket + 2..close_paren].iter().collect();
                        out.push_str("<a href=\"");
                        out.push_str(&escape_html(&url));
                        out.push_str(
                            "\" class=\"underline underline-offset-4 hover:text-neutral-600\">",
                        );
                        out.push_str(&escape_html(&text));
                        out.push_str("</a>");
                        i = close_paren + 1;
                        continue;
                    }
                }
            }
        }

        match chars[i] {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
        i += 1;
    }

    out
}

fn find_char(chars: &[char], start: usize, target: char) -> Option<usize> {
    (start..chars.len()).find(|&idx| chars[idx] == target)
}

fn find_pair(chars: &[char], start: usize, target: char) -> Option<usize> {
    let mut idx = start;
    while idx + 1 < chars.len() {
        if chars[idx] == target && chars[idx + 1] == target {
            return Some(idx);
        }
        idx += 1;
    }
    None
}

/// Parses `[[right] [note text]]` or `[[left][note text]]` starting at `start`.
fn parse_attached_sidenote(chars: &[char], start: usize) -> Option<(Side, String, usize)> {
    if start + 2 > chars.len() || chars[start] != '[' || chars[start + 1] != '[' {
        return None;
    }

    let side_end = find_char(chars, start + 2, ']')?;
    let side_str: String = chars[start + 2..side_end].iter().collect();
    let side = match side_str.trim().to_ascii_lowercase().as_str() {
        "left" => Side::Left,
        "right" => Side::Right,
        _ => return None,
    };

    let mut idx = side_end + 1;
    while idx < chars.len() && chars[idx].is_whitespace() {
        idx += 1;
    }
    if idx >= chars.len() || chars[idx] != '[' {
        return None;
    }
    idx += 1; // skip opening '[' of note text

    let note_start = idx;
    let mut depth = 1usize;
    while idx < chars.len() && depth > 0 {
        match chars[idx] {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        if depth > 0 {
            idx += 1;
        }
    }
    if depth != 0 {
        return None;
    }
    let note_end = idx;
    idx += 1; // skip closing ']' of note text

    while idx < chars.len() && chars[idx].is_whitespace() {
        idx += 1;
    }
    if idx >= chars.len() || chars[idx] != ']' {
        return None;
    }
    idx += 1; // skip outer closing ']'

    let note: String = chars[note_start..note_end].iter().collect();
    Some((side, note.trim().to_string(), idx))
}

fn capitalize_lang(lang: &str) -> String {
    match lang.to_ascii_lowercase().as_str() {
        "" => "Code".to_string(),
        "py" | "python" => "Python".to_string(),
        "rs" | "rust" => "Rust".to_string(),
        "js" | "javascript" => "JavaScript".to_string(),
        "ts" | "typescript" => "TypeScript".to_string(),
        "cpp" | "c++" => "C++".to_string(),
        "c" => "C".to_string(),
        "sh" | "bash" | "zsh" | "shell" => "Shell".to_string(),
        "json" => "JSON".to_string(),
        "toml" => "TOML".to_string(),
        "yaml" | "yml" => "YAML".to_string(),
        "html" => "HTML".to_string(),
        "css" => "CSS".to_string(),
        _ => {
            let mut chars = lang.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => "Code".to_string(),
            }
        }
    }
}

fn lang_icon_html(lang: &str) -> String {
    let class = match lang.to_ascii_lowercase().as_str() {
        "py" | "python" => Some("devicon-python-plain"),
        "rs" | "rust" => Some("devicon-rust-original"),
        "js" | "javascript" | "jsx" => Some("devicon-javascript-plain"),
        "ts" | "typescript" | "tsx" => Some("devicon-typescript-plain"),
        "c" | "h" => Some("devicon-c-plain"),
        "cpp" | "c++" | "hpp" => Some("devicon-cplusplus-plain"),
        "swift" => Some("devicon-swift-plain"),
        "sh" | "bash" | "zsh" | "shell" => Some("devicon-bash-plain"),
        "go" | "golang" => Some("devicon-go-original-wordmark"),
        "java" => Some("devicon-java-plain"),
        "html" | "htm" => Some("devicon-html5-plain"),
        "css" => Some("devicon-css3-plain"),
        "json" => Some("devicon-json-plain"),
        "yaml" | "yml" => Some("devicon-yaml-plain"),
        "docker" | "dockerfile" => Some("devicon-docker-plain"),
        "sql" => Some("devicon-azuresqldatabase-plain"),
        "zig" => Some("devicon-zig-original"),
        "lua" => Some("devicon-lua-plain"),
        "md" | "markdown" => Some("devicon-markdown-original"),
        "apple" | "metal" => Some("devicon-apple-original"),
        _ => None,
    };

    match class {
        Some(cls) => format!(
            r#"<i class="{cls} text-[13px] leading-none" aria-hidden="true"></i>"#
        ),
        None => r#"<span class="text-[11px] leading-none" aria-hidden="true">&lt;/&gt;</span>"#
            .to_string(),
    }
}

fn render_margin_notes(side: Side, notes: &[MarginNote]) -> String {
    if notes.is_empty() {
        return String::new();
    }
    let body = notes
        .iter()
        .map(|n| {
            let attr = match &n.id {
                Some(id) => format!(" data-note-for=\"{}\"", id),
                None => String::new(),
            };
            format!("        <p{attr}>{}</p>", render_inline(&n.text))
        })
        .collect::<Vec<_>>()
        .join("\n");

    match side {
        Side::Left => format!(
            r#"      <aside data-margin="left" class="relative hidden lg:block lg:col-start-2 lg:col-span-1 lg:row-start-1 self-stretch text-[11px] leading-relaxed text-neutral-500 lg:text-right">
{body}
      </aside>"#
        ),
        Side::Right => format!(
            r#"      <aside data-margin="right" class="relative hidden lg:block lg:col-start-6 lg:col-span-1 lg:row-start-1 self-stretch text-[11px] leading-relaxed text-neutral-500">
{body}
      </aside>"#
        ),
    }
}

fn render_block(block: &Block, note_counter: &mut usize) -> String {
    match block {
        Block::Heading { level, text } => {
            let (tag, size_cls) = match level {
                1 => ("h1", "heading-1"),
                2 => ("h2", "heading-2"),
                3 => ("h3", "heading-3"),
                _ => ("h4", "heading-4"),
            };
            let rendered = render_inline(text);
            format!(
                r#"    <div class="grid grid-cols-1 lg:grid-cols-7 lg:gap-x-8 mb-6 mt-10">
      <{tag} class="lg:col-start-3 lg:col-span-3 {size_cls} tracking-tight text-neutral-950">{rendered}</{tag}>
    </div>"#
            )
        }
        Block::Paragraph {
            text,
            left_notes,
            right_notes,
        } => {
            let mut left = left_notes.clone();
            let mut right = right_notes.clone();
            let rendered = render_inline_with_notes(text, &mut left, &mut right, note_counter);
            let indent = if !left.is_empty() || !right.is_empty() {
                " indent-4"
            } else {
                ""
            };
            let left_aside = render_margin_notes(Side::Left, &left);
            let right_aside = render_margin_notes(Side::Right, &right);
            format!(
                r#"    <div class="grid grid-cols-1 lg:grid-cols-7 lg:gap-x-8 mb-14 items-start">
      <p data-note-host class="lg:col-start-3 lg:col-span-3 lg:row-start-1 text-[13.5px] leading-[1.7] text-neutral-800{indent}">
        {rendered}
      </p>
{left_aside}
{right_aside}
    </div>"#
            )
        }
        Block::Figure { caption, src } => {
            let resolved_src = resolve_post_asset_path(src);
            let alt = escape_html(caption);
            let cap_html = render_inline(caption);
            format!(
                r#"    <figure class="grid grid-cols-1 lg:grid-cols-7 lg:gap-x-8 mb-10 items-end">
      <div class="lg:col-start-3 lg:col-span-3 lg:row-start-1">
        <img src="{resolved_src}" alt="{alt}" class="w-full h-auto">
      </div>
      <figcaption class="mt-3 lg:mt-0 lg:col-start-2 lg:col-span-1 lg:row-start-1 text-center lg:text-right text-[11px] italic leading-relaxed text-neutral-600 lg:pb-1">
        {cap_html}
      </figcaption>
    </figure>"#
            )
        }
        Block::List {
            ordered,
            items,
            left_notes,
            right_notes,
        } => {
            let tag = if *ordered { "ol" } else { "ul" };
            let list_style = if *ordered { "list-decimal" } else { "list-disc" };
            let mut left = left_notes.clone();
            let mut right = right_notes.clone();
            let items_html: String = items
                .iter()
                .map(|item| {
                    format!(
                        "        <li>{}</li>",
                        render_inline_with_notes(item, &mut left, &mut right, note_counter)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let left_aside = render_margin_notes(Side::Left, &left);
            let right_aside = render_margin_notes(Side::Right, &right);
            format!(
                r#"    <div class="grid grid-cols-1 lg:grid-cols-7 lg:gap-x-8 mb-8 items-start">
      <{tag} data-note-host class="lg:col-start-3 lg:col-span-3 lg:row-start-1 mx-auto w-fit {list_style} list-inside space-y-1 text-[13.5px] leading-relaxed text-neutral-800">
{items_html}
      </{tag}>
{left_aside}
{right_aside}
    </div>"#
            )
        }
        Block::Code { lang, content } => {
            let label = capitalize_lang(lang);
            let icon = lang_icon_html(lang);
            let highlighted = highlight_code(lang, content);
            format!(
                r#"    <div class="grid grid-cols-1 lg:grid-cols-7 lg:gap-x-8 mb-6">
      <div class="lg:col-start-3 lg:col-span-3 rounded-lg border border-neutral-300 bg-white overflow-hidden">
        <div class="flex items-center justify-between border-b border-neutral-200 bg-neutral-100/70 px-3.5 py-2">
          <span class="inline-flex items-center gap-1.5 text-[11px] text-neutral-600">{icon}<span>{label}</span></span>
          <button type="button" onclick="copyCode(this)" aria-label="Copy code" class="relative inline-flex items-center text-neutral-500 hover:text-neutral-900 transition-colors cursor-pointer">
            <span data-copy-tip class="pointer-events-none absolute right-full mr-2 top-1/2 -translate-y-1/2 whitespace-nowrap rounded bg-neutral-900 px-1.5 py-0.5 text-[10px] text-white opacity-0 transition-opacity duration-150">Copied</span>
            <svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
              <rect width="14" height="14" x="8" y="8" rx="2" ry="2"></rect>
              <path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"></path>
            </svg>
          </button>
        </div>
        <pre class="overflow-x-auto p-4 text-[12px] leading-[1.7] text-neutral-800"><code>{highlighted}</code></pre>
      </div>
    </div>"#
            )
        }
        Block::Note { text } => {
            let rendered = render_inline(text);
            format!(
                r#"    <div class="grid grid-cols-1 lg:grid-cols-7 lg:gap-x-8 mb-10">
      <p class="lg:col-start-3 lg:col-span-3 text-[12.5px] leading-relaxed text-neutral-500">
        {rendered}
      </p>
    </div>"#
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_attached_sidenotes() {
        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut counter = 0usize;
        let html = render_inline_with_notes(
            "Fast ==memory bandwidth==[[right] [Rate of data movement [GB/s].]] and ==scale==[[left][Depends on head dim.]] end.",
            &mut left,
            &mut right,
            &mut counter,
        );
        assert!(html.contains(">memory bandwidth</span>"));
        assert!(html.contains(">scale</span>"));
        assert!(html.contains("data-note-id=\"n1\""));
        assert!(html.contains("data-note-id=\"n2\""));
        assert!(!html.contains("[[right]"));
        assert!(!html.contains("[[left]"));
        assert_eq!(right.len(), 1);
        assert_eq!(right[0].text, "Rate of data movement [GB/s].");
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].text, "Depends on head dim.");
    }
}
