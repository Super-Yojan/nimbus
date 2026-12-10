use modalkit::actions::{Action, CommandBarAction, Editable};
use modalkit::crossterm::event::{
    KeyCode as CtKeyCode, KeyEvent as CtKeyEvent, KeyModifiers as CtKeyModifiers,
};
use modalkit::editing::application::EmptyInfo;
use modalkit::editing::buffer::{CursorGroupId, EditBuffer};
use modalkit::editing::context::{EditContext, Resolve};
use modalkit::editing::cursor::Cursor;
use modalkit::editing::key::KeyManager;
use modalkit::editing::store::Store;
use modalkit::env::vim::keybindings::default_vim_keys;
use modalkit::key::TerminalKey;
use modalkit::keybindings::BindingMachine;
use modalkit::prelude::{MoveDir2D, RepeatType, ScrollSize, ScrollStyle, ViewportContext};
use rune::{Key, KeyEvent, TextEdit};

#[derive(Clone, Copy, PartialEq, Eq)]
enum LeaderState {
    Idle,
    Space,
    SpaceF,
}

pub struct VimOutcome {
    pub text_changed: bool,
    pub open_palette: bool,
    pub open_file_search: bool,
    pub toggle_sidebar: bool,
}

pub struct VimEngine {
    keys: KeyManager<TerminalKey, Action<EmptyInfo>, RepeatType>,
    store: Store<EmptyInfo>,
    buf: EditBuffer<EmptyInfo>,
    gid: CursorGroupId,
    vctx: ViewportContext<Cursor>,
    last_synced_text: String,
    last_synced_focus: usize,
    leader: LeaderState,
}

impl VimEngine {
    pub fn new() -> Self {
        let keys = KeyManager::new(default_vim_keys::<EmptyInfo>());
        let store = Store::<EmptyInfo>::default();
        let mut buf = EditBuffer::<EmptyInfo>::from_str(String::new(), "");
        let gid = buf.create_group();
        let mut vctx = ViewportContext::default();
        vctx.dimensions = (80, 40);

        Self {
            keys,
            store,
            buf,
            gid,
            vctx,
            last_synced_text: String::new(),
            last_synced_focus: 0,
            leader: LeaderState::Idle,
        }
    }

    pub fn load_text(&mut self, text: &str, focus_byte: usize) {
        self.buf = EditBuffer::<EmptyInfo>::from_str(String::new(), text);
        self.gid = self.buf.create_group();
        let cursor = byte_offset_to_cursor(text, focus_byte);
        self.buf.set_leader(self.gid, cursor);
        self.last_synced_text = text.to_string();
        self.last_synced_focus = focus_byte.min(text.len());
    }

    pub fn reset_to_normal(&mut self, edit: Option<&mut TextEdit>) {
        self.leader = LeaderState::Idle;
        let esc = TerminalKey::from(CtKeyEvent::new(CtKeyCode::Esc, CtKeyModifiers::NONE));
        self.keys.input_key(esc);
        self.drain_actions();
        if !self.is_normal() {
            self.keys.reset_mode();
            self.drain_actions();
        }
        if let Some(edit) = edit {
            self.sync_to_text_edit(edit);
        }
    }

    pub fn mode_label(&self) -> String {
        match self.keys.show_mode() {
            Some(raw) => {
                let clean = raw.trim().trim_matches('-').trim();
                if clean.is_empty() {
                    "NORMAL".to_string()
                } else {
                    clean.to_uppercase()
                }
            }
            None => "NORMAL".to_string(),
        }
    }

    pub fn is_normal(&self) -> bool {
        self.mode_label() == "NORMAL"
    }

    pub fn is_insert(&self) -> bool {
        let m = self.mode_label();
        m.contains("INSERT") || m.contains("REPLACE")
    }

    pub fn sync_click_cursor(&mut self, edit: &mut TextEdit) {
        if !self.is_normal() || edit.anchor != edit.focus {
            return;
        }
        if edit.text != self.last_synced_text {
            self.load_text(&edit.text, edit.focus);
        }
        let mut pos = floor_char_boundary(&edit.text, edit.focus.min(edit.text.len()));
        // If clicked right at end of a non-empty line (or EOF), step back onto the last char (Vim style).
        let at_eol = pos == edit.text.len() || edit.text.as_bytes()[pos] == b'\n';
        if at_eol && pos > 0 && edit.text.as_bytes()[pos - 1] != b'\n' {
            pos = prev_char_boundary(&edit.text, pos);
        }
        let cursor = byte_offset_to_cursor(&edit.text, pos);
        self.buf.set_leader(self.gid, cursor);
        if pos < edit.text.len() && edit.text.as_bytes()[pos] != b'\n' {
            edit.anchor = next_char_boundary(&edit.text, pos);
            edit.focus = pos;
        } else {
            edit.anchor = pos;
            edit.focus = pos;
        }
        self.last_synced_text = edit.text.clone();
        self.last_synced_focus = edit.focus;
    }

    pub fn handle_key(&mut self, ev: &KeyEvent, edit: &mut TextEdit) -> Option<VimOutcome> {
        // Let app-level Cmd shortcuts pass through untouched.
        if ev.mods.cmd {
            return None;
        }

        // Handle <Space> leader sequences in Normal mode:
        //   <Space><Space> -> search project files
        //   <Space>ff      -> toggle file drawer (sidebar)
        if self.is_normal() && !ev.mods.ctrl && !ev.mods.alt {
            match (self.leader, &ev.key) {
                (LeaderState::Idle, Key::Text(s)) if s == " " => {
                    self.leader = LeaderState::Space;
                    return Some(VimOutcome {
                        text_changed: false,
                        open_palette: false,
                        open_file_search: false,
                        toggle_sidebar: false,
                    });
                }
                (LeaderState::Space, Key::Text(s)) if s == " " => {
                    self.leader = LeaderState::Idle;
                    return Some(VimOutcome {
                        text_changed: false,
                        open_palette: false,
                        open_file_search: true,
                        toggle_sidebar: false,
                    });
                }
                (LeaderState::Space, Key::Text(s)) if s == "f" => {
                    self.leader = LeaderState::SpaceF;
                    return Some(VimOutcome {
                        text_changed: false,
                        open_palette: false,
                        open_file_search: false,
                        toggle_sidebar: false,
                    });
                }
                (LeaderState::SpaceF, Key::Text(s)) if s == "f" => {
                    self.leader = LeaderState::Idle;
                    return Some(VimOutcome {
                        text_changed: false,
                        open_palette: false,
                        open_file_search: false,
                        toggle_sidebar: true,
                    });
                }
                (LeaderState::Space | LeaderState::SpaceF, Key::Escape) => {
                    self.leader = LeaderState::Idle;
                    return Some(VimOutcome {
                        text_changed: false,
                        open_palette: false,
                        open_file_search: false,
                        toggle_sidebar: false,
                    });
                }
                (LeaderState::Space | LeaderState::SpaceF, _) => {
                    self.leader = LeaderState::Idle;
                }
                _ => {}
            }
        } else {
            self.leader = LeaderState::Idle;
        }

        let tk = rune_key_to_terminal_key(ev)?;

        // Sync external edits (e.g. mouse click reposition or paste) into EditBuffer.
        if edit.text != self.last_synced_text {
            self.load_text(&edit.text, edit.focus);
        } else if edit.focus != self.last_synced_focus {
            let cursor = byte_offset_to_cursor(&edit.text, edit.focus);
            self.buf.set_leader(self.gid, cursor);
            self.last_synced_focus = edit.focus;
        }

        let before = edit.text.clone();

        self.keys.input_key(tk);
        let open_palette = self.drain_actions();

        self.sync_to_text_edit(edit);
        let text_changed = edit.text != before;

        Some(VimOutcome {
            text_changed,
            open_palette,
            open_file_search: false,
            toggle_sidebar: false,
        })
    }

    fn sync_to_text_edit(&mut self, edit: &mut TextEdit) {
        let mut updated = self.buf.get_text();
        if updated.ends_with('\n') {
            updated.pop();
        }

        let (anchor, focus) = if let Some((start, end, _)) = self.buf.get_leader_selection(self.gid)
        {
            let a = cursor_to_byte_offset(&updated, &start);
            let f = cursor_to_byte_offset(&updated, &end);
            (a, f)
        } else {
            let c = self.buf.get_leader(self.gid);
            let pos = cursor_to_byte_offset(&updated, &c);
            if self.is_normal() && pos < updated.len() && updated.as_bytes()[pos] != b'\n' {
                let next = next_char_boundary(&updated, pos);
                (next, pos)
            } else {
                (pos, pos)
            }
        };

        edit.text = updated;
        edit.anchor = anchor;
        edit.focus = focus;

        self.last_synced_text = edit.text.clone();
        self.last_synced_focus = edit.focus;
    }

    fn drain_actions(&mut self) -> bool {
        let mut open_palette = false;
        while let Some((action, ctx)) = self.keys.pop() {
            if self.apply_action(action, ctx) {
                open_palette = true;
            }
        }
        open_palette
    }

    fn apply_action(&mut self, action: Action<EmptyInfo>, ctx: EditContext) -> bool {
        match action {
            Action::Editor(act) => {
                let _ = self
                    .buf
                    .editor_command(&act, &(self.gid, &self.vctx, &ctx), &mut self.store);
            }
            Action::Macro(act) => {
                let _ = self.keys.macro_command(&act, &ctx, &mut self.store);
            }
            Action::Repeat(rs) => {
                self.keys.repeat(rs, Some(ctx));
            }
            Action::CommandBar(CommandBarAction::Focus(prompt, _, _)) => {
                self.keys.reset_mode();
                return prompt == ":";
            }
            Action::CommandBar(_) => {
                self.keys.reset_mode();
            }
            Action::Scroll(ScrollStyle::Direction2D(dir, size, count)) => {
                let n = ctx.resolve(&count).max(1);
                let step = match size {
                    ScrollSize::Cell => n,
                    ScrollSize::HalfPage => (self.vctx.dimensions.1 / 2).max(1) * n,
                    ScrollSize::Page => self.vctx.dimensions.1.max(1) * n,
                };
                let cur = self.buf.get_leader(self.gid);
                let max_line = self
                    .buf
                    .get_text()
                    .trim_end_matches('\n')
                    .bytes()
                    .filter(|&b| b == b'\n')
                    .count();
                let target_y = match dir {
                    MoveDir2D::Up => cur.y.saturating_sub(step),
                    MoveDir2D::Down => (cur.y + step).min(max_line),
                    _ => cur.y,
                };
                self.buf.set_leader(self.gid, Cursor::new(target_y, cur.x));
            }
            _ => {}
        }
        false
    }
}

fn rune_key_to_terminal_key(ev: &KeyEvent) -> Option<TerminalKey> {
    let mut mods = CtKeyModifiers::NONE;
    if ev.mods.shift {
        mods |= CtKeyModifiers::SHIFT;
    }
    if ev.mods.ctrl {
        mods |= CtKeyModifiers::CONTROL;
    }
    if ev.mods.alt {
        mods |= CtKeyModifiers::ALT;
    }

    let code = match &ev.key {
        Key::Text(s) => {
            let mut chars = s.chars();
            let ch = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            let normalized = if ev.mods.ctrl && matches!(ch as u32, 0x01..=0x1A) {
                ((ch as u8) - 1 + b'a') as char
            } else {
                ch
            };
            CtKeyCode::Char(normalized)
        }
        Key::Enter => CtKeyCode::Enter,
        Key::Backspace => CtKeyCode::Backspace,
        Key::Delete => CtKeyCode::Delete,
        Key::Tab => {
            if ev.mods.shift {
                CtKeyCode::BackTab
            } else {
                CtKeyCode::Tab
            }
        }
        Key::Escape => CtKeyCode::Esc,
        Key::Left => CtKeyCode::Left,
        Key::Right => CtKeyCode::Right,
        Key::Up => CtKeyCode::Up,
        Key::Down => CtKeyCode::Down,
        Key::Home => CtKeyCode::Home,
        Key::End => CtKeyCode::End,
        Key::PageUp => CtKeyCode::PageUp,
        Key::PageDown => CtKeyCode::PageDown,
        Key::Insert => CtKeyCode::Insert,
        _ => return None,
    };

    Some(TerminalKey::from(CtKeyEvent::new(code, mods)))
}

fn byte_offset_to_cursor(s: &str, byte_offset: usize) -> Cursor {
    let clamped = floor_char_boundary(s, byte_offset.min(s.len()));
    let prefix = &s[..clamped];
    let line = prefix.bytes().filter(|&b| b == b'\n').count();
    let line_start = prefix.rfind('\n').map_or(0, |i| i + 1);
    let col = prefix[line_start..].chars().count();
    Cursor::new(line, col)
}

fn cursor_to_byte_offset(s: &str, cursor: &Cursor) -> usize {
    let mut line_start = 0usize;
    let mut current_line = 0usize;

    for (idx, b) in s.bytes().enumerate() {
        if current_line == cursor.y {
            break;
        }
        if b == b'\n' {
            current_line += 1;
            line_start = idx + 1;
        }
    }

    if current_line < cursor.y {
        return s.len();
    }

    let rest = &s[line_start..];
    let line_end = rest.find('\n').unwrap_or(rest.len());
    let line_str = &rest[..line_end];

    let col_bytes = line_str
        .char_indices()
        .nth(cursor.x)
        .map_or(line_str.len(), |(i, _)| i);
    line_start + col_bytes
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let idx = floor_char_boundary(s, idx);
    if idx >= s.len() {
        return s.len();
    }
    let ch = s[idx..].chars().next().unwrap();
    idx + ch.len_utf8()
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let idx = floor_char_boundary(s, idx);
    s[..idx].char_indices().next_back().map_or(0, |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn text_ev(s: &str) -> KeyEvent {
        KeyEvent {
            key: Key::Text(s.to_string()),
            mods: Mods::default(),
        }
    }

    fn key_ev(key: Key) -> KeyEvent {
        KeyEvent {
            key,
            mods: Mods::default(),
        }
    }

    #[test]
    fn vim_normal_does_not_insert_and_escape_returns_to_normal() {
        let mut vim = VimEngine::new();
        let mut edit = TextEdit::new("hello world\nsecond line");
        edit.anchor = 0;
        edit.focus = 0;
        vim.load_text(&edit.text, 0);

        assert_eq!(vim.mode_label(), "NORMAL");
        assert!(vim.is_normal());

        // Typing 'z' or 'j' in normal mode must not insert text
        vim.handle_key(&text_ev("j"), &mut edit);
        assert_eq!(edit.text, "hello world\nsecond line");
        assert_eq!(vim.mode_label(), "NORMAL");

        // Enter insert mode with 'i', type 'X', press Escape
        vim.handle_key(&text_ev("i"), &mut edit);
        assert_eq!(vim.mode_label(), "INSERT");
        vim.handle_key(&text_ev("X"), &mut edit);
        assert_eq!(edit.text, "hello world\nXsecond line");

        vim.handle_key(&key_ev(Key::Escape), &mut edit);
        assert_eq!(vim.mode_label(), "NORMAL");
        assert!(vim.is_normal());

        // Now typing 'l' in normal mode should move cursor, not insert 'l'
        vim.handle_key(&text_ev("l"), &mut edit);
        assert_eq!(edit.text, "hello world\nXsecond line");

        // Pressing ':' in normal mode must not trap Vim in Command mode
        let out = vim.handle_key(&text_ev(":"), &mut edit).unwrap();
        assert!(out.open_palette);
        assert!(vim.is_normal());
        vim.handle_key(&text_ev("h"), &mut edit);
        assert_eq!(edit.text, "hello world\nXsecond line");

        // <Space><Space> triggers file search, <Space>ff triggers sidebar toggle
        let s1 = vim.handle_key(&text_ev(" "), &mut edit).unwrap();
        assert!(!s1.open_file_search && !s1.toggle_sidebar);
        let s2 = vim.handle_key(&text_ev(" "), &mut edit).unwrap();
        assert!(s2.open_file_search);

        let f1 = vim.handle_key(&text_ev(" "), &mut edit).unwrap();
        assert!(!f1.toggle_sidebar);
        let f2 = vim.handle_key(&text_ev("f"), &mut edit).unwrap();
        assert!(!f2.toggle_sidebar);
        let f3 = vim.handle_key(&text_ev("f"), &mut edit).unwrap();
        assert!(f3.toggle_sidebar);
    }
}
