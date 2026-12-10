use std::fs;
use std::path::Path;

use crate::highlight::highlight_code;

pub struct Post {
    pub slug: String,
    pub title: String,
    pub date: String,
    pub summary: String,
    /// Sites this note publishes to (`publish:` in its frontmatter); empty means private.
    pub sites: Vec<String>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAlign {
    Left,
    Center,
    Right,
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
    Math {
        content: String,
    },
    Table {
        headers: Vec<String>,
        alignments: Vec<TableAlign>,
        rows: Vec<Vec<String>>,
    },
    Note {
        text: String,
    },
}

pub fn parse_post(path: &Path) -> Result<Post, Box<dyn std::error::Error>> {
    let raw = fs::read_to_string(path)?;
    let raw_stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("post");
    let slug = slugify(raw_stem);

    let (frontmatter, body) = split_frontmatter(&raw);

    let mut title = raw_stem.replace('-', " ");
    let mut date = String::new();
    let mut summary = String::new();
    let mut sites = Vec::new();

    for line in frontmatter.lines() {
        if let Some((key, val)) = line.split_once(':') {
            let key = key.trim();
            let val = val.trim().trim_matches('"').trim_matches('\'');
            match key.to_ascii_lowercase().as_str() {
                "title" => title = val.to_string(),
                "date" => date = val.to_string(),
                "summary" => summary = val.to_string(),
                "publish" => sites = parse_publish_value(val),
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
        sites,
        blocks,
    })
}

/// Reads a frontmatter `publish:` value into site names: `true` is the default site,
/// `false` or nothing is private, `blog` is one site, and `[blog, work]` (or `blog, work`)
/// several. `true` inside a list also means the default site.
pub fn parse_publish_value(raw: &str) -> Vec<String> {
    let inner = raw
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    let mut sites: Vec<String> = Vec::new();
    for part in inner.split(',') {
        let part = part.trim().trim_matches('"').trim_matches('\'').trim();
        let name = if part.eq_ignore_ascii_case("true") {
            crate::config::DEFAULT_SITE.to_string()
        } else if part.is_empty() || part.eq_ignore_ascii_case("false") {
            continue;
        } else {
            part.to_string()
        };
        if !sites.contains(&name) {
            sites.push(name);
        }
    }
    sites
}

/// Writes site names back as a `publish:` value, the inverse of [`parse_publish_value`]:
/// `false`, `true`, `blog`, or `[true, work]`.
pub fn format_publish_value(sites: &[String]) -> String {
    let words: Vec<&str> = sites
        .iter()
        .map(|s| {
            if s == crate::config::DEFAULT_SITE {
                "true"
            } else {
                s.as_str()
            }
        })
        .collect();
    match words.as_slice() {
        [] => "false".to_string(),
        [one] => one.to_string(),
        many => format!("[{}]", many.join(", ")),
    }
}

pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "post".to_string()
    } else {
        trimmed
    }
}

pub fn render_blocks(blocks: &[Block]) -> String {
    render_blocks_with_links(blocks, None)
}

pub fn render_blocks_with_links(blocks: &[Block], targets: Option<&LinkTargets>) -> String {
    let mut note_counter = 0usize;
    blocks
        .iter()
        .map(|b| render_block(b, &mut note_counter, targets))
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

pub fn split_frontmatter(raw: &str) -> (&str, &str) {
    let stripped = raw.trim_start_matches('\u{feff}');
    let Some(after_open) = stripped.strip_prefix("---") else {
        return ("", stripped);
    };
    let Some(rest) = after_open
        .strip_prefix("\r\n")
        .or_else(|| after_open.strip_prefix('\n'))
    else {
        return ("", stripped);
    };

    let mut offset = 0usize;
    while offset <= rest.len() {
        let line_end_rel = rest[offset..].find('\n');
        let (line, next_offset) = match line_end_rel {
            Some(rel) => (&rest[offset..offset + rel], offset + rel + 1),
            None => (&rest[offset..], rest.len() + 1),
        };
        if line.trim_end_matches('\r').trim() == "---" {
            let fm = rest[..offset].trim_end_matches(['\r', '\n']);
            let body = if next_offset <= rest.len() {
                &rest[next_offset..]
            } else {
                ""
            };
            return (fm, body);
        }
        if next_offset > rest.len() {
            break;
        }
        offset = next_offset;
    }

    ("", stripped)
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

        // Display math block: $$...$$ (single-line or multi-line)
        if let Some(after) = trimmed.strip_prefix("$$") {
            let after = after.trim();
            if let Some(single) = after.strip_suffix("$$") {
                blocks.push(Block::Math {
                    content: single.trim().to_string(),
                });
                i += 1;
                continue;
            }
            i += 1;
            let mut math_lines = Vec::new();
            if !after.is_empty() {
                math_lines.push(after);
            }
            while i < lines.len() && !lines[i].trim().ends_with("$$") {
                math_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                let last = lines[i].trim().trim_end_matches("$$").trim();
                if !last.is_empty() {
                    math_lines.push(last);
                }
                i += 1;
            }
            blocks.push(Block::Math {
                content: math_lines.join("\n").trim().to_string(),
            });
            continue;
        }

        // GFM Markdown table: header row + separator row (| --- | :---: |) + body rows
        if starts_valid_table(&lines, i) {
            let start = i;
            i += 2;
            while i < lines.len() {
                let t = lines[i].trim();
                if t.is_empty() || !t.contains('|') {
                    break;
                }
                i += 1;
            }
            if let Some((headers, alignments, rows)) = parse_table_lines(&lines[start..i]) {
                blocks.push(Block::Table {
                    headers,
                    alignments,
                    rows,
                });
                continue;
            }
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
        if let Some((caption, src)) = parse_image(trimmed) {
            blocks.push(Block::Figure { caption, src });
            i += 1;
            continue;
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
                || t.starts_with("$$")
                || t.starts_with("# ")
                || t.starts_with("## ")
                || t.starts_with("### ")
                || t.starts_with("#### ")
                || t.starts_with('>')
                || t.starts_with("- ")
                || t.starts_with("* ")
                || is_ordered_item(t)
                || parse_image(t).is_some()
                || starts_valid_table(&lines, i)
            {
                break;
            }
            para_lines.push(t);
            i += 1;
        }
        if para_lines.is_empty() && i < lines.len() {
            para_lines.push(lines[i].trim());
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
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("![")?.strip_suffix(')')?;
    let (caption, src) = rest.split_once("](")?;
    if caption.contains(']') {
        return None;
    }
    Some((caption.trim().to_string(), src.trim().to_string()))
}

fn starts_valid_table(lines: &[&str], i: usize) -> bool {
    if i + 1 >= lines.len() || !lines[i].trim().contains('|') || !is_table_separator(lines[i + 1]) {
        return false;
    }
    let headers = split_table_cells(lines[i]);
    let sep_cells = split_table_cells(lines[i + 1]);
    !headers.is_empty() && headers.len() == sep_cells.len()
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

pub fn render_inline_with_targets(input: &str, targets: Option<&LinkTargets>) -> String {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut counter = 0usize;
    render_inline_with_notes(input, &mut left, &mut right, &mut counter, targets)
}

fn render_inline_with_notes(
    input: &str,
    left_notes: &mut Vec<MarginNote>,
    right_notes: &mut Vec<MarginNote>,
    note_counter: &mut usize,
    targets: Option<&LinkTargets>,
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

        // Inline LaTeX math: $...$ (preserved verbatim for KaTeX auto-render)
        if chars[i] == '$' && (i + 1 >= chars.len() || chars[i + 1] != '$') {
            if let Some(end) = find_inline_math_end(&chars, i + 1) {
                let math: String = chars[i + 1..end].iter().collect();
                out.push_str("<span class=\"math-inline\">$");
                out.push_str(&escape_html(&math));
                out.push_str("$</span>");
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
                    let note_html = render_inline_with_targets(&note, targets);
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

        // Wikilink: [[target]], [[target|label]] or [[target#heading]]
        if i + 1 < chars.len() && chars[i] == '[' && chars[i + 1] == '[' {
            if let Some(end) = find_pair(&chars, i + 2, ']') {
                let raw: String = chars[i..end + 2].iter().collect();
                if let Some(link) = crate::wikilinks::find_wikilinks(&raw)
                    .into_iter()
                    .find(|l| l.range.start == 0 && l.range.end == raw.len())
                {
                    match resolve_wikilink(&link.target, targets) {
                        Some(slug) => {
                            out.push_str("<a href=\"./");
                            out.push_str(&escape_html(&slug));
                            out.push_str(
                                ".html\" class=\"underline decoration-neutral-400 underline-offset-4 hover:text-neutral-600\">",
                            );
                            out.push_str(&escape_html(&link.label));
                            out.push_str("</a>");
                        }
                        // Private or missing note: keep the words, drop the link.
                        None => out.push_str(&escape_html(&link.label)),
                    }
                    i = end + 2;
                    continue;
                }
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

/// Which notes a site build may link to: wiki links whose target resolves to a published note
/// become links to its page; links to private or missing notes render as plain text.
pub struct LinkTargets {
    pub resolver: crate::wikilinks::LinkResolver,
    /// Page slug per note, `None` for a note that is not published.
    pub slugs: Vec<Option<String>>,
}

fn resolve_wikilink(target: &str, targets: Option<&LinkTargets>) -> Option<String> {
    match targets {
        Some(targets) => targets
            .resolver
            .resolve(target)
            .and_then(|idx| targets.slugs.get(idx).cloned().flatten()),
        None => Some(slugify(target)),
    }
}

fn find_char(chars: &[char], start: usize, target: char) -> Option<usize> {
    (start..chars.len()).find(|&idx| chars[idx] == target)
}

fn find_inline_math_end(chars: &[char], start: usize) -> Option<usize> {
    if start >= chars.len() || chars[start].is_whitespace() {
        return None;
    }
    let mut idx = start;
    while idx < chars.len() {
        if chars[idx] == '\\' {
            idx += 2;
            continue;
        }
        if chars[idx] == '$' {
            if idx > start && !chars[idx - 1].is_whitespace() {
                return Some(idx);
            }
            return None;
        }
        idx += 1;
    }
    None
}

pub fn is_table_separator(line: &str) -> bool {
    let cells = split_table_cells(line);
    if cells.is_empty() {
        return false;
    }
    cells.iter().all(|cell| {
        let c = cell.trim();
        if c.is_empty() {
            return false;
        }
        let inner = c.trim_start_matches(':').trim_end_matches(':');
        !inner.is_empty() && inner.chars().all(|ch| ch == '-')
    })
}

pub fn parse_table_lines(lines: &[&str]) -> Option<(Vec<String>, Vec<TableAlign>, Vec<Vec<String>>)> {
    if lines.len() < 2 || !is_table_separator(lines[1]) {
        return None;
    }
    let headers = split_table_cells(lines[0]);
    let sep_cells = split_table_cells(lines[1]);
    if headers.is_empty() || headers.len() != sep_cells.len() {
        return None;
    }
    let alignments = sep_cells
        .iter()
        .map(|cell| {
            let c = cell.trim();
            match (c.starts_with(':'), c.ends_with(':')) {
                (true, true) => TableAlign::Center,
                (false, true) => TableAlign::Right,
                _ => TableAlign::Left,
            }
        })
        .collect();

    let col_count = headers.len();
    let mut rows = Vec::new();
    for &line in &lines[2..] {
        let mut cells = split_table_cells(line);
        if cells.is_empty() {
            continue;
        }
        cells.resize(col_count, String::new());
        rows.push(cells);
    }

    Some((headers, alignments, rows))
}

fn split_table_cells(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    if !trimmed.contains('|') {
        return Vec::new();
    }
    let inner = trimmed
        .strip_prefix('|')
        .unwrap_or(trimmed)
        .strip_suffix('|')
        .unwrap_or(trimmed.strip_prefix('|').unwrap_or(trimmed));
    inner.split('|').map(|c| c.trim().to_string()).collect()
}

pub fn format_markdown_tables(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    let trailing_nl = body.ends_with('\n');
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0;
    let mut in_code = false;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            out.push(lines[i].to_string());
            i += 1;
            continue;
        }
        if !in_code
            && i + 1 < lines.len()
            && trimmed.contains('|')
            && is_table_separator(lines[i + 1])
        {
            let start = i;
            i += 2;
            while i < lines.len() {
                let t = lines[i].trim();
                if t.is_empty() || !t.contains('|') {
                    break;
                }
                i += 1;
            }
            if let Some((headers, alignments, rows)) = parse_table_lines(&lines[start..i]) {
                out.extend(format_single_table(&headers, &alignments, &rows));
                continue;
            }
            for &l in &lines[start..i] {
                out.push(l.to_string());
            }
            continue;
        }
        out.push(lines[i].to_string());
        i += 1;
    }

    let mut result = out.join("\n");
    if trailing_nl {
        result.push('\n');
    }
    result
}

fn format_single_table(
    headers: &[String],
    alignments: &[TableAlign],
    rows: &[Vec<String>],
) -> Vec<String> {
    let cols = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count().max(3)).collect();
    for row in rows {
        for (c, cell) in row.iter().enumerate().take(cols) {
            widths[c] = widths[c].max(cell.chars().count());
        }
    }

    let fmt_row = |cells: &[String]| -> String {
        let mut line = String::from("|");
        for c in 0..cols {
            let text = cells.get(c).map(String::as_str).unwrap_or("");
            let w = widths[c];
            let len = text.chars().count();
            let pad = w.saturating_sub(len);
            let align = alignments.get(c).copied().unwrap_or(TableAlign::Left);
            line.push(' ');
            match align {
                TableAlign::Left => {
                    line.push_str(text);
                    for _ in 0..pad {
                        line.push(' ');
                    }
                }
                TableAlign::Right => {
                    for _ in 0..pad {
                        line.push(' ');
                    }
                    line.push_str(text);
                }
                TableAlign::Center => {
                    let left = pad / 2;
                    let right = pad - left;
                    for _ in 0..left {
                        line.push(' ');
                    }
                    line.push_str(text);
                    for _ in 0..right {
                        line.push(' ');
                    }
                }
            }
            line.push_str(" |");
        }
        line
    };

    let mut sep = String::from("|");
    for c in 0..cols {
        let w = widths[c];
        let align = alignments.get(c).copied().unwrap_or(TableAlign::Left);
        sep.push(' ');
        match align {
            TableAlign::Left => {
                for _ in 0..w {
                    sep.push('-');
                }
            }
            TableAlign::Center => {
                sep.push(':');
                for _ in 0..w.saturating_sub(2).max(1) {
                    sep.push('-');
                }
                sep.push(':');
            }
            TableAlign::Right => {
                for _ in 0..w.saturating_sub(1).max(2) {
                    sep.push('-');
                }
                sep.push(':');
            }
        }
        sep.push_str(" |");
    }

    let mut lines = Vec::with_capacity(2 + rows.len());
    lines.push(fmt_row(headers));
    lines.push(sep);
    for row in rows {
        lines.push(fmt_row(row));
    }
    lines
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

fn render_margin_notes(
    side: Side,
    notes: &[MarginNote],
    targets: Option<&LinkTargets>,
) -> String {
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
            format!(
                "        <p{attr}>{}</p>",
                render_inline_with_targets(&n.text, targets)
            )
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

fn render_block(
    block: &Block,
    note_counter: &mut usize,
    targets: Option<&LinkTargets>,
) -> String {
    match block {
        Block::Heading { level, text } => {
            let (tag, size_cls) = match level {
                1 => ("h1", "heading-1"),
                2 => ("h2", "heading-2"),
                3 => ("h3", "heading-3"),
                _ => ("h4", "heading-4"),
            };
            let rendered = render_inline_with_targets(text, targets);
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
            let rendered =
                render_inline_with_notes(text, &mut left, &mut right, note_counter, targets);
            let indent = if !left.is_empty() || !right.is_empty() {
                " indent-4"
            } else {
                ""
            };
            let left_aside = render_margin_notes(Side::Left, &left, targets);
            let right_aside = render_margin_notes(Side::Right, &right, targets);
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
            let resolved_src = escape_html(&resolve_post_asset_path(src));
            let alt = escape_html(caption);
            let cap_html = render_inline_with_targets(caption, targets);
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
                        render_inline_with_notes(
                            item,
                            &mut left,
                            &mut right,
                            note_counter,
                            targets
                        )
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let left_aside = render_margin_notes(Side::Left, &left, targets);
            let right_aside = render_margin_notes(Side::Right, &right, targets);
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
        Block::Math { content } => {
            let escaped = escape_html(content);
            format!(
                r#"    <div class="grid grid-cols-1 lg:grid-cols-7 lg:gap-x-8 mb-8">
      <div class="math-block lg:col-start-3 lg:col-span-3 overflow-x-auto py-3 text-center text-[14px] text-neutral-900">
        $${escaped}$$
      </div>
    </div>"#
            )
        }
        Block::Table {
            headers,
            alignments,
            rows,
        } => {
            let align_cls = |idx: usize| match alignments.get(idx).copied().unwrap_or(TableAlign::Left) {
                TableAlign::Left => "text-left",
                TableAlign::Center => "text-center",
                TableAlign::Right => "text-right",
            };
            let head_cells: String = headers
                .iter()
                .enumerate()
                .map(|(i, h)| {
                    format!(
                        r#"<th class="px-3.5 py-2.5 font-semibold text-neutral-900 border-b border-neutral-300 {}">{}</th>"#,
                        align_cls(i),
                        render_inline_with_targets(h, targets)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n            ");
            let body_rows: String = rows
                .iter()
                .map(|row| {
                    let tds: String = row
                        .iter()
                        .enumerate()
                        .map(|(i, cell)| {
                            format!(
                                r#"<td class="px-3.5 py-2 text-neutral-800 border-b border-neutral-200/80 {}">{}</td>"#,
                                align_cls(i),
                                render_inline_with_targets(cell, targets)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n            ");
                    format!("          <tr class=\"even:bg-neutral-50/70 hover:bg-neutral-100/50 transition-colors\">\n            {tds}\n          </tr>")
                })
                .collect::<Vec<_>>()
                .join("\n");
            format!(
                r#"    <div class="grid grid-cols-1 lg:grid-cols-7 lg:gap-x-8 mb-8">
      <div class="lg:col-start-3 lg:col-span-3 overflow-x-auto rounded-lg border border-neutral-300 bg-white">
        <table class="w-full border-collapse text-[12px] leading-relaxed">
          <thead class="bg-neutral-100/80">
            <tr>
            {head_cells}
            </tr>
          </thead>
          <tbody>
{body_rows}
          </tbody>
        </table>
      </div>
    </div>"#
            )
        }
        Block::Note { text } => {
            let rendered = render_inline_with_targets(text, targets);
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
            None,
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

    #[test]
    fn parses_math_blocks_and_inline_math() {
        let md = "Euler's identity $e^{i\\pi} + 1 = 0$ is famous.\n\n$$\nE = mc^2\n$$";
        let blocks = parse_blocks(md);
        assert_eq!(blocks.len(), 2);
        let html = render_blocks(&blocks);
        assert!(html.contains(r#"<span class="math-inline">$e^{i\pi} + 1 = 0$</span>"#));
        assert!(html.contains("$$E = mc^2$$"));
    }

    #[test]
    fn parses_and_renders_markdown_tables() {
        let md = "| Model | Latency | Score |\n| :--- | :---: | ---: |\n| A | 12ms | 98.5 |\n| B | 24ms | 99.1 |";
        let blocks = parse_blocks(md);
        assert_eq!(blocks.len(), 1);
        let html = render_blocks(&blocks);
        assert!(html.contains("<table"));
        assert!(html.contains("text-left"));
        assert!(html.contains("text-center"));
        assert!(html.contains("text-right"));
        assert!(html.contains("98.5"));
    }

    #[test]
    fn formats_markdown_tables_cleanly() {
        let raw = "|Model|Latency|Score|\n|---| :---: |---:|\n|Baseline|18ms|94.2%|\n|Fused MLX|6ms|98.7%|";
        let formatted = format_markdown_tables(raw);
        let expected = "\
| Model     | Latency | Score |
| --------- | :-----: | ----: |
| Baseline  |  18ms   | 94.2% |
| Fused MLX |   6ms   | 98.7% |";
        assert_eq!(formatted, expected);
    }

    #[test]
    fn renders_wikilinks_with_and_without_label() {
        let html = render_inline_with_targets(
            "See [[Second Note]] and [[Attention in MLX|MLX post]].",
            None,
        );
        assert!(html.contains(r#"<a href="./second-note.html""#));
        assert!(html.contains(">Second Note</a>"));
        assert!(html.contains(r#"<a href="./attention-in-mlx.html""#));
        assert!(html.contains(">MLX post</a>"));
    }

    #[test]
    fn publish_values_round_trip() {
        let cases: &[(&str, &[&str], &str)] = &[
            ("true", &["default"], "true"),
            ("false", &[], "false"),
            ("", &[], "false"),
            ("blog", &["blog"], "blog"),
            ("[blog, work]", &["blog", "work"], "[blog, work]"),
            ("[true, \"work\"]", &["default", "work"], "[true, work]"),
            ("TRUE, blog, blog", &["default", "blog"], "[true, blog]"),
        ];
        for (raw, sites, back) in cases {
            let parsed = parse_publish_value(raw);
            assert_eq!(parsed, sites.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "{raw}");
            assert_eq!(format_publish_value(&parsed), *back);
        }
    }

    #[test]
    fn wikilinks_to_private_notes_render_as_plain_text() {
        use crate::wikilinks::{LinkResolver, NoteKey};
        let notes = vec![
            NoteKey { rel: "public-post".into(), stem: "public-post".into(), title: "Public Post".into() },
            NoteKey { rel: "drafts/secret".into(), stem: "secret".into(), title: "Secret Plan".into() },
        ];
        let targets = LinkTargets {
            resolver: LinkResolver::new(&notes),
            slugs: vec![Some("public-post-2".into()), None],
        };
        let html = render_inline_with_targets(
            "[[Public Post]], [[Secret Plan|the plan]] and [[Nowhere]].",
            Some(&targets),
        );
        assert!(html.contains(r#"<a href="./public-post-2.html""#));
        assert!(html.contains(">Public Post</a>"));
        assert!(html.contains("the plan and Nowhere."));
        assert!(!html.contains("secret"));
        // Outside a build, links keep the slug fallback.
        assert!(render_inline_with_targets("[[Secret Plan]]", None).contains(r#"href="./secret-plan.html""#));
    }

    #[test]
    fn split_frontmatter_handles_edge_cases() {
        assert_eq!(split_frontmatter("---\n---\nbody"), ("", "body"));
        assert_eq!(
            split_frontmatter("---\ntitle: A\n----\n--- text\n---\nbody"),
            ("title: A\n----\n--- text", "body")
        );
        assert_eq!(
            split_frontmatter("\u{feff}---\r\ntitle: BOM\r\n---\r\nbody"),
            ("title: BOM", "body")
        );
        assert_eq!(split_frontmatter("---\nunclosed"), ("", "---\nunclosed"));
    }

    #[test]
    fn parse_blocks_handles_malformed_image_and_mismatched_table_without_looping() {
        let blocks = parse_blocks("![note] (not an image)\n\n| A | B |\n| --- | --- | --- |\n| 1 | 2 |");
        assert_eq!(blocks.len(), 2);
        match &blocks[0] {
            Block::Paragraph { text, .. } => assert_eq!(text, "![note] (not an image)"),
            _ => panic!("expected paragraph for malformed image"),
        }
        match &blocks[1] {
            Block::Paragraph { text, .. } => assert!(text.contains("| A | B |")),
            _ => panic!("expected paragraph for mismatched table"),
        }
    }

    #[test]
    fn figure_src_is_html_escaped() {
        let blocks = vec![Block::Figure {
            caption: "cap".into(),
            src: "images/a\"onerror=\"alert(1).png".into(),
        }];
        let html = render_blocks(&blocks);
        assert!(html.contains(r#"src="../images/a&quot;onerror=&quot;alert(1).png""#));
    }
}
