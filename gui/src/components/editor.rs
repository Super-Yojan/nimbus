use std::fs;
use std::path::{Path, PathBuf};

use rune::{
    Align, CaretStyle, ClipboardContent, El, ImageCache, InlineAlign, InlineBox, Key, KeyEvent, Link,
    LinkPaint,
    ScrollSpec, Span, SurfaceFit, TextEdit, TextStyle, Tx, col, el, row, spacer, text, text_input,
};

use crate::devicons;
use crate::document::{
    Document, InlineLink, InlineMath, ParsedBlock, parse_block, resolve_image_path,
};
use crate::math_svg;
use crate::theme;
use crate::vim::VimEngine;
use crate::wiki::{Completion, LinkState, LinkView, NoteIndex, Preview};
use crate::workspace::{
    import_image_file, is_image_file, load_continuous_mode, load_vim_mode, rename_note_for_title,
    save_continuous_mode, save_pasted_png, save_vim_mode,
};

#[derive(Clone, PartialEq, Eq)]
pub enum EditorCommand {
    OpenPalette,
    OpenFileSearch,
    ToggleSidebar,
    OpenNote(PathBuf),
    Notify(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditorStyle {
    Blocks,
    Continuous,
}

pub struct EditorState {
    pub path: Option<PathBuf>,
    pub doc: Option<Document>,
    pub style: EditorStyle,
    pub split_preview: bool,
    pub body_edit: TextEdit,
    pub editing_block: Option<usize>,
    pub block_edit: TextEdit,
    pub editing_title: bool,
    pub title_edit: TextEdit,
    pub editing_date: bool,
    pub date_edit: TextEdit,
    pub dirty: bool,
    pub error: Option<String>,
    pub vim_enabled: bool,
    pub vim: VimEngine,
    pub drop_hover: bool,
    pub workspace_root: Option<PathBuf>,
    pub notes: NoteIndex,
    /// The site's author, from its config, read with the note index.
    pub site_author: String,
    /// Named sites from `site.toml` (`[sites.NAME]`), read with the note index. Empty means
    /// the publish pill is a plain Private/Public toggle.
    pub site_names: Vec<String>,
    /// Display title per site, default first.
    pub site_titles: Vec<(String, String)>,
    pub site_menu_open: bool,
    pub completion: Option<Completion>,
    pub preview: Option<Preview>,
}

impl EditorState {
    pub fn new() -> Self {
        let style = if load_continuous_mode() {
            EditorStyle::Continuous
        } else {
            EditorStyle::Blocks
        };
        Self {
            path: None,
            doc: None,
            style,
            split_preview: true,
            body_edit: TextEdit::new(""),
            editing_block: None,
            block_edit: TextEdit::new(""),
            editing_title: false,
            title_edit: TextEdit::new(""),
            editing_date: false,
            date_edit: TextEdit::new(""),
            dirty: false,
            error: None,
            vim_enabled: load_vim_mode(),
            vim: VimEngine::new(),
            drop_hover: false,
            workspace_root: None,
            notes: NoteIndex::default(),
            site_author: String::new(),
            site_names: Vec::new(),
            site_titles: Vec::new(),
            site_menu_open: false,
            completion: None,
            preview: None,
        }
    }

    pub fn toggle_style(&mut self) {
        self.commit_and_save();
        self.style = match self.style {
            EditorStyle::Blocks => EditorStyle::Continuous,
            EditorStyle::Continuous => EditorStyle::Blocks,
        };
        save_continuous_mode(self.style == EditorStyle::Continuous);
        self.sync_body_from_doc();
        if self.style == EditorStyle::Continuous {
            self.body_edit.focused = self.doc.is_some();
            if self.vim_enabled {
                self.vim
                    .load_text(&self.body_edit.text, self.body_edit.focus);
                self.vim.reset_to_normal(Some(&mut self.body_edit));
            }
        }
    }

    pub fn toggle_split_preview(&mut self) {
        if self.style != EditorStyle::Continuous {
            self.toggle_style();
            self.split_preview = true;
        } else {
            self.split_preview = !self.split_preview;
        }
    }

    pub fn toggle_vim_mode(&mut self) {
        self.vim_enabled = !self.vim_enabled;
        save_vim_mode(self.vim_enabled);
        if self.vim_enabled {
            if self.style == EditorStyle::Continuous {
                self.vim
                    .load_text(&self.body_edit.text, self.body_edit.focus);
                self.vim.reset_to_normal(Some(&mut self.body_edit));
            } else if self.editing_block.is_some() {
                self.vim
                    .load_text(&self.block_edit.text, self.block_edit.focus);
                self.vim.reset_to_normal(Some(&mut self.block_edit));
            } else {
                self.vim.reset_to_normal(None);
            }
        }
    }

    pub fn vim_mode_label(&self) -> String {
        self.vim.mode_label()
    }

    pub fn vim_escape_to_normal(&mut self) {
        if self.style == EditorStyle::Continuous {
            self.vim.reset_to_normal(Some(&mut self.body_edit));
            self.sync_doc_from_body();
        } else {
            self.vim.reset_to_normal(Some(&mut self.block_edit));
            self.sync_active_block();
        }
        self.save_if_dirty();
    }

    pub fn clear(&mut self) {
        self.commit_and_save();
        self.path = None;
        self.doc = None;
        self.completion = None;
        self.preview = None;
        self.body_edit = TextEdit::new("");
        self.editing_block = None;
        self.editing_title = false;
        self.editing_date = false;
        self.dirty = false;
        self.error = None;
    }

    pub fn open_file(&mut self, path: PathBuf) {
        self.commit_and_save();
        self.completion = None;
        self.preview = None;
        self.site_menu_open = false;
        self.refresh_notes();
        self.editing_block = None;
        self.editing_title = false;
        self.editing_date = false;
        self.dirty = false;
        self.error = None;
        if self.vim_enabled {
            self.vim.reset_to_normal(None);
        }

        let fallback_title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled");

        match fs::read_to_string(&path) {
            Ok(raw) => {
                let doc = Document::parse(&raw, fallback_title);
                self.title_edit = TextEdit::new(&doc.frontmatter.title);
                self.date_edit = TextEdit::new(&doc.frontmatter.date);
                self.doc = Some(doc);
                self.path = Some(path);
                self.sync_body_from_doc();
                if self.style == EditorStyle::Continuous {
                    self.body_edit.focused = true;
                    if self.vim_enabled {
                        self.vim.load_text(&self.body_edit.text, 0);
                        self.vim.reset_to_normal(Some(&mut self.body_edit));
                    }
                }
            }
            Err(err) => {
                self.doc = None;
                self.path = Some(path);
                self.body_edit = TextEdit::new("");
                self.error = Some(format!("Unable to open file: {err}"));
            }
        }
    }

    fn sync_body_from_doc(&mut self) {
        let joined = self
            .doc
            .as_ref()
            .map(|d| d.blocks.join("\n\n"))
            .unwrap_or_default();
        self.body_edit = TextEdit::new(&joined);
        if self.vim_enabled {
            self.vim
                .load_text(&self.body_edit.text, self.body_edit.focus);
        }
    }

    pub fn sync_doc_from_body(&mut self) {
        if self.style != EditorStyle::Continuous {
            return;
        }
        let Some(doc) = &mut self.doc else {
            return;
        };
        let fallback = doc.frontmatter.title.clone();
        let reparsed = Document::parse(&self.body_edit.text, &fallback);
        if doc.blocks != reparsed.blocks {
            doc.blocks = reparsed.blocks;
            self.dirty = true;
        }
    }

    fn focus_block(&mut self, idx: usize, caret_pos: Option<usize>) {
        let Some(doc) = &self.doc else {
            return;
        };
        if idx >= doc.blocks.len() {
            return;
        }
        let text = &doc.blocks[idx];
        let mut edit = TextEdit::new(text);
        let pos = caret_pos.unwrap_or(text.len()).min(text.len());
        let pos = floor_char_boundary(text, pos);
        edit.anchor = pos;
        edit.focus = pos;
        edit.focused = true;
        self.block_edit = edit;
        self.editing_block = Some(idx);
        if self.vim_enabled {
            self.vim.load_text(&self.block_edit.text, pos);
            if self.vim.is_normal() {
                self.vim.reset_to_normal(Some(&mut self.block_edit));
            }
        }
    }

    pub fn start_edit_block(&mut self, idx: usize) {
        self.commit_active_fields();
        if self.vim_enabled {
            self.vim.reset_to_normal(None);
        }
        self.focus_block(idx, None);
    }

    pub fn append_and_edit_block(&mut self) {
        self.commit_active_fields();
        let Some(doc) = &mut self.doc else {
            return;
        };
        let last_empty = doc.blocks.last().is_some_and(|b| b.trim().is_empty());
        let idx = if last_empty {
            doc.blocks.len() - 1
        } else {
            doc.blocks.push(String::new());
            doc.blocks.len() - 1
        };
        self.focus_block(idx, Some(0));
    }

    pub fn insert_block_after(&mut self, idx: usize) {
        self.sync_active_block();
        self.save_if_dirty();
        let Some(doc) = &mut self.doc else {
            return;
        };
        let next = (idx + 1).min(doc.blocks.len());
        doc.blocks.insert(next, String::new());
        self.dirty = true;
        self.focus_block(next, Some(0));
    }

    pub fn split_block_at_cursor(&mut self, idx: usize) {
        self.sync_active_block();
        let Some(doc) = &mut self.doc else {
            return;
        };
        if idx >= doc.blocks.len() {
            return;
        }
        let text = self.block_edit.text.clone();
        let start = self
            .block_edit
            .anchor
            .min(self.block_edit.focus)
            .min(text.len());
        let end = self
            .block_edit
            .anchor
            .max(self.block_edit.focus)
            .min(text.len());
        let start = floor_char_boundary(&text, start);
        let end = floor_char_boundary(&text, end);

        let before = text[..start].to_string();
        let after = text[end..].to_string();

        doc.blocks[idx] = before;
        let next = idx + 1;
        doc.blocks.insert(next, after);
        self.dirty = true;
        self.save_if_dirty();
        self.focus_block(next, Some(0));
    }

    pub fn merge_or_delete_at_start(&mut self, idx: usize) -> bool {
        if idx == 0 {
            return false;
        }
        if self.block_edit.anchor != 0 || self.block_edit.focus != 0 {
            return false;
        }
        self.sync_active_block();
        let Some(doc) = &mut self.doc else {
            return false;
        };
        if idx >= doc.blocks.len() {
            return false;
        }
        let current = doc.blocks.remove(idx);
        let prev = idx - 1;
        let join_pos = doc.blocks[prev].len();
        if !current.is_empty() {
            doc.blocks[prev].push_str(&current);
        }
        self.dirty = true;
        self.save_if_dirty();
        self.focus_block(prev, Some(join_pos));
        true
    }

    pub fn move_to_prev_block(&mut self, idx: usize) -> bool {
        if idx == 0 {
            return false;
        }
        self.sync_active_block();
        self.save_if_dirty();
        self.focus_block(idx - 1, None);
        true
    }

    pub fn move_to_next_block(&mut self, idx: usize) -> bool {
        let len = self.doc.as_ref().map_or(0, |d| d.blocks.len());
        if idx + 1 >= len {
            return false;
        }
        self.sync_active_block();
        self.save_if_dirty();
        self.focus_block(idx + 1, Some(0));
        true
    }

    pub fn on_continuous_selection_change(&mut self) {
        if self.vim_enabled && self.vim.is_normal() {
            self.vim.sync_click_cursor(&mut self.body_edit);
        }
    }

    pub fn on_block_selection_change(&mut self) {
        if self.vim_enabled && self.vim.is_normal() {
            self.vim.sync_click_cursor(&mut self.block_edit);
        }
    }

    pub fn handle_continuous_key(&mut self, ev: &KeyEvent) -> (bool, Option<EditorCommand>) {
        if ev.mods.cmd {
            return (false, None);
        }
        if !self.vim_enabled {
            return (false, None);
        }
        if let Some(outcome) = self.vim.handle_key(ev, &mut self.body_edit) {
            if outcome.text_changed {
                self.sync_doc_from_body();
                self.save_if_dirty();
            }
            self.refresh_completion();
            let cmd = if outcome.open_palette {
                Some(EditorCommand::OpenPalette)
            } else if outcome.open_file_search {
                Some(EditorCommand::OpenFileSearch)
            } else if outcome.toggle_sidebar {
                Some(EditorCommand::ToggleSidebar)
            } else {
                None
            };
            return (true, cmd);
        }
        (self.vim.is_normal(), None)
    }

    pub fn handle_block_key(&mut self, idx: usize, ev: &KeyEvent) -> (bool, Option<EditorCommand>) {
        if ev.mods.cmd {
            if ev.key == Key::Enter {
                self.insert_block_after(idx);
                return (true, None);
            }
            return (false, None);
        }

        if self.vim_enabled {
            if self.vim.is_normal() {
                if ev.key == Key::Escape {
                    self.commit_and_save();
                    return (true, None);
                }
                if ev.mods.ctrl {
                    let is_ctrl_d = matches!(&ev.key, Key::Text(s) if s == "d" || s == "\u{04}");
                    let is_ctrl_u = matches!(&ev.key, Key::Text(s) if s == "u" || s == "\u{15}");
                    if is_ctrl_d {
                        let len = self.doc.as_ref().map_or(0, |d| d.blocks.len());
                        if len > 0 {
                            let target = (idx + 5).min(len - 1);
                            self.sync_active_block();
                            self.save_if_dirty();
                            self.focus_block(target, Some(0));
                            return (true, None);
                        }
                    }
                    if is_ctrl_u {
                        let target = idx.saturating_sub(5);
                        self.sync_active_block();
                        self.save_if_dirty();
                        self.focus_block(target, Some(0));
                        return (true, None);
                    }
                }
                let is_down = ev.key == Key::Down || matches!(&ev.key, Key::Text(s) if s == "j");
                let is_up = ev.key == Key::Up || matches!(&ev.key, Key::Text(s) if s == "k");
                if is_down && on_last_line(&self.block_edit) {
                    if self.move_to_next_block(idx) {
                        return (true, None);
                    }
                }
                if is_up && on_first_line(&self.block_edit) {
                    if self.move_to_prev_block(idx) {
                        return (true, None);
                    }
                }
            }
            if let Some(outcome) = self.vim.handle_key(ev, &mut self.block_edit) {
                if outcome.text_changed {
                    self.sync_active_block();
                    self.save_if_dirty();
                }
                self.refresh_completion();
                let cmd = if outcome.open_palette {
                    Some(EditorCommand::OpenPalette)
                } else if outcome.open_file_search {
                    Some(EditorCommand::OpenFileSearch)
                } else if outcome.toggle_sidebar {
                    Some(EditorCommand::ToggleSidebar)
                } else {
                    None
                };
                return (true, cmd);
            }
            return (self.vim.is_normal(), None);
        }

        let is_code_block = self.block_edit.text.trim_start().starts_with("```");

        let handled = match ev.key {
            Key::Escape => {
                self.commit_and_save();
                true
            }
            Key::Enter => {
                if ev.mods.shift || is_code_block {
                    insert_newline_in_edit(&mut self.block_edit);
                    self.sync_active_block();
                } else {
                    self.split_block_at_cursor(idx);
                }
                true
            }
            Key::Backspace => self.merge_or_delete_at_start(idx),
            Key::Up => {
                if on_first_line(&self.block_edit) {
                    self.move_to_prev_block(idx)
                } else {
                    false
                }
            }
            Key::Down => {
                if on_last_line(&self.block_edit) {
                    self.move_to_next_block(idx)
                } else {
                    false
                }
            }
            _ => false,
        };
        (handled, None)
    }

    pub fn start_edit_title(&mut self) {
        self.commit_active_fields();
        let Some(doc) = &self.doc else {
            return;
        };
        self.title_edit = TextEdit::new(&doc.frontmatter.title);
        self.title_edit.focused = true;
        self.editing_title = true;
    }

    pub fn start_edit_date(&mut self) {
        self.commit_active_fields();
        let Some(doc) = &self.doc else {
            return;
        };
        self.date_edit = TextEdit::new(&doc.frontmatter.date);
        self.date_edit.focused = true;
        self.editing_date = true;
    }

    /// The note index seen from the open note, for colouring its links.
    pub fn link_view(&self) -> LinkView<'_> {
        LinkView {
            notes: &self.notes,
            sites: self.doc.as_ref().map_or(&[][..], |d| &d.frontmatter.sites),
        }
    }

    /// Flips the note between private and the default site. With named sites the publish
    /// pill opens the site menu instead (`site_menu_open`).
    pub fn toggle_publish(&mut self) -> bool {
        let Some(doc) = &self.doc else {
            return false;
        };
        let next = if doc.frontmatter.is_published() {
            Vec::new()
        } else {
            vec![nimbus::config::DEFAULT_SITE.to_string()]
        };
        self.set_note_sites(next);
        self.doc.as_ref().is_some_and(|d| d.frontmatter.is_published())
    }

    /// Publishes the note to `site` (`on`) or stops publishing it there.
    pub fn set_note_site(&mut self, site: &str, on: bool) {
        let Some(doc) = &self.doc else {
            return;
        };
        let mut sites = doc.frontmatter.sites.clone();
        sites.retain(|s| s != site);
        if on {
            sites.push(site.to_string());
            // Keep the order site.toml lists them in.
            let order: Vec<&str> = std::iter::once(nimbus::config::DEFAULT_SITE)
                .chain(self.site_names.iter().map(String::as_str))
                .collect();
            sites.sort_by_key(|s| order.iter().position(|o| o == s).unwrap_or(usize::MAX));
        }
        self.set_note_sites(sites);
    }

    pub fn set_note_sites(&mut self, sites: Vec<String>) {
        self.commit_active_fields();
        if let Some(doc) = &mut self.doc {
            if doc.frontmatter.sites != sites {
                doc.frontmatter.sites = sites;
                self.dirty = true;
            }
        }
        self.save_if_dirty();
    }

    pub fn sync_active_block(&mut self) {
        if let (Some(idx), Some(doc)) = (self.editing_block, &mut self.doc) {
            if idx < doc.blocks.len() && doc.blocks[idx] != self.block_edit.text {
                doc.blocks[idx] = self.block_edit.text.clone();
                self.dirty = true;
            }
        }
    }

    pub fn sync_title(&mut self) {
        if self.editing_title {
            if let Some(doc) = &mut self.doc {
                if doc.frontmatter.title != self.title_edit.text {
                    doc.frontmatter.title = self.title_edit.text.clone();
                    self.dirty = true;
                }
            }
        }
    }

    pub fn sync_date(&mut self) {
        if self.editing_date {
            if let Some(doc) = &mut self.doc {
                if doc.frontmatter.date != self.date_edit.text {
                    doc.frontmatter.date = self.date_edit.text.clone();
                    self.dirty = true;
                }
            }
        }
    }

    pub fn commit_active_fields(&mut self) {
        self.sync_active_block();
        self.sync_doc_from_body();
        self.sync_title();
        self.sync_date();

        if let Some(idx) = self.editing_block.take() {
            self.block_edit.focused = false;
            if let Some(doc) = &mut self.doc {
                if doc.blocks.len() > 1
                    && idx < doc.blocks.len()
                    && doc.blocks[idx].trim().is_empty()
                {
                    doc.blocks.remove(idx);
                    self.dirty = true;
                }
            }
        }
        if self.editing_title {
            self.editing_title = false;
            self.title_edit.focused = false;
        }
        if self.editing_date {
            self.editing_date = false;
            self.date_edit.focused = false;
        }
        self.save_if_dirty();
    }

    pub fn commit_and_save(&mut self) {
        self.commit_active_fields();
        self.save_if_dirty();
    }

    pub fn format_tables(&mut self) -> bool {
        if self.doc.is_none() {
            return false;
        }
        match self.style {
            EditorStyle::Continuous => {
                let formatted = nimbus::markdown::format_markdown_tables(&self.body_edit.text);
                if formatted == self.body_edit.text {
                    return false;
                }
                let old_pos = self.body_edit.focus;
                self.body_edit.text = formatted;
                set_caret(&mut self.body_edit, old_pos);
                if self.vim_enabled {
                    self.vim
                        .load_text(&self.body_edit.text, self.body_edit.focus);
                }
                self.sync_doc_from_body();
                self.dirty = true;
                true
            }
            EditorStyle::Blocks => {
                self.sync_active_block();
                let mut changed = false;
                if let Some(doc) = &mut self.doc {
                    for block in &mut doc.blocks {
                        let formatted = nimbus::markdown::format_markdown_tables(block);
                        if formatted != *block {
                            *block = formatted;
                            changed = true;
                        }
                    }
                }
                if changed {
                    if let Some(idx) = self.editing_block {
                        if let Some(block) = self.doc.as_ref().and_then(|d| d.blocks.get(idx)) {
                            let old_pos = self.block_edit.focus;
                            self.block_edit.text = block.clone();
                            set_caret(&mut self.block_edit, old_pos);
                        }
                    }
                    self.dirty = true;
                }
                changed
            }
        }
    }

    pub fn save_now(&mut self) -> bool {
        self.format_tables();
        self.sync_active_block();
        self.sync_doc_from_body();
        self.sync_title();
        self.sync_date();
        let (Some(path), Some(doc)) = (&self.path, &self.doc) else {
            return false;
        };
        let markdown = doc.to_markdown();
        match fs::write(path, markdown) {
            Ok(()) => {
                self.dirty = false;
                true
            }
            Err(err) => {
                self.error = Some(format!("Failed to save: {err}"));
                false
            }
        }
    }

    pub(crate) fn save_if_dirty(&mut self) {
        if self.dirty {
            self.save_now();
        }
    }

    pub fn commit_title_and_focus_body(&mut self, tx: &mut Tx) -> Option<PathBuf> {
        let renamed = self.sync_filename_to_title();
        self.commit_and_save();
        if self.doc.is_none() {
            return renamed;
        }
        match self.style {
            EditorStyle::Continuous => {
                self.body_edit.focused = true;
                tx.focus("continuous-editor", false);
            }
            EditorStyle::Blocks => {
                self.focus_block(0, Some(0));
                tx.focus("block-edit-0", false);
            }
        }
        renamed
    }

    pub fn sync_filename_to_title(&mut self) -> Option<PathBuf> {
        self.sync_title();
        let (Some(old_path), Some(doc)) = (self.path.clone(), &self.doc) else {
            return None;
        };
        if let Ok(new_path) = rename_note_for_title(&old_path, &doc.frontmatter.title) {
            if new_path != old_path {
                self.path = Some(new_path.clone());
                return Some(new_path);
            }
        }
        None
    }

    pub fn focus_editor(&mut self, tx: &mut Tx) {
        if self.doc.is_none() {
            return;
        }
        match self.style {
            EditorStyle::Continuous => {
                self.body_edit.focused = true;
                tx.focus("continuous-editor", false);
            }
            EditorStyle::Blocks => {
                if let Some(idx) = self.editing_block {
                    self.block_edit.focused = true;
                    tx.focus(format!("block-edit-{idx}"), false);
                }
            }
        }
    }

    pub fn is_editing(&self) -> bool {
        self.editing_block.is_some()
            || self.editing_title
            || self.editing_date
            || (self.style == EditorStyle::Continuous && self.doc.is_some())
    }

    pub fn should_vim_escape_to_normal(&self) -> bool {
        self.vim_enabled && !self.vim.is_normal() && self.doc.is_some()
    }

    pub fn handle_paste(&mut self, content: &ClipboardContent, workspace_root: &Path) -> bool {
        if self.doc.is_none() {
            return false;
        }
        let image_files: Vec<&PathBuf> = content
            .files()
            .iter()
            .filter(|p| is_image_file(p))
            .collect();
        if !image_files.is_empty() {
            let mut inserted = 0usize;
            for src in image_files {
                if let Ok((caption, rel_src)) = import_image_file(workspace_root, src) {
                    self.insert_markdown_image(&caption, &rel_src);
                    inserted += 1;
                }
            }
            return inserted > 0;
        }
        if let Some(img) = content.image() {
            if let Ok(rel_src) = save_pasted_png(workspace_root, img.png()) {
                self.insert_markdown_image("image", &rel_src);
                return true;
            }
        }
        false
    }

    pub fn handle_drop_files(&mut self, files: &[PathBuf], workspace_root: &Path) -> usize {
        self.drop_hover = false;
        if self.doc.is_none() {
            return 0;
        }
        let mut inserted = 0usize;
        for src in files {
            if !is_image_file(src) {
                continue;
            }
            if let Ok((caption, rel_src)) = import_image_file(workspace_root, src) {
                self.insert_markdown_image(&caption, &rel_src);
                inserted += 1;
            }
        }
        inserted
    }

    pub fn insert_markdown_image(&mut self, caption: &str, rel_src: &str) {
        let snippet = format!("![{caption}]({rel_src})");
        match self.style {
            EditorStyle::Continuous => {
                let start = floor_char_boundary(
                    &self.body_edit.text,
                    self.body_edit
                        .anchor
                        .min(self.body_edit.focus)
                        .min(self.body_edit.text.len()),
                );
                let end = floor_char_boundary(
                    &self.body_edit.text,
                    self.body_edit
                        .anchor
                        .max(self.body_edit.focus)
                        .min(self.body_edit.text.len()),
                );
                let prefix = if start > 0 && !self.body_edit.text[..start].ends_with('\n') {
                    "\n\n"
                } else {
                    ""
                };
                let suffix = if end < self.body_edit.text.len()
                    && !self.body_edit.text[end..].starts_with('\n')
                {
                    "\n\n"
                } else {
                    "\n"
                };
                let inserted = format!("{prefix}{snippet}{suffix}");
                self.body_edit.text.replace_range(start..end, &inserted);
                set_caret(&mut self.body_edit, start + inserted.len());
                if self.vim_enabled {
                    self.vim
                        .load_text(&self.body_edit.text, self.body_edit.focus);
                }
                self.sync_doc_from_body();
                self.save_if_dirty();
            }
            EditorStyle::Blocks => {
                self.sync_active_block();
                if let Some(doc) = &mut self.doc {
                    let insert_at = self
                        .editing_block
                        .map(|i| (i + 1).min(doc.blocks.len()))
                        .unwrap_or(doc.blocks.len());
                    doc.blocks.insert(insert_at, snippet);
                    self.dirty = true;
                }
                self.editing_block = None;
                self.save_if_dirty();
            }
        }
    }
}

fn set_caret(edit: &mut TextEdit, pos: usize) {
    let clamped = floor_char_boundary(&edit.text, pos.min(edit.text.len()));
    edit.anchor = clamped;
    edit.focus = clamped;
}

fn insert_newline_in_edit(edit: &mut TextEdit) {
    let start = floor_char_boundary(&edit.text, edit.anchor.min(edit.focus).min(edit.text.len()));
    let end = floor_char_boundary(&edit.text, edit.anchor.max(edit.focus).min(edit.text.len()));
    edit.text.replace_range(start..end, "\n");
    set_caret(edit, start + 1);
}

fn on_first_line(edit: &TextEdit) -> bool {
    let pos = floor_char_boundary(&edit.text, edit.focus.min(edit.text.len()));
    !edit.text[..pos].contains('\n')
}

fn on_last_line(edit: &TextEdit) -> bool {
    let pos = floor_char_boundary(&edit.text, edit.focus.min(edit.text.len()));
    !edit.text[pos..].contains('\n')
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

pub fn editor_title<S, FState, FCommit>(
    state: &EditorState,
    state_mut: FState,
    on_title_committed: FCommit,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCommit: Fn(&mut S, &mut Tx) + Clone + 'static,
{
    let Some(doc) = &state.doc else {
        return el().key("hdr-title-empty").w_full().h_full().window_drag();
    };

    if state.editing_title {
        let s_edit = state_mut.clone();
        let s_change = state_mut;
        let commit_sub = on_title_committed.clone();
        let commit_esc = on_title_committed;

        let input = text_input(&state.title_edit, TextStyle::new(13.5, 700.0).mono())
            .key("title-input")
            .label("Note title")
            .single_line()
            .w_full()
            .align(Align::Center)
            .color(theme::INK)
            .placeholder("Untitled", theme::FAINT)
            .on_edit(move |s: &mut S| &mut s_edit(s).title_edit)
            .on_input_change(move |s: &mut S, _| s_change(s).sync_title())
            .on_submit(move |s: &mut S, tx: &mut Tx| commit_sub(s, tx))
            .on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                if ev.key == Key::Escape {
                    commit_esc(s, tx);
                    return true;
                }
                false
            });

        el().key("hdr-title-editing")
            .w_full()
            .h_full()
            .center()
            .child(input)
    } else {
        let display = if doc.frontmatter.title.trim().is_empty() {
            "Untitled".to_string()
        } else {
            doc.frontmatter.title.clone()
        };
        el().key("hdr-title")
            .w_full()
            .h_full()
            .center()
            .window_drag()
            .child(
                el().key("hdr-title-btn")
                    .role("button")
                    .label("Edit title")
                    .focusable(true)
                    .px(8.0)
                    .py(2.0)
                    .radius(4.0)
                    .hover_fill(theme::INK.alpha(0.05))
                    .on_press(move |s: &mut S| state_mut(s).start_edit_title())
                    .child(
                        text(display)
                            .font(TextStyle::new(13.5, 700.0).mono())
                            .color(theme::INK),
                    ),
            )
    }
}

/// What the publish pill says: `Private`, `Public` (only the default site exists), or the
/// note's site names.
pub fn publish_label(sites: &[String], only_default_site: bool) -> String {
    if sites.is_empty() {
        "Private".to_string()
    } else if only_default_site {
        "Public".to_string()
    } else {
        sites.join(" · ")
    }
}

pub fn editor_subheader<S, FState, FPub>(
    state: &EditorState,
    state_mut: FState,
    on_toggle_publish: FPub,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FPub: Fn(&mut S) + 'static,
{
    let Some(doc) = &state.doc else {
        return el().key("subhdr-empty").w_full().h_full();
    };

    let date_el = if state.editing_date {
        let s_edit = state_mut.clone();
        let s_change = state_mut.clone();
        let s_submit = state_mut.clone();
        let s_key = state_mut;

        text_input(&state.date_edit, TextStyle::new(11.0, 100.0).mono())
            .key("date-input")
            .label("Note date")
            .single_line()
            .w(110.0)
            .align(Align::Center)
            .color(theme::MUTED)
            .placeholder("YYYY-MM-DD", theme::FAINT)
            .on_edit(move |s: &mut S| &mut s_edit(s).date_edit)
            .on_input_change(move |s: &mut S, _| s_change(s).sync_date())
            .on_submit(move |s: &mut S, _| s_submit(s).commit_and_save())
            .on_input_key(move |s: &mut S, ev: &KeyEvent, _| {
                if ev.key == Key::Escape {
                    s_key(s).commit_and_save();
                    return true;
                }
                false
            })
    } else {
        let label = if doc.frontmatter.date.trim().is_empty() {
            "Add date".to_string()
        } else {
            doc.frontmatter.date.clone()
        };
        el().key("date-btn")
            .role("button")
            .label("Edit date")
            .focusable(true)
            .px(6.0)
            .py(2.0)
            .radius(4.0)
            .hover_fill(theme::INK.alpha(0.05))
            .on_press(move |s: &mut S| state_mut(s).start_edit_date())
            .child(
                text(label)
                    .font(TextStyle::new(11.0, 300.0).mono())
                    .color(theme::FAINT),
            )
    };

    let sites = &doc.frontmatter.sites;
    let is_public = !sites.is_empty();
    let pill_text = publish_label(sites, state.site_names.is_empty());
    let badge_dot = el().size(5.0, 5.0).radius(3.0).fill(if is_public {
        theme::PUBLIC_DOT
    } else {
        theme::FAINT
    });
    let pill_help = if !state.site_names.is_empty() {
        format!("Publishing: {pill_text} — click to choose sites")
    } else if is_public {
        "Public note — click to make private".to_string()
    } else {
        "Private note — click to make public".to_string()
    };

    let mut publish_pill = row()
        .key("publish-pill")
        .role("button")
        .label(pill_help)
        .focusable(true)
        .gap(5.0)
        .px(8.0)
        .py(2.0)
        .radius(10.0)
        .center_y()
        .border(
            1.0,
            if is_public {
                theme::PUBLIC_DOT.alpha(0.4)
            } else {
                theme::BORDER_SOFT
            },
        )
        .hover_fill(theme::INK.alpha(0.04))
        .on_press(on_toggle_publish)
        .child(badge_dot)
        .child(
            text(pill_text)
                .font(TextStyle::new(10.5, 300.0).mono())
                .color(if is_public { theme::INK } else { theme::FAINT }),
        );
    if !state.site_names.is_empty() {
        publish_pill = publish_pill.child(
            text("▾")
                .font(TextStyle::new(9.0, 300.0).mono())
                .color(theme::FAINT),
        );
    }

    row()
        .key("subhdr")
        .w_full()
        .h_full()
        .center()
        .gap(12.0)
        .child(date_el)
        .child(publish_pill)
}

pub fn editor_canvas<S, FState, FCommit, FPub, FCmd>(
    state: &EditorState,
    workspace_root: &Path,
    image_cache: Option<&ImageCache>,
    state_mut: FState,
    on_title_committed: FCommit,
    on_toggle_publish: FPub,
    on_command: FCmd,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCommit: Fn(&mut S, &mut Tx) + Clone + 'static,
    FPub: Fn(&mut S) + Clone + 'static,
    FCmd: Fn(&mut S, EditorCommand, &mut Tx) + Clone + 'static,
{
    if let Some(err) = &state.error {
        return col().key("editor-error").w_full().h_full().center().child(
            text(err.clone())
                .font(TextStyle::new(12.0, 400.0).mono())
                .color(theme::DANGER),
        );
    }

    let Some(doc) = &state.doc else {
        return col().key("editor-empty").w_full().h_full().center().child(
            text("Select a note or press ⌘N to create one")
                .font(TextStyle::new(12.0, 400.0).mono())
                .color(theme::FAINT),
        );
    };

    let note_path = state.path.as_deref().unwrap_or(workspace_root);

    let inner = if state.style == EditorStyle::Continuous {
        render_continuous_editor(
            state,
            doc,
            note_path,
            workspace_root,
            image_cache,
            state_mut.clone(),
            on_title_committed,
            on_toggle_publish,
            on_command,
        )
    } else {
        let mut stack = col().key("editor-blocks").w_full().pb(72.0).gap(14.0);

        for (idx, raw_block) in doc.blocks.iter().enumerate() {
            let block_el = if state.editing_block == Some(idx) {
                render_editing_block(
                    idx,
                    state,
                    workspace_root,
                    state_mut.clone(),
                    on_command.clone(),
                )
            } else {
                render_formatted_block(
                    idx,
                    raw_block,
                    note_path,
                    workspace_root,
                    image_cache,
                    state.link_view(),
                    state_mut.clone(),
                    true,
                    on_command.clone(),
                )
            };
            stack = stack.child(block_el);
        }

        let s_append = state_mut.clone();
        let tail_click = el()
            .key("editor-tail")
            .w_full()
            .min_h(160.0)
            .grow(1.0)
            .on_press(move |s: &mut S| s_append(s).append_and_edit_block());

        stack = stack.child(tail_click);

        col()
            .key("canvas")
            .w_full()
            .h_full()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(stack)
    };

    let ws_drop = workspace_root.to_path_buf();
    let s_hover = state_mut.clone();
    let s_drop = state_mut;

    let mut drop_zone = col()
        .key("editor-drop-zone")
        .w_full()
        .h_full()
        .min_h(0.0)
        .accepts_files(is_image_file)
        .on_drop_hover(move |s: &mut S, hovering: bool, _| {
            s_hover(s).drop_hover = hovering;
        })
        .on_drop_files(move |s: &mut S, files: &[PathBuf], _| {
            s_drop(s).handle_drop_files(files, &ws_drop);
        });

    if state.drop_hover {
        drop_zone = drop_zone
            .border(1.5, theme::ACCENT.alpha(0.6))
            .radius(6.0)
            .child(
                row()
                    .key("drop-banner")
                    .w_full()
                    .py(6.0)
                    .center()
                    .fill(theme::ACCENT.alpha(0.08))
                    .child(
                        text("Drop image to insert")
                            .font(TextStyle::new(11.5, 400.0).mono())
                            .color(theme::ACCENT),
                    ),
            );
    }

    drop_zone.child(inner)
}

fn render_continuous_editor<S, FState, FCommit, FPub, FCmd>(
    state: &EditorState,
    doc: &Document,
    note_path: &Path,
    workspace_root: &Path,
    image_cache: Option<&ImageCache>,
    state_mut: FState,
    on_title_committed: FCommit,
    on_toggle_publish: FPub,
    on_command: FCmd,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCommit: Fn(&mut S, &mut Tx) + Clone + 'static,
    FPub: Fn(&mut S) + Clone + 'static,
    FCmd: Fn(&mut S, EditorCommand, &mut Tx) + Clone + 'static,
{
    let s_edit = state_mut.clone();
    let s_change = state_mut.clone();
    let s_sel = state_mut.clone();
    let s_paste = state_mut.clone();
    let s_key = state_mut.clone();
    let ws_paste = workspace_root.to_path_buf();
    let key_cmd = on_command.clone();

    let mut field = text_input(
        &state.body_edit,
        TextStyle::new(13.5, 300.0).mono().lh(22.5),
    )
    .key("continuous-editor")
    .label("Markdown editor")
    .return_inserts_newline(true)
    .reveal_caret_on_focus(true)
    .w_full()
    .min_h(480.0)
    .color(theme::INK)
    .placeholder("Start writing in Markdown...", theme::FAINT)
    .on_edit(move |s: &mut S| &mut s_edit(s).body_edit)
    .on_input_change(move |s: &mut S, _| {
        let e = s_change(s);
        e.sync_doc_from_body();
        e.refresh_completion();
    })
    .on_input_selection(move |s: &mut S, _| {
        let e = s_sel(s);
        e.on_continuous_selection_change();
        e.refresh_completion();
    })
    .on_input_paste(move |s: &mut S, content: &ClipboardContent, _| {
        s_paste(s).handle_paste(content, &ws_paste)
    })
    .on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
        let (handled, cmd) = s_key(s).handle_continuous_key(ev);
        if let Some(cmd) = cmd {
            key_cmd(s, cmd, tx);
        }
        handled
    });

    field = apply_vim_caret_style(field, state);
    field = attach_field_wiki_links(field, &state.body_edit.text, state, &state_mut, &on_command);

    if !state.split_preview {
        let editor_pane = col()
            .key("continuous-single")
            .w_full()
            .pb(72.0)
            .grid_place(1, 3, 0, 1)
            .child(field);

        let grid = el().w_full().equal_columns(5).gap(10.0).child(editor_pane);

        return col()
            .key("canvas")
            .w_full()
            .h_full()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(grid);
    }

    let left_header = col()
        .key("split-left-hdr")
        .w_full()
        .items_center()
        .gap(6.0)
        .pb(18.0)
        .child(
            el().w_full()
                .h(24.0)
                .child(editor_title(state, state_mut.clone(), on_title_committed)),
        )
        .child(
            el().w_full()
                .h(24.0)
                .child(editor_subheader(state, state_mut.clone(), on_toggle_publish)),
        );

    let left_pane = col()
        .key("split-editor")
        .grow(1.0)
        .h_full()
        .min_h(0.0)
        .pr(16.0)
        .child(left_header)
        .child(
            col()
                .key("split-editor-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .pb(72.0)
                .scroll(ScrollSpec::default())
                .child(field),
        );

    let preview_title = if doc.frontmatter.title.trim().is_empty() {
        "Untitled".to_string()
    } else {
        doc.frontmatter.title.clone()
    };
    let preview_date = nimbus::markdown::format_date(&doc.frontmatter.date);
    let preview_author = state.site_author.clone();

    let mut preview_stack = col()
        .key("split-preview-blocks")
        .w_full()
        .pt(12.0)
        .pb(72.0)
        .gap(18.0);

    if !preview_author.trim().is_empty() {
        let author_row = el()
            .key("preview-author-row")
            .w_full()
            .equal_columns(5)
            .gap(10.0)
            .pb(12.0)
            .child(
                el().w_full()
                    .px(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(
                        text(preview_author)
                            .font(TextStyle::new(13.5, 300.0).mono())
                            .color(theme::INK),
                    ),
            );
        preview_stack = preview_stack.child(author_row);
    }

    let mut title_line = row()
        .w_full()
        .px(4.0)
        .gap(12.0)
        .center_y()
        .grid_place(1, 3, 0, 1)
        .child(
            text(preview_title)
                .font(TextStyle::new(13.5, 700.0).mono())
                .color(theme::INK),
        )
        .child(spacer());

    if !preview_date.trim().is_empty() {
        title_line = title_line.child(
            text(preview_date)
                .font(TextStyle::new(11.5, 300.0).mono())
                .color(theme::MUTED),
        );
    }

    let title_row = el()
        .key("preview-title-row")
        .w_full()
        .equal_columns(5)
        .gap(10.0)
        .pb(12.0)
        .child(title_line);

    preview_stack = preview_stack.child(title_row);

    for (idx, raw_block) in doc.blocks.iter().enumerate() {
        preview_stack =
            preview_stack.child(render_formatted_block(
                idx,
                raw_block,
                note_path,
                workspace_root,
                image_cache,
                state.link_view(),
                state_mut.clone(),
                false,
                on_command.clone(),
            ));
    }

    let right_pane = col()
        .key("split-preview")
        .grow(1.0)
        .h_full()
        .min_h(0.0)
        .pl(16.0)
        .scroll(ScrollSpec::default())
        .child(preview_stack);

    row()
        .key("canvas-split")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(left_pane)
        .child(el().w(1.0).h_full().fill(theme::BORDER_SOFT))
        .child(right_pane)
}

fn render_editing_block<S, FState, FCmd>(
    idx: usize,
    state: &EditorState,
    workspace_root: &Path,
    state_mut: FState,
    on_command: FCmd,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCmd: Fn(&mut S, EditorCommand, &mut Tx) + Clone + 'static,
{
    let s_edit = state_mut.clone();
    let s_change = state_mut.clone();
    let s_sel = state_mut.clone();
    let s_paste = state_mut.clone();
    let s_key = state_mut.clone();
    let ws_paste = workspace_root.to_path_buf();
    let key_cmd = on_command.clone();

    let mut field = text_input(
        &state.block_edit,
        TextStyle::new(13.5, 300.0).mono().lh(22.5),
    )
    .key(format!("block-edit-{idx}"))
    .label("Edit markdown block")
    .return_inserts_newline(true)
    .reveal_caret_on_focus(true)
    .w_full()
    .min_h(22.0)
    .color(theme::INK)
    .placeholder(
        "Type here... (Enter for new block, Shift+Enter for newline)",
        theme::FAINT,
    )
    .on_edit(move |s: &mut S| &mut s_edit(s).block_edit)
    .on_input_change(move |s: &mut S, _| {
        let e = s_change(s);
        e.sync_active_block();
        e.refresh_completion();
    })
    .on_input_selection(move |s: &mut S, _| {
        let e = s_sel(s);
        e.on_block_selection_change();
        e.refresh_completion();
    })
    .on_input_paste(move |s: &mut S, content: &ClipboardContent, _| {
        s_paste(s).handle_paste(content, &ws_paste)
    })
    .on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
        let (handled, cmd) = s_key(s).handle_block_key(idx, ev);
        if let Some(cmd) = cmd {
            key_cmd(s, cmd, tx);
        }
        handled
    });

    field = apply_vim_caret_style(field, state);
    field = attach_field_wiki_links(field, &state.block_edit.text, state, &state_mut, &on_command);

    let is_vim_normal = state.vim_enabled && state.vim.is_normal();

    let mut edit_row = row()
        .w_full()
        .px(4.0)
        .py(2.0)
        .gap(8.0)
        .grid_place(1, 3, 0, 1);

    if is_vim_normal {
        edit_row = edit_row.child(el().w(2.0).h_full().radius(1.0).fill(theme::INK));
    }

    edit_row = edit_row.child(field);

    el().key(format!("blk-row-{idx}"))
        .w_full()
        .equal_columns(5)
        .gap(10.0)
        .child(edit_row)
}

#[allow(clippy::too_many_arguments)]
fn render_formatted_block<S, FState, FCmd>(
    idx: usize,
    raw: &str,
    note_path: &Path,
    workspace_root: &Path,
    image_cache: Option<&ImageCache>,
    links: LinkView<'_>,
    state_mut: FState,
    editable: bool,
    on_command: FCmd,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCmd: Fn(&mut S, EditorCommand, &mut Tx) + Clone + 'static,
{
    let parsed = parse_block(raw);
    let links_ctx = (links, state_mut.clone(), on_command);
    let state_mut = editable.then_some(state_mut);

    let attach_click = |el_node: El, f: Option<FState>| -> El {
        if let Some(state_mut) = f {
            el_node.on_press(move |s: &mut S| state_mut(s).start_edit_block(idx))
        } else {
            el_node
        }
    };

    match parsed {
        ParsedBlock::Empty => {
            let main = attach_click(
                el().w_full()
                    .min_h(22.0)
                    .px(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(
                        text("Start writing...")
                            .font(TextStyle::new(13.5, 300.0).mono().lh(22.5))
                            .color(theme::FAINT),
                    ),
                state_mut,
            );
            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main)
        }
        ParsedBlock::Heading {
            level,
            text: content,
        } => {
            let (weight, color) = match level {
                1 => (700.0, theme::INK),
                2 => (500.0, theme::INK),
                3 => (300.0, theme::HEADING_3),
                _ => (300.0, theme::MUTED),
            };
            let main = attach_click(
                el().w_full()
                    .px(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(
                        text(content)
                            .w_full()
                            .wrap()
                            .font(TextStyle::new(13.5, weight).mono().lh(18.9))
                            .color(color),
                    ),
                state_mut,
            );
            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main)
        }
        ParsedBlock::Paragraph {
            text: content,
            mut spans,
            inline_math,
            links,
            left_notes,
            right_notes,
        } => {
            let mut para = text(content)
                .w_full()
                .wrap()
                .font(TextStyle::new(13.5, 300.0).mono().lh(22.5))
                .color(theme::INK);
            spans.extend(wiki_link_spans(&links, 0, links_ctx.0));
            if !spans.is_empty() {
                para = para.spans(spans);
            }
            para = attach_wiki_links(para, &links, 0, &links_ctx.1, &links_ctx.2);
            para = attach_inline_math(para, &inline_math, 0, image_cache);
            let main = attach_click(
                el().w_full()
                    .px(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(para),
                state_mut,
            );

            let mut grid = el()
                .key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main);

            if !left_notes.is_empty() {
                grid = grid.child(margin_col(&left_notes, true).grid_place(0, 1, 0, 1));
            }
            if !right_notes.is_empty() {
                grid = grid.child(margin_col(&right_notes, false).grid_place(4, 1, 0, 1));
            }
            grid
        }
        ParsedBlock::Figure { caption, src } => {
            let resolved = resolve_image_path(&src, note_path, workspace_root);
            let loaded = resolved
                .as_ref()
                .and_then(|p| image_cache.map(|c| c.file(p, 520.0, 2.0)));

            let img_box = if let Some(img) = loaded {
                let height = img
                    .intrinsic_size()
                    .map(|[w, h]| {
                        if w > 0.0 {
                            (h / w * 480.0).clamp(120.0, 420.0)
                        } else {
                            300.0
                        }
                    })
                    .unwrap_or(300.0);
                el().w_full()
                    .h(height)
                    .radius(6.0)
                    .pixels_fit(img.pixels(), SurfaceFit::Fit)
            } else {
                el().w_full()
                    .h(180.0)
                    .radius(6.0)
                    .border(1.0, theme::BORDER_SOFT)
                    .center()
                    .child(
                        text(format!("Image not found: {src}"))
                            .font(theme::font(11.0, 400.0))
                            .color(theme::FAINT),
                    )
            };

            let main = attach_click(
                el().w_full()
                    .radius(6.0)
                    .grid_place(1, 3, 0, 1)
                    .child(img_box),
                state_mut,
            );

            let mut grid = el()
                .key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main);

            if !caption.is_empty() {
                let cap = col()
                    .w_full()
                    .h_full()
                    .justify_end()
                    .pr(6.0)
                    .grid_place(0, 1, 0, 1)
                    .child(
                        text(caption)
                            .w_full()
                            .wrap()
                            .align(Align::End)
                            .font(TextStyle::new(10.5, 400.0).mono().italic().lh(15.0))
                            .color(theme::MUTED),
                    );
                grid = grid.child(cap);
            }
            grid
        }
        ParsedBlock::List {
            ordered,
            items,
            left_notes,
            right_notes,
        } => {
            let mut list_col = col().w_full().gap(4.0);
            for (n, item) in items.into_iter().enumerate() {
                let prefix = if ordered {
                    format!("{}. ", n + 1)
                } else {
                    "• ".to_string()
                };
                let mut t = text(format!("{prefix}{}", item.text))
                    .w_full()
                    .wrap()
                    .font(TextStyle::new(13.5, 300.0).mono().lh(22.0))
                    .color(theme::INK);
                let prefix_len = prefix.len() as u32;
                let mut shifted: Vec<Span> = item
                    .spans
                    .into_iter()
                    .map(|mut sp| {
                        sp.start += prefix_len;
                        sp.end += prefix_len;
                        sp
                    })
                    .collect();
                shifted.extend(wiki_link_spans(&item.links, prefix.len(), links_ctx.0));
                if !shifted.is_empty() {
                    t = t.spans(shifted);
                }
                t = attach_wiki_links(t, &item.links, prefix.len(), &links_ctx.1, &links_ctx.2);
                t = attach_inline_math(t, &item.math, prefix.len(), image_cache);
                list_col = list_col.child(t);
            }

            let main = attach_click(
                el().w_full()
                    .px(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(list_col),
                state_mut,
            );

            let mut grid = el()
                .key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main);

            if !left_notes.is_empty() {
                grid = grid.child(margin_col(&left_notes, true).grid_place(0, 1, 0, 1));
            }
            if !right_notes.is_empty() {
                grid = grid.child(margin_col(&right_notes, false).grid_place(4, 1, 0, 1));
            }
            grid
        }
        ParsedBlock::Code { lang, content } => {
            let label = if lang.is_empty() {
                "Code".to_string()
            } else {
                let mut ch = lang.chars();
                match ch.next() {
                    Some(c) => format!("{}{}", c.to_uppercase(), ch.as_str()),
                    None => "Code".to_string(),
                }
            };
            let mut header = row()
                .w_full()
                .h(30.0)
                .px(12.0)
                .gap(7.0)
                .center_y()
                .fill(theme::CODE_HDR);

            if let Some(svg_bytes) = devicons::svg_for_lang(&lang) {
                if let Some(img) = image_cache.map(|c| c.svg(svg_bytes, 14.0, 2.0)) {
                    header = header.child(
                        el().size(13.0, 13.0)
                            .pixels_fit(img.pixels(), SurfaceFit::Fit),
                    );
                }
            } else {
                header = header.child(
                    text("</>")
                        .font(theme::font(10.0, 400.0))
                        .color(theme::FAINT),
                );
            }

            let header = header
                .child(
                    text(label)
                        .font(TextStyle::new(10.5, 400.0).mono())
                        .color(theme::MUTED),
                )
                .child(spacer());

            let code_spans: Vec<Span> = nimbus::highlight::tokenize(&lang, &content)
                .into_iter()
                .map(|(start, end, kind)| {
                    use nimbus::highlight::TokenKind;
                    let sp = Span::new(start, end);
                    match kind {
                        TokenKind::Keyword => sp.color(theme::TOK_KW).weight(500.0),
                        TokenKind::Function => sp.color(theme::TOK_FN),
                        TokenKind::Type => sp.color(theme::TOK_TYPE),
                        TokenKind::String => sp.color(theme::TOK_STR),
                        TokenKind::Number => sp.color(theme::TOK_NUM),
                        TokenKind::Comment => sp.color(theme::TOK_COM).italic(),
                        TokenKind::Operator => sp.color(theme::TOK_OP),
                    }
                })
                .collect();

            let mut code_text = text(content)
                .w_full()
                .wrap()
                .font(TextStyle::new(11.5, 300.0).mono().lh(19.0))
                .color(theme::INK);
            if !code_spans.is_empty() {
                code_text = code_text.spans(code_spans);
            }

            let card = attach_click(
                col()
                    .w_full()
                    .radius(8.0)
                    .clip_rounded(8.0)
                    .fill(theme::CODE_BG)
                    .border(1.0, theme::BORDER)
                    .grid_place(1, 3, 0, 1)
                    .child(header)
                    .child(el().w_full().h(1.0).fill(theme::BORDER_SOFT))
                    .child(el().w_full().padding(14.0).child(code_text)),
                state_mut,
            );

            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(card)
        }
        ParsedBlock::Math(latex) => {
            let content_el = if let Some(rendered) = math_svg::render_latex_svg(&latex, true) {
                let max_w = 420.0_f32;
                let scale = if rendered.width > max_w {
                    max_w / rendered.width
                } else {
                    1.0
                };
                let draw_w = (rendered.width * scale).max(16.0);
                let draw_h = (rendered.height * scale).max(16.0);
                let raster_size = draw_w.max(draw_h);
                if let Some(img) = image_cache.map(|c| c.svg(rendered.bytes, raster_size, 2.0)) {
                    el().w_full().center().py(4.0).child(
                        el().size(draw_w, draw_h)
                            .pixels_fit(img.pixels(), SurfaceFit::Fit),
                    )
                } else {
                    text(nimbus::math::latex_to_unicode(&latex))
                        .w_full()
                        .wrap()
                        .align(Align::Center)
                        .font(theme::font(13.5, 400.0).lh(22.0))
                        .color(theme::INK)
                }
            } else {
                text(nimbus::math::latex_to_unicode(&latex))
                    .w_full()
                    .wrap()
                    .align(Align::Center)
                    .font(theme::font(13.5, 400.0).lh(22.0))
                    .color(theme::INK)
            };

            let card = col()
                .w_full()
                .px(8.0)
                .py(8.0)
                .center()
                .child(content_el);

            let main = attach_click(
                el().w_full().grid_place(1, 3, 0, 1).child(card),
                state_mut,
            );
            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main)
        }
        ParsedBlock::Table {
            headers,
            alignments,
            rows,
        } => {
            let align_for = |c: usize| match alignments
                .get(c)
                .copied()
                .unwrap_or(nimbus::markdown::TableAlign::Left)
            {
                nimbus::markdown::TableAlign::Left => Align::Start,
                nimbus::markdown::TableAlign::Center => Align::Center,
                nimbus::markdown::TableAlign::Right => Align::End,
            };

            let mut header_row = row()
                .w_full()
                .fill(theme::CODE_HDR)
                .px(12.0)
                .py(8.0)
                .gap(10.0);
            for (c, h) in headers.iter().enumerate() {
                header_row = header_row.child(
                    el().grow(1.0).min_w(0.0).child(
                        text(format_cell_text(h))
                            .w_full()
                            .wrap()
                            .align(align_for(c))
                            .font(theme::font(11.5, 600.0).lh(17.0))
                            .color(theme::INK),
                    ),
                );
            }

            let mut table_col = col()
                .w_full()
                .radius(6.0)
                .border(1.0, theme::BORDER_SOFT)
                .fill(theme::CODE_BG)
                .child(header_row);

            for (r_idx, row_cells) in rows.iter().enumerate() {
                table_col = table_col.child(el().w_full().h(1.0).fill(theme::BORDER_SOFT));
                let mut tr = row().w_full().px(12.0).py(7.0).gap(10.0);
                if r_idx % 2 == 1 {
                    tr = tr.fill(theme::CODE_HDR.alpha(0.35));
                }
                for (c, cell) in row_cells.iter().enumerate() {
                    tr = tr.child(
                        el().grow(1.0).min_w(0.0).child(
                            text(format_cell_text(cell))
                                .w_full()
                                .wrap()
                                .align(align_for(c))
                                .font(theme::font(11.5, 300.0).lh(17.0))
                                .color(theme::INK),
                        ),
                    );
                }
                table_col = table_col.child(tr);
            }

            let main = attach_click(
                el().w_full().grid_place(1, 3, 0, 1).child(table_col),
                state_mut,
            );
            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main)
        }
        ParsedBlock::Note(note_text) => {
            let main = attach_click(
                el().w_full()
                    .pl(12.0)
                    .pr(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(
                        text(note_text)
                            .w_full()
                            .wrap()
                            .font(TextStyle::new(12.0, 300.0).mono().italic().lh(19.0))
                            .color(theme::MUTED),
                    ),
                state_mut,
            );
            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main)
        }
    }
}

fn apply_vim_caret_style(field: El, state: &EditorState) -> El {
    if state.vim_enabled && state.vim.is_normal() {
        field
            .read_only(true)
            .selection_color(theme::INK.alpha(0.28))
            .caret_style(CaretStyle {
                width: 7.5,
                inset: 2.0,
                radius: 1.5,
                pulse: None,
            })
            .caret_color(theme::INK.alpha(0.28))
            .caret_blink(false)
    } else {
        field
            .read_only(false)
            .selection_color(theme::INK.alpha(0.16))
            .caret_style(CaretStyle::default())
            .caret_color(theme::INK)
            .caret_blink(true)
    }
}

/// Wiki links inside a raw Markdown field: coloured by whether their note is published,
/// private or missing; hovering previews the note; Cmd-click opens it, while a plain click
/// still just places the caret. Link ids are `"<byte start>:<target>"`.
fn attach_field_wiki_links<S, FState, FCmd>(
    mut field: El,
    text_now: &str,
    state: &EditorState,
    state_mut: &FState,
    on_command: &FCmd,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCmd: Fn(&mut S, EditorCommand, &mut Tx) + Clone + 'static,
{
    let links = nimbus::wikilinks::find_wikilinks(text_now);
    if links.is_empty() {
        return field;
    }
    let spans: Vec<Span> = links
        .iter()
        .map(|l| {
            let (fg, line) = wiki_link_colors(state.link_view().state(&l.target));
            Span::new(l.range.start, l.range.end).color(fg).underline(line)
        })
        .collect();
    field = field.spans(spans);
    for l in &links {
        field = field.link(Link::new(
            l.range.clone(),
            format!("{}:{}", l.range.start, l.target),
        ));
    }
    let s_open = state_mut.clone();
    let s_hover = state_mut.clone();
    let on_open = on_command.clone();
    field
        .link_menu(false)
        .on_link(move |s: &mut S, id: &str, tx: &mut Tx| {
            let Some((start, target)) = split_link_id(id) else {
                return;
            };
            if tx.mods().cmd {
                let cmd = match s_open(s).note_for_target_or_create(target) {
                    Ok(path) => EditorCommand::OpenNote(path),
                    Err(err) => EditorCommand::Notify(format!("Could not create note: {err}")),
                };
                on_open(s, cmd, tx);
                return;
            }
            // A plain click edits: put the caret just inside the brackets.
            let e = s_open(s);
            let edit = match e.style {
                EditorStyle::Continuous => &mut e.body_edit,
                EditorStyle::Blocks => &mut e.block_edit,
            };
            let pos = floor_char_boundary(&edit.text, (start + 2).min(edit.text.len()));
            set_caret(edit, pos);
            match e.style {
                EditorStyle::Continuous => e.on_continuous_selection_change(),
                EditorStyle::Blocks => e.on_block_selection_change(),
            }
            if let Some(key) = e.active_field_key() {
                tx.focus(key, false);
            }
        })
        .on_link_hover(move |s: &mut S, id, rect, _| {
            let target = id.and_then(split_link_id).map(|(_, t)| t);
            s_hover(s).hover_link(target, rect);
        })
}

fn split_link_id(id: &str) -> Option<(usize, &str)> {
    let (start, target) = id.split_once(':')?;
    Some((start.parse().ok()?, target))
}

/// How a wiki link looks: live links read as links; links to private notes or to notes on
/// other sites are muted (they publish as plain text); links to missing notes are faint.
pub fn wiki_link_colors(state: LinkState) -> (rune::Color, rune::Color) {
    match state {
        LinkState::Live => (theme::LINK, theme::LINK_LINE),
        LinkState::Private | LinkState::OtherSite => (theme::LINK_PRIVATE, theme::LINK_PRIVATE_LINE),
        LinkState::Missing => (theme::FAINT, theme::LINK_MISSING_LINE),
    }
}

fn wiki_link_spans(links: &[InlineLink], shift: usize, view: LinkView<'_>) -> Vec<Span> {
    links
        .iter()
        .map(|l| {
            let (fg, line) = wiki_link_colors(view.state(&l.target));
            Span::new(l.range.start + shift, l.range.end + shift)
                .color(fg)
                .underline(line)
        })
        .collect()
}

/// Makes rendered wiki links pressable (open the note) and hoverable (preview card).
fn attach_wiki_links<S, FState, FCmd>(
    mut t: El,
    links: &[InlineLink],
    shift: usize,
    state_mut: &FState,
    on_command: &FCmd,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCmd: Fn(&mut S, EditorCommand, &mut Tx) + Clone + 'static,
{
    if links.is_empty() {
        return t;
    }
    for l in links {
        let link = Link::new(l.range.start + shift..l.range.end + shift, l.target.clone())
            .hover(LinkPaint::new().bg(theme::LINK.alpha(0.08)));
        t = t.link(link);
    }
    let s_open = state_mut.clone();
    let s_hover = state_mut.clone();
    let on_open = on_command.clone();
    t.link_menu(false)
        .on_link(move |s: &mut S, target: &str, tx: &mut Tx| {
            let cmd = match s_open(s).note_for_target_or_create(target) {
                Ok(path) => EditorCommand::OpenNote(path),
                Err(err) => EditorCommand::Notify(format!("Could not create note: {err}")),
            };
            on_open(s, cmd, tx);
        })
        .on_link_hover(move |s: &mut S, target, rect, _| {
            s_hover(s).hover_link(target, rect);
        })
}

fn attach_inline_math(
    mut t: El,
    inline_math: &[InlineMath],
    offset_shift: usize,
    image_cache: Option<&ImageCache>,
) -> El {
    let Some(cache) = image_cache else {
        return t;
    };
    for m in inline_math {
        if let Some(rendered) = math_svg::render_latex_svg(&m.latex, false) {
            let max_w = 320.0_f32;
            let scale = if rendered.width > max_w {
                max_w / rendered.width
            } else {
                1.0
            };
            let draw_w = (rendered.width * scale).max(6.0);
            let draw_h = (rendered.height * scale).max(10.0);
            let raster_size = draw_w.max(draw_h);
            let img = cache.svg(rendered.bytes, raster_size, 2.0);
            let slot = InlineBox::new(draw_w, draw_h).align(InlineAlign::TextCenter);
            let svg_el = el().pixels_fit(img.pixels(), SurfaceFit::Fit);
            t = t.inline(m.at + offset_shift, slot, svg_el);
        }
    }
    t
}

fn format_cell_text(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('$').and_then(|s| s.strip_suffix('$')) {
        if !inner.is_empty() && !inner.starts_with('$') {
            return nimbus::math::latex_to_unicode(inner);
        }
    }
    trimmed.to_string()
}

fn margin_col(notes: &[String], align_right: bool) -> El {
    let mut c = col().w_full().gap(8.0).px(6.0).pt(3.0);
    for n in notes {
        let stem = el().w(12.0).h(1.0).fill(theme::ACCENT_LINE);
        let dot = el().size(4.5, 4.5).radius(2.5).fill(theme::ACCENT_LINE);
        let connector = if align_right {
            row().pt(5.0).center_y().child(dot).child(stem)
        } else {
            row().pt(5.0).center_y().child(stem).child(dot)
        };

        let mut t = text(n.clone())
            .grow(1.0)
            .min_w(0.0)
            .wrap()
            .font(theme::font(10.5, 300.0).lh(15.0))
            .color(theme::MUTED);
        if align_right {
            t = t.align(Align::End);
        }

        let item = if align_right {
            row().w_full().gap(6.0).child(t).child(connector)
        } else {
            row().w_full().gap(6.0).child(connector).child(t)
        };
        c = c.child(item);
    }
    c
}
