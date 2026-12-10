//! The editor's wiki-link behaviour: `[[` completion, following a link, and opening and
//! closing the preview card. State lives on `EditorState`; the card itself is drawn by
//! `wiki_popup`.

use std::path::PathBuf;

use nimbus::wikilinks::{WikiLink, open_wikilink_query, wikilink_at};
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::components::editor::{EditorState, EditorStyle};
use crate::wiki::{Completion, NoteEntry, NoteIndex, Preview, PreviewAnchor};
use crate::workspace::create_note_for_link;

/// What a key did to the wiki-link UI.
pub enum WikiKey {
    /// Not ours: let the editor and vim have it.
    Pass,
    /// Consumed.
    Handled,
    /// Consumed: follow the link to this note.
    Open(PathBuf),
    /// Consumed, but following the link failed: say why.
    Failed(String),
}

impl EditorState {
    /// Re-reads every note's name, title and publish flag for link resolution and completion.
    pub fn refresh_notes(&mut self) {
        self.notes = match &self.workspace_root {
            Some(root) => NoteIndex::build(root),
            None => NoteIndex::default(),
        };
        let cfg = self
            .workspace_root
            .as_deref()
            .and_then(|root| nimbus::config::SiteConfig::load(root).ok());
        self.site_author = cfg.as_ref().map(|c| c.author.clone()).unwrap_or_default();
        self.site_names = cfg
            .as_ref()
            .map(|c| c.sites.iter().map(|t| t.name.clone()).collect())
            .unwrap_or_default();
        self.site_titles = cfg
            .as_ref()
            .map(|c| c.targets().into_iter().map(|t| (t.name, t.title)).collect())
            .unwrap_or_default();
    }

    /// The field being typed in, if any.
    pub fn active_edit(&self) -> Option<&TextEdit> {
        self.doc.as_ref()?;
        match self.style {
            EditorStyle::Continuous => Some(&self.body_edit),
            EditorStyle::Blocks => self.editing_block.map(|_| &self.block_edit),
        }
    }

    fn active_edit_mut(&mut self) -> Option<&mut TextEdit> {
        self.doc.as_ref()?;
        match self.style {
            EditorStyle::Continuous => Some(&mut self.body_edit),
            EditorStyle::Blocks => self.editing_block.map(|_| &mut self.block_edit),
        }
    }

    /// The key `Cx::caret` knows the active field by.
    pub fn active_field_key(&self) -> Option<String> {
        self.active_edit()?;
        match self.style {
            EditorStyle::Continuous => Some("continuous-editor".to_string()),
            EditorStyle::Blocks => self.editing_block.map(|i| format!("block-edit-{i}")),
        }
    }

    /// Whether `tx`'s focus is in the field being typed in.
    pub fn field_focused(&self, tx: &Tx) -> bool {
        self.active_field_key()
            .is_some_and(|key| tx.focus_within(&key))
    }

    /// Opens, updates or closes `[[` completion from the text just before the caret. Only
    /// while typing: never in vim's normal or visual modes, nor with a selection.
    pub fn refresh_completion(&mut self) {
        let typing = !self.vim_enabled || self.vim.is_insert();
        let next = self
            .active_edit()
            .filter(|e| typing && e.anchor == e.focus)
            .and_then(|e| open_wikilink_query(&e.text, e.focus))
            .map(|(start, query)| {
                let selected = match &self.completion {
                    Some(c) if c.start == start && c.query == query => c.selected,
                    _ => 0,
                };
                Completion { start, query, selected }
            });
        self.completion = next;
    }

    pub fn completion_matches(&self) -> Vec<&NoteEntry> {
        match &self.completion {
            Some(c) => self.notes.complete(&c.query, self.path.as_deref()),
            None => Vec::new(),
        }
    }

    fn move_completion(&mut self, delta: isize) {
        let n = self.completion_matches().len();
        if let Some(c) = &mut self.completion {
            if n > 0 {
                c.selected = (c.selected as isize + delta).rem_euclid(n as isize) as usize;
            }
        }
    }

    /// Writes the chosen note between the brackets and closes them: `[[Sec` becomes
    /// `[[Second Note]]`, with the caret after the brackets.
    pub fn accept_completion(&mut self, choice: Option<usize>) -> bool {
        let Some(c) = self.completion.clone() else {
            return false;
        };
        let matches = self.completion_matches();
        let Some(note) = matches.get(choice.unwrap_or(c.selected)).copied() else {
            return false;
        };
        let link = self.notes.link_text(note);
        let Some(edit) = self.active_edit_mut() else {
            return false;
        };
        let caret = edit.focus.min(edit.text.len());
        if c.start > caret {
            return false;
        }
        let mut end = caret;
        // Swallow brackets a previous keystroke already closed.
        if edit.text[caret..].starts_with("]]") {
            end += 2;
        }
        let insert = format!("{link}]]");
        edit.text.replace_range(c.start..end, &insert);
        let pos = c.start + insert.len();
        edit.anchor = pos;
        edit.focus = pos;
        let text = edit.text.clone();

        self.completion = None;
        match self.style {
            EditorStyle::Continuous => self.sync_doc_from_body(),
            EditorStyle::Blocks => self.sync_active_block(),
        }
        if self.vim_enabled {
            self.vim.load_text(&text, pos);
        }
        self.save_if_dirty();
        true
    }

    /// The wiki link under the caret (vim's cursor cell in normal mode).
    pub fn link_under_cursor(&self) -> Option<WikiLink> {
        let edit = self.active_edit()?;
        wikilink_at(&edit.text, edit.anchor.min(edit.focus))
    }

    pub fn note_for_target(&self, target: &str) -> Option<PathBuf> {
        self.notes.resolve(target).map(|n| n.path.clone())
    }

    /// The note `target` names, creating it (titled `target`) when none exists yet.
    pub fn note_for_target_or_create(&mut self, target: &str) -> Result<PathBuf, String> {
        if let Some(path) = self.note_for_target(target) {
            return Ok(path);
        }
        let root = self
            .workspace_root
            .clone()
            .ok_or("No workspace open")?;
        let from_dir = self
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| root.clone());
        self.commit_and_save();
        let path = create_note_for_link(&root, &from_dir, target)?;
        self.refresh_notes();
        Ok(path)
    }

    /// The mouse entered a link (`Some`) or left every link (`None`). A caret-anchored card
    /// opened with `K` stays put.
    pub fn hover_link(&mut self, target: Option<&str>, rect: Option<[f32; 4]>) {
        match (target, rect) {
            (Some(target), Some(rect)) => {
                let same = self
                    .preview
                    .as_ref()
                    .is_some_and(|p| p.target == target && p.anchor == PreviewAnchor::Rect(rect));
                if !same {
                    self.preview = Some(Preview::load(&self.notes, target, PreviewAnchor::Rect(rect)));
                }
            }
            _ => {
                if self
                    .preview
                    .as_ref()
                    .is_some_and(|p| matches!(p.anchor, PreviewAnchor::Rect(_)))
                {
                    self.preview = None;
                }
            }
        }
    }

    /// Wiki-link keys, heard before the focused field: completion's Tab, Enter, arrows and
    /// Escape; the preview's Escape; and vim normal mode's `K` (preview) and Enter (follow).
    pub fn handle_wiki_key(&mut self, ev: &KeyEvent, tx: &Tx) -> WikiKey {
        if ev.mods.cmd || !self.field_focused(tx) {
            return WikiKey::Pass;
        }

        if self.completion.is_some() && !self.completion_matches().is_empty() {
            let ctrl_char = |c: &str, raw: &str| {
                ev.mods.ctrl && matches!(&ev.key, Key::Text(s) if s == c || s == raw)
            };
            match &ev.key {
                Key::Tab | Key::Enter => {
                    self.accept_completion(None);
                    return WikiKey::Handled;
                }
                Key::Down => {
                    self.move_completion(1);
                    return WikiKey::Handled;
                }
                Key::Up => {
                    self.move_completion(-1);
                    return WikiKey::Handled;
                }
                Key::Escape => {
                    self.completion = None;
                    return WikiKey::Handled;
                }
                _ if ctrl_char("n", "\u{0e}") => {
                    self.move_completion(1);
                    return WikiKey::Handled;
                }
                _ if ctrl_char("p", "\u{10}") => {
                    self.move_completion(-1);
                    return WikiKey::Handled;
                }
                _ => {}
            }
        }

        if self.preview.is_some() {
            let caret_card = self
                .preview
                .as_ref()
                .is_some_and(|p| p.anchor == PreviewAnchor::Caret);
            if ev.key == Key::Escape {
                self.preview = None;
                return WikiKey::Handled;
            }
            // Any other key dismisses a K card and then does its usual job.
            if caret_card {
                self.preview = None;
            }
        }

        let vim_normal = self.vim_enabled && self.vim.is_normal();
        if vim_normal && !ev.mods.ctrl && !ev.mods.alt {
            let is_k = matches!(&ev.key, Key::Text(s) if s == "K");
            if is_k {
                if let Some(link) = self.link_under_cursor() {
                    self.preview =
                        Some(Preview::load(&self.notes, &link.target, PreviewAnchor::Caret));
                    return WikiKey::Handled;
                }
            }
            if ev.key == Key::Enter && !ev.mods.shift {
                if let Some(link) = self.link_under_cursor() {
                    return match self.note_for_target_or_create(&link.target) {
                        Ok(path) => WikiKey::Open(path),
                        Err(err) => WikiKey::Failed(format!("Could not create note: {err}")),
                    };
                }
            }
        }
        WikiKey::Pass
    }
}
