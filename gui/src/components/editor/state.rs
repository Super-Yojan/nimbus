use std::fs;
use std::path::{Path, PathBuf};

use rune::{ClipboardContent, Key, KeyEvent, TextEdit, Tx};

use crate::document::Document;
use crate::vim::VimEngine;
use crate::wiki::{Completion, LinkView, NoteIndex, Preview};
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
        let mut blocks = crate::document::split_raw_blocks(&self.body_edit.text);
        if blocks.is_empty() {
            blocks.push(String::new());
        }
        if doc.blocks != blocks {
            doc.blocks = blocks;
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
                            if self.vim_enabled {
                                self.vim.load_text(&self.block_edit.text, self.block_edit.focus);
                            }
                        }
                    }
                    self.dirty = true;
                }
                changed
            }
        }
    }

    pub fn save_now(&mut self) -> bool {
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

pub(super) fn set_caret(edit: &mut TextEdit, pos: usize) {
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

pub(super) fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}
