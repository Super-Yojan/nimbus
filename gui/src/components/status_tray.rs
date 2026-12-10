use rune::{El, TextStyle, Tx, el, row, text};

use crate::theme;

pub fn status_tray<S, FToggleVim>(
    status: Option<&str>,
    vim_enabled: bool,
    vim_mode_label: &str,
    vim_is_insert: bool,
    on_toggle_vim: FToggleVim,
) -> Option<El>
where
    S: 'static,
    FToggleVim: Fn(&mut S, &mut Tx) + 'static,
{
    if !vim_enabled && status.is_none() {
        return None;
    }

    let mut tray = row()
        .key("bottom-right-tray")
        .pin(None, None, Some(16.0), Some(14.0))
        .gap(8.0)
        .center_y();

    if let Some(msg) = status {
        tray = tray.child(
            el().key("status-pill")
                .px(10.0)
                .py(4.0)
                .radius(5.0)
                .fill(theme::INK.alpha(0.88))
                .child(
                    text(msg.to_string())
                        .font(TextStyle::new(10.0, 400.0).mono())
                        .color(theme::BG),
                ),
        );
    }

    if vim_enabled {
        let vim_pill = el()
            .key("vim-mode-pill")
            .role("button")
            .label("Vim mode indicator")
            .focusable(true)
            .px(8.0)
            .py(4.0)
            .radius(5.0)
            .border(1.0, theme::BORDER)
            .fill(theme::BG)
            .hover_fill(theme::INK.alpha(0.05))
            .on_press(on_toggle_vim)
            .child(
                text(format!("VIM · {vim_mode_label}"))
                    .font(TextStyle::new(10.0, 600.0).mono())
                    .color(if vim_is_insert {
                        theme::PUBLIC_DOT
                    } else {
                        theme::INK
                    }),
            );
        tray = tray.child(vim_pill);
    }

    Some(tray)
}
