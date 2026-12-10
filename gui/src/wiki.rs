//! Wiki links in the editor: the workspace's note index, `[[` completion, and the hover /
//! `K` preview card's data. Link syntax and target resolution live in `nimbus::wikilinks`, so
//! the editor and the site builder agree on which note a link points at.

use std::fs;
use std::path::{Path, PathBuf};

use nimbus::wikilinks::{LinkResolver, NoteKey, normalize_target};

use crate::document::Document;
use crate::workspace::list_all_notes;

/// Most completion rows shown at once.
pub const MAX_COMPLETIONS: usize = 8;

#[derive(Clone, Debug)]
pub struct NoteEntry {
    pub path: PathBuf,
    /// Workspace-relative path without `.md`, `/`-separated.
    pub rel: String,
    pub stem: String,
    pub title: String,
    /// Published to at least one site.
    pub published: bool,
    /// Sites it publishes to; empty means private.
    pub sites: Vec<String>,
    /// Frontmatter `date` (ISO), possibly empty.
    pub date: String,
    pub summary: String,
}

/// What a wiki link will be once published, seen from the note it sits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    /// The target shares a site with this note: a real link there.
    Live,
    /// The target is private: plain text everywhere.
    Private,
    /// The target publishes only to sites this note doesn't: plain text.
    OtherSite,
    /// No note answers to the target.
    Missing,
}

/// The note index seen from one note: its sites decide which links are live.
#[derive(Clone, Copy)]
pub struct LinkView<'a> {
    pub notes: &'a NoteIndex,
    pub sites: &'a [String],
}

impl LinkView<'_> {
    pub fn state(&self, target: &str) -> LinkState {
        self.notes.link_state(target, self.sites)
    }
}

pub struct NoteIndex {
    pub notes: Vec<NoteEntry>,
    resolver: LinkResolver,
}

impl Default for NoteIndex {
    fn default() -> Self {
        Self {
            notes: Vec::new(),
            resolver: LinkResolver::new(&[]),
        }
    }
}

impl NoteIndex {
    /// Scans `root` for notes, reading each one's title and publish flag.
    pub fn build(root: &Path) -> Self {
        let notes: Vec<NoteEntry> = list_all_notes(root)
            .into_iter()
            .map(|(rel, path)| {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                let fm = read_frontmatter(&path, &stem);
                let published = fm.is_published();
                NoteEntry {
                    path,
                    rel: rel.replace('\\', "/"),
                    stem,
                    title: fm.title,
                    published,
                    sites: fm.sites,
                    date: fm.date,
                    summary: fm.summary,
                }
            })
            .collect();
        let keys: Vec<NoteKey> = notes
            .iter()
            .map(|n| NoteKey {
                rel: n.rel.clone(),
                stem: n.stem.clone(),
                title: n.title.clone(),
            })
            .collect();
        Self {
            resolver: LinkResolver::new(&keys),
            notes,
        }
    }

    pub fn resolve(&self, target: &str) -> Option<&NoteEntry> {
        self.resolver.resolve(target).and_then(|i| self.notes.get(i))
    }

    /// How a link to `target` publishes from a note on `from_sites`. From a private note
    /// (no sites), any published target counts as live: the link matters once it publishes.
    pub fn link_state(&self, target: &str, from_sites: &[String]) -> LinkState {
        match self.resolve(target) {
            None => LinkState::Missing,
            Some(n) if n.sites.is_empty() => LinkState::Private,
            Some(n) if from_sites.is_empty() || n.sites.iter().any(|s| from_sites.contains(s)) => {
                LinkState::Live
            }
            Some(_) => LinkState::OtherSite,
        }
    }

    /// Notes matching a partly typed `[[query`, best first: name prefix, then substring of
    /// name, title or path, then the query's letters in order. `exclude` (the open note) is
    /// left out.
    pub fn complete(&self, query: &str, exclude: Option<&Path>) -> Vec<&NoteEntry> {
        let q = normalize_target(query);
        let mut scored: Vec<(u8, &NoteEntry)> = self
            .notes
            .iter()
            .filter(|n| exclude != Some(n.path.as_path()))
            .filter_map(|n| match_score(n, &q).map(|s| (s, n)))
            .collect();
        scored.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.stem.len().cmp(&b.1.stem.len()))
                .then_with(|| a.1.rel.to_lowercase().cmp(&b.1.rel.to_lowercase()))
        });
        scored
            .into_iter()
            .take(MAX_COMPLETIONS)
            .map(|(_, n)| n)
            .collect()
    }

    /// Every note for the home page: newest date first, then by title.
    pub fn by_date(&self) -> Vec<&NoteEntry> {
        let mut notes: Vec<&NoteEntry> = self.notes.iter().collect();
        notes.sort_by(|a, b| {
            b.date
                .cmp(&a.date)
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        notes
    }

    /// What to write between the brackets for `note`: its file name when that alone reaches
    /// it, else its workspace-relative path.
    pub fn link_text(&self, note: &NoteEntry) -> String {
        match self.resolve(&note.stem) {
            Some(hit) if hit.path == note.path => note.stem.clone(),
            _ => note.rel.clone(),
        }
    }
}

fn match_score(n: &NoteEntry, q: &str) -> Option<u8> {
    if q.is_empty() {
        return Some(3);
    }
    let stem = n.stem.to_lowercase();
    let title = n.title.to_lowercase();
    let rel = n.rel.to_lowercase();
    if stem.starts_with(q) || title.starts_with(q) {
        Some(0)
    } else if stem.contains(q) || title.contains(q) {
        Some(1)
    } else if rel.contains(q) {
        Some(2)
    } else if is_subsequence(q, &title) || is_subsequence(q, &rel) {
        Some(4)
    } else {
        None
    }
}

fn is_subsequence(needle: &str, hay: &str) -> bool {
    let mut it = hay.chars();
    needle.chars().filter(|c| !c.is_whitespace()).all(|c| it.any(|h| h == c))
}

fn read_frontmatter(path: &Path, stem: &str) -> crate::document::Frontmatter {
    let raw = fs::read_to_string(path).unwrap_or_default();
    Document::parse(&raw, stem).frontmatter
}

/// An open `[[` completion: the query starts at byte `start` of the field's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub start: usize,
    pub query: String,
    pub selected: usize,
}

/// Where a preview card sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PreviewAnchor {
    /// Beside a hovered link's line box, in window points.
    Rect([f32; 4]),
    /// Beside the focused field's caret (vim `K`).
    Caret,
}

/// A note preview card's contents, read once when it opens.
#[derive(Clone, Debug)]
pub struct Preview {
    /// The link target as written, which also keys the hovered link.
    pub target: String,
    pub anchor: PreviewAnchor,
    pub note: Option<PreviewNote>,
}

#[derive(Clone, Debug)]
pub struct PreviewNote {
    pub title: String,
    pub date: String,
    pub sites: Vec<String>,
    /// The first blocks of the body, raw Markdown.
    pub blocks: Vec<String>,
}

/// Most body blocks a preview card shows.
const PREVIEW_BLOCKS: usize = 6;

impl Preview {
    pub fn load(index: &NoteIndex, target: &str, anchor: PreviewAnchor) -> Self {
        let note = index.resolve(target).map(|entry| {
            let doc = fs::read_to_string(&entry.path)
                .map(|raw| Document::parse(&raw, &entry.stem))
                .ok();
            let (title, date, sites, blocks) = match doc {
                Some(d) => {
                    let blocks: Vec<String> = d
                        .blocks
                        .into_iter()
                        .filter(|b| !b.trim().is_empty())
                        .take(PREVIEW_BLOCKS)
                        .collect();
                    (d.frontmatter.title, d.frontmatter.date, d.frontmatter.sites, blocks)
                }
                None => (entry.title.clone(), String::new(), entry.sites.clone(), Vec::new()),
            };
            PreviewNote {
                title,
                date,
                sites,
                blocks,
            }
        });
        Self {
            target: target.to_string(),
            anchor,
            note,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(rel: &str, title: &str) -> NoteEntry {
        let stem = rel.rsplit('/').next().unwrap().to_string();
        NoteEntry {
            path: PathBuf::from(format!("/ws/{rel}.md")),
            rel: rel.into(),
            stem,
            title: title.into(),
            published: false,
            sites: Vec::new(),
            date: String::new(),
            summary: String::new(),
        }
    }

    fn index(notes: Vec<NoteEntry>) -> NoteIndex {
        let keys: Vec<NoteKey> = notes
            .iter()
            .map(|n| NoteKey { rel: n.rel.clone(), stem: n.stem.clone(), title: n.title.clone() })
            .collect();
        NoteIndex { resolver: LinkResolver::new(&keys), notes }
    }

    #[test]
    fn completion_ranks_prefix_first_and_excludes_open_note() {
        let idx = index(vec![
            entry("ideas/attention", "Attention in MLX"),
            entry("mlx-notes", "MLX notes"),
            entry("journal", "Journal"),
        ]);
        let hits = idx.complete("mlx", None);
        assert_eq!(hits[0].stem, "mlx-notes");
        assert_eq!(hits[1].stem, "attention");
        let hits = idx.complete("", Some(Path::new("/ws/journal.md")));
        assert!(hits.iter().all(|n| n.stem != "journal"));
    }

    #[test]
    fn link_state_follows_shared_sites() {
        let mut blog = entry("blog", "Blog");
        blog.sites = vec!["default".into()];
        let mut work = entry("work", "Work");
        work.sites = vec!["work".into()];
        let idx = index(vec![blog, work, entry("secret", "Secret")]);
        let from_blog = vec!["default".to_string()];
        assert_eq!(idx.link_state("Blog", &from_blog), LinkState::Live);
        assert_eq!(idx.link_state("Work", &from_blog), LinkState::OtherSite);
        assert_eq!(idx.link_state("Secret", &from_blog), LinkState::Private);
        assert_eq!(idx.link_state("Nope", &from_blog), LinkState::Missing);
        assert_eq!(idx.link_state("Work", &[]), LinkState::Live);
    }

    #[test]
    fn link_text_uses_path_when_name_is_ambiguous() {
        let idx = index(vec![entry("a/plan", "Plan A"), entry("b/plan", "Plan B")]);
        assert_eq!(idx.link_text(&idx.notes[0]), "plan");
        assert_eq!(idx.link_text(&idx.notes[1]), "b/plan");
    }
}
