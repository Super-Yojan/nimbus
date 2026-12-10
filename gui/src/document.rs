use std::path::{Path, PathBuf};

use rune::Span;

use crate::theme;
use crate::workspace::NIMBUS_DIR;

#[derive(Clone, Debug)]
pub struct Frontmatter {
    pub title: String,
    pub date: String,
    /// Sites this note publishes to (`publish:`); empty means private.
    pub sites: Vec<String>,
    pub summary: String,
    pub extra: Vec<(String, String)>,
}

impl Frontmatter {
    pub fn is_published(&self) -> bool {
        !self.sites.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct Document {
    pub frontmatter: Frontmatter,
    pub blocks: Vec<String>,
}

impl Document {
    pub fn parse(raw: &str, fallback_title: &str) -> Self {
        let (fm_str, body) = split_frontmatter(raw);
        let mut title = String::new();
        let mut date = String::new();
        let mut sites = Vec::new();
        let mut summary = String::new();
        let mut extra = Vec::new();

        for line in fm_str.lines() {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                match key {
                    "title" => title = val,
                    "date" => date = val,
                    "publish" => sites = nimbus::markdown::parse_publish_value(&val),
                    "summary" => summary = val,
                    "" => {}
                    other => extra.push((other.to_string(), val)),
                }
            }
        }

        if title.is_empty() {
            title = fallback_title.to_string();
        }

        let mut blocks = split_raw_blocks(body);
        if blocks.is_empty() {
            blocks.push(String::new());
        }

        Self {
            frontmatter: Frontmatter {
                title,
                date,
                sites,
                summary,
                extra,
            },
            blocks,
        }
    }

    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("---\n");
        out.push_str(&format!("title: {}\n", self.frontmatter.title.trim()));
        if !self.frontmatter.date.trim().is_empty() {
            out.push_str(&format!("date: {}\n", self.frontmatter.date.trim()));
        }
        out.push_str(&format!(
            "publish: {}\n",
            nimbus::markdown::format_publish_value(&self.frontmatter.sites)
        ));
        if !self.frontmatter.summary.trim().is_empty() {
            out.push_str(&format!("summary: {}\n", self.frontmatter.summary.trim()));
        }
        for (k, v) in &self.frontmatter.extra {
            out.push_str(&format!("{k}: {v}\n"));
        }
        out.push_str("---\n\n");

        let body = self
            .blocks
            .iter()
            .map(|b| b.trim_end())
            .filter(|b| !b.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        out.push_str(&body);
        if !body.is_empty() {
            out.push('\n');
        }
        out
    }
}

fn split_frontmatter(raw: &str) -> (&str, &str) {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let Some(rest) = trimmed.strip_prefix("---") else {
        return ("", trimmed);
    };
    let Some(rest) = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))
    else {
        return ("", trimmed);
    };
    if let Some(end) = rest.find("\n---") {
        let fm = &rest[..end];
        let after = &rest[end + 4..];
        let body = after
            .strip_prefix("\r\n")
            .or_else(|| after.strip_prefix('\n'))
            .unwrap_or(after);
        (fm, body)
    } else {
        ("", trimmed)
    }
}

fn split_raw_blocks(body: &str) -> Vec<String> {
    let lines: Vec<&str> = body.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if trimmed.starts_with("```") {
            let mut buf = vec![lines[i]];
            i += 1;
            while i < lines.len() {
                buf.push(lines[i]);
                let end = lines[i].trim().starts_with("```");
                i += 1;
                if end {
                    break;
                }
            }
            blocks.push(buf.join("\n"));
            continue;
        }

        if let Some(after) = trimmed.strip_prefix("$$") {
            if after.trim().ends_with("$$") && after.trim().len() >= 2 {
                blocks.push(lines[i].to_string());
                i += 1;
                continue;
            }
            let mut buf = vec![lines[i]];
            i += 1;
            while i < lines.len() {
                buf.push(lines[i]);
                let end = lines[i].trim().ends_with("$$");
                i += 1;
                if end {
                    break;
                }
            }
            blocks.push(buf.join("\n"));
            continue;
        }

        if i + 1 < lines.len()
            && trimmed.contains('|')
            && nimbus::markdown::is_table_separator(lines[i + 1])
        {
            let mut buf = vec![lines[i], lines[i + 1]];
            i += 2;
            while i < lines.len() {
                let t = lines[i].trim();
                if t.is_empty() || !t.contains('|') {
                    break;
                }
                buf.push(lines[i]);
                i += 1;
            }
            blocks.push(buf.join("\n"));
            continue;
        }

        if trimmed.starts_with('#')
            || trimmed.starts_with('>')
            || (trimmed.starts_with("![") && trimmed.ends_with(')'))
        {
            blocks.push(lines[i].to_string());
            i += 1;
            continue;
        }

        if is_ordered(trimmed) || is_unordered(trimmed) {
            let ordered = is_ordered(trimmed);
            let mut buf = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim();
                if (ordered && is_ordered(t)) || (!ordered && is_unordered(t)) {
                    buf.push(lines[i]);
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(buf.join("\n"));
            continue;
        }

        let mut buf = Vec::new();
        while i < lines.len() {
            let t = lines[i].trim();
            if t.is_empty()
                || t.starts_with("```")
                || t.starts_with("$$")
                || t.starts_with('#')
                || t.starts_with('>')
                || is_ordered(t)
                || is_unordered(t)
                || (t.starts_with("![") && t.ends_with(')'))
                || (i + 1 < lines.len()
                    && t.contains('|')
                    && nimbus::markdown::is_table_separator(lines[i + 1]))
            {
                break;
            }
            buf.push(lines[i]);
            i += 1;
        }
        blocks.push(buf.join("\n"));
    }

    blocks
}

/// A wiki link inside rendered inline text: `range` covers its label in the cleaned text.
#[derive(Clone, Debug)]
pub struct InlineLink {
    pub range: std::ops::Range<usize>,
    pub target: String,
}

/// Inline Markdown cleaned for display, with what to paint and attach over it.
pub struct InlineText {
    pub text: String,
    pub spans: Vec<Span>,
    pub math: Vec<InlineMath>,
    pub links: Vec<InlineLink>,
}

pub struct InlineMath {
    pub at: usize,
    pub latex: String,
}

pub enum ParsedBlock {
    Heading {
        level: usize,
        text: String,
    },
    Paragraph {
        text: String,
        spans: Vec<Span>,
        inline_math: Vec<InlineMath>,
        links: Vec<InlineLink>,
        left_notes: Vec<String>,
        right_notes: Vec<String>,
    },
    Figure {
        caption: String,
        src: String,
    },
    List {
        ordered: bool,
        items: Vec<InlineText>,
        left_notes: Vec<String>,
        right_notes: Vec<String>,
    },
    Code {
        lang: String,
        content: String,
    },
    Math(String),
    Table {
        headers: Vec<String>,
        alignments: Vec<nimbus::markdown::TableAlign>,
        rows: Vec<Vec<String>>,
    },
    Note(String),
    Empty,
}

pub fn parse_block(raw: &str) -> ParsedBlock {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ParsedBlock::Empty;
    }

    if let Some(after_fence) = trimmed.strip_prefix("```") {
        let mut lines = after_fence.lines();
        let lang = lines.next().unwrap_or("").trim().to_string();
        let mut body_lines: Vec<&str> = lines.collect();
        if body_lines
            .last()
            .is_some_and(|l| l.trim().starts_with("```"))
        {
            body_lines.pop();
        }
        return ParsedBlock::Code {
            lang,
            content: body_lines.join("\n"),
        };
    }

    if let Some(after) = trimmed.strip_prefix("$$") {
        let inner = after
            .strip_suffix("$$")
            .unwrap_or(after)
            .trim()
            .to_string();
        return ParsedBlock::Math(inner);
    }

    let raw_lines: Vec<&str> = trimmed.lines().collect();
    if let Some((headers, alignments, rows)) = nimbus::markdown::parse_table_lines(&raw_lines) {
        return ParsedBlock::Table {
            headers,
            alignments,
            rows,
        };
    }

    if trimmed.starts_with('#') {
        let level = trimmed.chars().take_while(|&c| c == '#').count().min(6);
        let text = trimmed[level..].trim().to_string();
        return ParsedBlock::Heading { level, text };
    }

    if trimmed.starts_with("![") && trimmed.ends_with(')') {
        if let Some((cap, src)) = trimmed
            .strip_prefix("![")
            .and_then(|r| r.strip_suffix(')'))
            .and_then(|r| r.split_once("]("))
        {
            return ParsedBlock::Figure {
                caption: cap.trim().to_string(),
                src: src.trim().to_string(),
            };
        }
    }

    if trimmed.starts_with('>') {
        let clean = trimmed
            .lines()
            .map(|l| l.trim().trim_start_matches('>').trim())
            .collect::<Vec<_>>()
            .join(" ");
        let clean = clean.trim_start_matches("[note]").trim().to_string();
        return ParsedBlock::Note(clean);
    }

    let lines: Vec<&str> = trimmed.lines().map(str::trim).collect();
    if !lines.is_empty() && lines.iter().all(|l| is_ordered(l)) {
        let mut items = Vec::new();
        let mut left = Vec::new();
        let mut right = Vec::new();
        for l in lines {
            let item_raw = l.split_once(". ").map(|(_, r)| r).unwrap_or("");
            items.push(parse_inline_highlights(item_raw, &mut left, &mut right));
        }
        return ParsedBlock::List {
            ordered: true,
            items,
            left_notes: left,
            right_notes: right,
        };
    }

    if !lines.is_empty() && lines.iter().all(|l| is_unordered(l)) {
        let mut items = Vec::new();
        let mut left = Vec::new();
        let mut right = Vec::new();
        for l in lines {
            let item_raw = l
                .strip_prefix("- ")
                .or_else(|| l.strip_prefix("* "))
                .unwrap_or(l);
            items.push(parse_inline_highlights(item_raw, &mut left, &mut right));
        }
        return ParsedBlock::List {
            ordered: false,
            items,
            left_notes: left,
            right_notes: right,
        };
    }

    let joined = lines.join(" ");
    let mut left = Vec::new();
    let mut right = Vec::new();
    let inline = parse_inline_highlights(&joined, &mut left, &mut right);
    ParsedBlock::Paragraph {
        text: inline.text,
        spans: inline.spans,
        inline_math: inline.math,
        links: inline.links,
        left_notes: left,
        right_notes: right,
    }
}

pub fn resolve_image_path(src: &str, note_path: &Path, workspace_root: &Path) -> Option<PathBuf> {
    let clean = src.trim().trim_start_matches("./");
    if clean.is_empty() {
        return None;
    }

    if let Some(note_dir) = note_path.parent() {
        let rel = note_dir.join(clean);
        if rel.is_file() {
            return Some(rel);
        }
    }

    let in_root = workspace_root.join(clean);
    if in_root.is_file() {
        return Some(in_root);
    }

    let nimbus_images = workspace_root.join(NIMBUS_DIR).join("images");
    let direct = nimbus_images.join(clean);
    if direct.is_file() {
        return Some(direct);
    }

    if let Some(fname) = Path::new(clean).file_name() {
        let by_name = nimbus_images.join(fname);
        if by_name.is_file() {
            return Some(by_name);
        }
    }

    None
}

fn is_ordered(s: &str) -> bool {
    s.split_once(". ")
        .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

fn is_unordered(s: &str) -> bool {
    s.starts_with("- ") || s.starts_with("* ")
}

fn parse_inline_highlights(
    input: &str,
    left_notes: &mut Vec<String>,
    right_notes: &mut Vec<String>,
) -> InlineText {
    let mut out = String::new();
    let mut spans = Vec::new();
    let mut inline_math = Vec::new();
    let mut links = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if i + 1 < bytes.len() && &input[i..i + 2] == "==" {
            if let Some(rel_end) = input[i + 2..].find("==") {
                let term = &input[i + 2..i + 2 + rel_end];
                let start = out.len();
                out.push_str(term);
                let end = out.len();
                spans.push(
                    Span::new(start, end)
                        .color(theme::ACCENT)
                        .underline(theme::ACCENT_LINE),
                );
                i = i + 2 + rel_end + 2;

                if input[i..].starts_with("[[") {
                    if let Some(close) = input[i + 2..].find("]]") {
                        let inner = &input[i + 2..i + 2 + close];
                        if let Some((side, rest)) = inner.split_once(']') {
                            let note = rest.trim().trim_start_matches('[').trim();
                            if side.trim().eq_ignore_ascii_case("left") {
                                left_notes.push(note.to_string());
                            } else {
                                right_notes.push(note.to_string());
                            }
                        }
                        i = i + 2 + close + 2;
                    }
                }
                continue;
            }
        }
        if bytes[i] == b'$' && (i + 1 >= bytes.len() || bytes[i + 1] != b'$') {
            if let Some(end) = find_inline_math_end_bytes(input, i + 1) {
                let raw_math = &input[i + 1..end];
                if crate::math_svg::render_latex_svg(raw_math, false).is_some() {
                    inline_math.push(InlineMath {
                        at: out.len(),
                        latex: raw_math.to_string(),
                    });
                } else {
                    let pretty = nimbus::math::latex_to_unicode(raw_math);
                    let start = out.len();
                    out.push_str(&pretty);
                    let end_out = out.len();
                    spans.push(Span::new(start, end_out).color(theme::TOK_FN).italic());
                }
                i = end + 1;
                continue;
            }
        }
        if input[i..].starts_with("[[") {
            if let Some(link) = wikilink_prefix(&input[i..]) {
                let start = out.len();
                out.push_str(&link.label);
                links.push(InlineLink {
                    range: start..out.len(),
                    target: link.target,
                });
                i += link.range.end;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    InlineText {
        text: out,
        spans,
        math: inline_math,
        links,
    }
}

/// The wiki link `s` starts with, if it starts with one.
fn wikilink_prefix(s: &str) -> Option<nimbus::wikilinks::WikiLink> {
    let close = s.find("]]")?;
    let candidate = &s[..close + 2];
    nimbus::wikilinks::find_wikilinks(candidate)
        .into_iter()
        .next()
        .filter(|l| l.range.start == 0 && l.range.end == candidate.len())
}

fn find_inline_math_end_bytes(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    if start >= bytes.len() || bytes[start].is_ascii_whitespace() {
        return None;
    }
    let mut idx = start;
    while idx < bytes.len() {
        if bytes[idx] == b'\\' {
            idx += 2;
            continue;
        }
        if bytes[idx] == b'$' {
            if idx > start && !bytes[idx - 1].is_ascii_whitespace() {
                return Some(idx);
            }
            return None;
        }
        idx += 1;
    }
    None
}
