use std::path::PathBuf;

use rune::{El, Key, KeyEvent, TextEdit, TextStyle, col, el, row, spacer, text, text_input};

use crate::theme;

#[derive(Clone)]
pub enum PromptKind {
    NewFolder { parent: PathBuf },
    Rename { target: PathBuf },
    ConfirmDelete { target: PathBuf, display: String },
}

pub struct PromptState {
    pub kind: Option<PromptKind>,
    pub input: TextEdit,
    pub error: Option<String>,
}

impl PromptState {
    pub fn new() -> Self {
        Self {
            kind: None,
            input: TextEdit::new(""),
            error: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.kind.is_some()
    }

    pub fn open_new_folder(&mut self, parent: PathBuf) {
        self.kind = Some(PromptKind::NewFolder { parent });
        self.input = TextEdit::new("");
        self.input.focused = true;
        self.error = None;
    }

    pub fn open_rename(&mut self, target: PathBuf) {
        let initial = target
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.strip_suffix(".md").unwrap_or(n))
            .unwrap_or("")
            .to_string();
        self.kind = Some(PromptKind::Rename { target });
        self.input = TextEdit::new(&initial);
        self.input.focused = true;
        self.error = None;
    }

    pub fn open_delete(&mut self, target: PathBuf) {
        let display = target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("item")
            .to_string();
        self.kind = Some(PromptKind::ConfirmDelete { target, display });
        self.input = TextEdit::new("");
        self.input.focused = false;
        self.error = None;
    }

    pub fn close(&mut self) {
        self.kind = None;
        self.input.focused = false;
        self.error = None;
    }
}

pub fn prompt_modal<S, FState, FSubmit>(
    state: &PromptState,
    state_mut: FState,
    on_submit: FSubmit,
) -> Option<El>
where
    S: 'static,
    FState: Fn(&mut S) -> &mut PromptState + Clone + 'static,
    FSubmit: Fn(&mut S, PromptKind, String) + Clone + 'static,
{
    let kind = state.kind.clone()?;

    let (title, confirm_label, is_danger, has_input, placeholder) = match &kind {
        PromptKind::NewFolder { .. } => (
            "New Folder".to_string(),
            "Create",
            false,
            true,
            "Folder name...",
        ),
        PromptKind::Rename { .. } => ("Rename".to_string(), "Rename", false, true, "New name..."),
        PromptKind::ConfirmDelete { display, .. } => (
            format!("Delete \"{display}\"?"),
            "Delete",
            true,
            false,
            "",
        ),
    };

    let s_cancel = state_mut.clone();
    let s_backdrop = state_mut.clone();
    let s_confirm_btn = state_mut.clone();
    let kind_for_btn = kind.clone();
    let submit_for_btn = on_submit.clone();

    let mut card = col()
        .key("prompt-modal")
        .w(380.0)
        .padding(16.0)
        .gap(12.0)
        .radius(10.0)
        .fill(theme::BG)
        .border(1.0, theme::BORDER)
        .child(
            text(title)
                .font(TextStyle::new(13.0, 700.0).mono())
                .color(theme::INK),
        );

    if has_input {
        let s_edit = state_mut.clone();
        let s_key = state_mut.clone();
        let s_sub = state_mut;
        let kind_for_sub = kind;

        let field = text_input(&state.input, TextStyle::new(12.5, 400.0).mono())
            .key("prompt-input")
            .label("Name")
            .single_line()
            .w_full()
            .color(theme::INK)
            .placeholder(placeholder, theme::FAINT)
            .on_edit(move |s: &mut S| &mut s_edit(s).input)
            .on_input_key(move |s: &mut S, ev: &KeyEvent, _| {
                if ev.key == Key::Escape {
                    s_key(s).close();
                    return true;
                }
                false
            })
            .on_submit(move |s: &mut S, _| {
                let value = s_sub(s).input.text.clone();
                on_submit(s, kind_for_sub.clone(), value);
            });

        card = card.child(
            el().w_full()
                .px(10.0)
                .py(8.0)
                .radius(6.0)
                .border(1.0, theme::BORDER)
                .child(field),
        );
    } else {
        card = card.child(
            text("This action permanently removes it from disk.")
                .font(TextStyle::new(11.5, 400.0).mono())
                .color(theme::MUTED),
        );
    }

    if let Some(err) = &state.error {
        card = card.child(
            text(err.clone())
                .font(TextStyle::new(11.0, 400.0).mono())
                .color(theme::DANGER),
        );
    }

    let cancel_btn = el()
        .key("prompt-cancel")
        .role("button")
        .label("Cancel")
        .focusable(true)
        .px(12.0)
        .py(6.0)
        .radius(6.0)
        .border(1.0, theme::BORDER)
        .hover_fill(theme::INK.alpha(0.05))
        .on_press(move |s: &mut S| s_cancel(s).close())
        .child(
            text("Cancel")
                .font(TextStyle::new(11.5, 500.0).mono())
                .color(theme::INK),
        );

    let confirm_btn = el()
        .key("prompt-confirm")
        .role("button")
        .label(confirm_label)
        .focusable(true)
        .px(12.0)
        .py(6.0)
        .radius(6.0)
        .fill(if is_danger { theme::DANGER } else { theme::INK })
        .on_press(move |s: &mut S| {
            let value = s_confirm_btn(s).input.text.clone();
            submit_for_btn(s, kind_for_btn.clone(), value);
        })
        .child(
            text(confirm_label)
                .font(TextStyle::new(11.5, 500.0).mono())
                .color(theme::BG),
        );

    card = card.child(
        row()
            .w_full()
            .gap(8.0)
            .child(spacer())
            .child(cancel_btn)
            .child(confirm_btn),
    );

    Some(
        col()
            .key("prompt-backdrop")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(theme::SCRIM)
            .pt(120.0)
            .items_center()
            .on_press(move |s: &mut S| s_backdrop(s).close())
            .child(card),
    )
}
