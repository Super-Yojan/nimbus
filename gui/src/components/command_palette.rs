use rune::{El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, el, row, text, text_input};

use crate::components::list::{ListItem, list};
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PaletteMode {
    Commands,
    Files,
    Projects,
}

pub struct PaletteState {
    pub open: bool,
    pub mode: PaletteMode,
    pub query: TextEdit,
    pub picked: usize,
}

impl PaletteState {
    pub fn new() -> Self {
        Self {
            open: false,
            mode: PaletteMode::Commands,
            query: TextEdit::new(""),
            picked: 0,
        }
    }

    pub fn open(&mut self) {
        self.open_mode(PaletteMode::Commands);
    }

    pub fn open_files(&mut self) {
        self.open_mode(PaletteMode::Files);
    }

    pub fn open_projects(&mut self) {
        self.open_mode(PaletteMode::Projects);
    }

    fn open_mode(&mut self, mode: PaletteMode) {
        self.open = true;
        self.mode = mode;
        self.query = TextEdit::new("");
        self.query.focused = true;
        self.picked = 0;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.focused = false;
    }

    pub fn toggle(&mut self) {
        if self.open && self.mode == PaletteMode::Commands {
            self.close();
        } else {
            self.open();
        }
    }
}

#[derive(Clone)]
pub struct Command<A> {
    pub label: String,
    pub hint: String,
    pub alias: Option<String>,
    pub action: A,
}

impl<A> Command<A> {
    pub fn new(label: impl Into<String>, hint: impl Into<String>, action: A) -> Self {
        Self {
            label: label.into(),
            hint: hint.into(),
            alias: None,
            action,
        }
    }

    pub fn with_alias(mut self, alias: impl Into<String>) -> Self {
        self.alias = Some(alias.into());
        self
    }
}

pub fn command_palette<S, A, FState, FRun, FClose>(
    palette: &PaletteState,
    commands: &[Command<A>],
    state_mut: FState,
    on_run: FRun,
    on_close: FClose,
) -> El
where
    S: 'static,
    A: Clone + 'static,
    FState: Fn(&mut S) -> &mut PaletteState + Clone + 'static,
    FRun: Fn(&mut S, A, &mut Tx) + Clone + 'static,
    FClose: Fn(&mut S, &mut Tx) + Clone + 'static,
{
    let q_raw = palette.query.text.trim().to_lowercase();
    let q = q_raw.trim_start_matches(':');
    let mut filtered: Vec<Command<A>> = if q.is_empty() {
        commands.to_vec()
    } else {
        commands
            .iter()
            .filter(|c| {
                c.alias.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(q))
                    || c.label.to_lowercase().contains(q)
                    || c.hint.to_lowercase().contains(q)
            })
            .cloned()
            .collect()
    };
    if !q.is_empty() {
        filtered.sort_by_key(|c| {
            if c.alias.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(q)) {
                0u8
            } else {
                1u8
            }
        });
    }

    let count = filtered.len();
    let picked = if count == 0 {
        0
    } else {
        palette.picked.min(count - 1)
    };

    let state_for_edit = state_mut.clone();
    let state_for_change = state_mut.clone();
    let state_for_key = state_mut.clone();
    let state_for_submit = state_mut.clone();
    let state_for_select = state_mut.clone();
    let state_for_backdrop = state_mut;

    let run_for_submit = on_run.clone();
    let run_for_select = on_run;
    let close_for_key = on_close.clone();
    let close_for_backdrop = on_close;

    let actions_for_submit: Vec<A> = filtered.iter().map(|c| c.action.clone()).collect();
    let actions_for_select: Vec<A> = filtered.iter().map(|c| c.action.clone()).collect();

    let (prompt_char, placeholder_text, empty_text) = match palette.mode {
        PaletteMode::Commands => (">", "Type a command...", "No matching commands"),
        PaletteMode::Files => ("/", "Search files in project...", "No matching files"),
        PaletteMode::Projects => ("@", "Switch Nimbus project...", "No other projects yet"),
    };

    let input = text_input(&palette.query, TextStyle::new(12.5, 400.0).mono())
        .key("palette-input")
        .label("Command palette search")
        .grow(1.0)
        .placeholder(placeholder_text, theme::FAINT)
        .color(theme::INK)
        .on_edit(move |s: &mut S| &mut state_for_edit(s).query)
        .on_input_change(move |s: &mut S, _| {
            state_for_change(s).picked = 0;
        })
        .on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let p = state_for_key(s);
            match ev.key {
                Key::Down if count > 0 => p.picked = (p.picked + 1) % count,
                Key::Up if count > 0 => p.picked = (p.picked + count - 1) % count,
                Key::Escape => {
                    p.close();
                    close_for_key(s, tx);
                }
                _ => return false,
            }
            true
        })
        .on_submit(move |s: &mut S, tx: &mut Tx| {
            let idx = state_for_submit(s)
                .picked
                .min(actions_for_submit.len().saturating_sub(1));
            state_for_submit(s).close();
            if let Some(action) = actions_for_submit.get(idx) {
                run_for_submit(s, action.clone(), tx);
            }
        });

    let start = picked.saturating_sub(8);
    let visible = &filtered[start..(start + 9).min(count)];
    let list_items: Vec<ListItem> = visible
        .iter()
        .enumerate()
        .map(|(i, cmd)| {
            ListItem::new(cmd.label.clone(), i == picked - start).with_hint(cmd.hint.clone())
        })
        .collect();

    let list_view = el().w_full().padding(6.0).child(list(
        "palette-list",
        &list_items,
        empty_text,
        None,
        move |s: &mut S, i, tx: &mut Tx| {
            state_for_select(s).close();
            if let Some(action) = actions_for_select.get(start + i) {
                run_for_select(s, action.clone(), tx);
            }
        },
    ));

    let modal = col()
        .key("palette-modal")
        .w(460.0)
        .radius(10.0)
        .clip_rounded(10.0)
        .fill(theme::BG)
        .border(1.0, theme::BORDER)
        .child(
            row()
                .w_full()
                .h(42.0)
                .px(14.0)
                .gap(8.0)
                .center_y()
                .child(
                    text(prompt_char)
                        .font(TextStyle::new(12.0, 700.0).mono())
                        .color(theme::FAINT),
                )
                .child(input),
        )
        .child(el().w_full().h(1.0).fill(theme::BORDER_SOFT))
        .child(list_view);

    col()
        .key("palette-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(theme::SCRIM)
        .pt(88.0)
        .items_center()
        .on_press(move |s: &mut S, tx: &mut Tx| {
            state_for_backdrop(s).close();
            close_for_backdrop(s, tx);
        })
        .child(modal)
}
