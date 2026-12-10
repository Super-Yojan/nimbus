//! Wiki links (`[[Target]]`, `[[Target|Label]]`, `[[Target#Heading]]`): finding them in text
//! and resolving their targets to notes. Shared by the site builder and the desktop app so both
//! agree on which note a link points at.

use std::collections::HashMap;
use std::ops::Range;

use crate::markdown::slugify;

/// One `[[...]]` occurrence in a piece of text. All ranges are byte offsets into that text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WikiLink {
    /// The whole link, brackets included.
    pub range: Range<usize>,
    /// The target part (before `|` and `#`), trimmed.
    pub target: String,
    /// What a reader sees: the label after `|`, else the raw target.
    pub label: String,
}

/// Finds every well-formed wiki link in `text`. A link stays on one line and its inner text
/// holds no `[` or `]`, so sidenote syntax such as `==term==[[right] [note]]` is never a link.
pub fn find_wikilinks(text: &str) -> Vec<WikiLink> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'[' && bytes[i + 1] == b'[' {
            let inner_start = i + 2;
            let mut j = inner_start;
            let mut ok = false;
            while j < bytes.len() {
                match bytes[j] {
                    b'\n' | b'[' => break,
                    b']' => {
                        ok = j + 1 < bytes.len() && bytes[j + 1] == b']';
                        break;
                    }
                    _ => j += 1,
                }
            }
            if ok {
                let inner = &text[inner_start..j];
                if let Some(link) = parse_inner(inner, i..j + 2) {
                    out.push(link);
                    i = j + 2;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

fn parse_inner(inner: &str, range: Range<usize>) -> Option<WikiLink> {
    let (target_part, label) = match inner.split_once('|') {
        Some((t, l)) => (t, Some(l.trim())),
        None => (inner, None),
    };
    let target = target_part.split('#').next().unwrap_or("").trim();
    if target.is_empty() {
        return None;
    }
    let label = match label {
        Some(l) if !l.is_empty() => l.to_string(),
        _ => target_part.trim().to_string(),
    };
    Some(WikiLink {
        range,
        target: target.to_string(),
        label,
    })
}

/// The wiki link whose brackets contain byte `pos`, if any.
pub fn wikilink_at(text: &str, pos: usize) -> Option<WikiLink> {
    find_wikilinks(text)
        .into_iter()
        .find(|l| pos >= l.range.start && pos < l.range.end)
}

/// An unfinished `[[query` that ends at byte `caret`: the byte where the query starts and the
/// query typed so far. `None` once the link is closed, spans lines, or holds brackets.
pub fn open_wikilink_query(text: &str, caret: usize) -> Option<(usize, String)> {
    if caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    let before = &text[..caret];
    let line_start = before.rfind('\n').map_or(0, |n| n + 1);
    let line = &before[line_start..];
    let open = line.rfind("[[")?;
    let query = &line[open + 2..];
    if query.contains(']') || query.contains('[') || query.contains('|') {
        return None;
    }
    Some((line_start + open + 2, query.to_string()))
}

/// The canonical lookup form of a link target or note name: lowercase, `/` separators, no
/// `.md` extension, no leading `./`, surrounding space trimmed.
pub fn normalize_target(s: &str) -> String {
    let s = s.trim().replace('\\', "/");
    let s = s.trim_start_matches("./");
    let s = s.strip_suffix(".md").unwrap_or(s);
    s.trim().to_lowercase()
}

/// What a link resolver knows about one note.
#[derive(Clone, Debug)]
pub struct NoteKey {
    /// Path relative to the workspace, without `.md`, `/`-separated.
    pub rel: String,
    /// File name without `.md`.
    pub stem: String,
    pub title: String,
}

impl NoteKey {
    /// The lookup keys this note answers to, best first: its relative path, file name, title
    /// and the slug of its file name.
    pub fn keys(&self) -> [String; 4] {
        [
            normalize_target(&self.rel),
            normalize_target(&self.stem),
            normalize_target(&self.title),
            slugify(&self.stem),
        ]
    }
}

/// Maps link targets to note indices. Earlier keys win: a relative path beats a file name,
/// which beats a title, so `[[notes/Plan]]` and `[[Plan]]` both reach `notes/Plan.md`.
pub struct LinkResolver {
    by_key: HashMap<String, usize>,
}

impl LinkResolver {
    pub fn new(notes: &[NoteKey]) -> Self {
        let mut by_key = HashMap::new();
        for rank in 0..4 {
            for (idx, note) in notes.iter().enumerate() {
                let key = note.keys()[rank].clone();
                if !key.is_empty() {
                    by_key.entry(key).or_insert(idx);
                }
            }
        }
        Self { by_key }
    }

    /// The index of the note `target` names, if any.
    pub fn resolve(&self, target: &str) -> Option<usize> {
        let norm = normalize_target(target);
        self.by_key
            .get(&norm)
            .or_else(|| self.by_key.get(&slugify(&norm)))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_links_and_skips_sidenotes() {
        let text = "See [[Second Note]], ==x==[[right] [a note]] and [[Plan#Goals|the plan]].";
        let links = find_wikilinks(text);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].target, "Second Note");
        assert_eq!(links[0].label, "Second Note");
        assert_eq!(&text[links[0].range.clone()], "[[Second Note]]");
        assert_eq!(links[1].target, "Plan");
        assert_eq!(links[1].label, "the plan");
    }

    #[test]
    fn open_query_detection() {
        let text = "intro [[Sec";
        assert_eq!(open_wikilink_query(text, text.len()), Some((8, "Sec".to_string())));
        assert_eq!(open_wikilink_query("done [[A]] x", 12), None);
        assert_eq!(open_wikilink_query("[[a\nb", 5), None);
        assert_eq!(open_wikilink_query("[[", 2), Some((2, String::new())));
    }

    #[test]
    fn resolves_by_path_stem_title_and_slug() {
        let notes = vec![
            NoteKey { rel: "notes/Plan".into(), stem: "Plan".into(), title: "Quarter plan".into() },
            NoteKey { rel: "second-note".into(), stem: "second-note".into(), title: "Second".into() },
        ];
        let r = LinkResolver::new(&notes);
        assert_eq!(r.resolve("notes/plan"), Some(0));
        assert_eq!(r.resolve("Plan"), Some(0));
        assert_eq!(r.resolve("Quarter Plan"), Some(0));
        assert_eq!(r.resolve("Second Note"), Some(1));
        assert_eq!(r.resolve("missing"), None);
    }
}
