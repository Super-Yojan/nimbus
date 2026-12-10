//! The home page shown before any note is open: the site's index page (author, an underlined
//! "Posts" heading, then every note with its date), centred in the window. Opening or creating
//! a note moves the list into the sidebar.

use std::path::PathBuf;

use rune::{El, ScrollSpec, Span, TextStyle, Tx, col, el, row, spacer, text};

use crate::theme;
use crate::wiki::NoteIndex;

/// Width of the centred column, as the site's 3-of-7 column reads at a laptop width.
const COLUMN_W: f32 = 540.0;

fn underlined(label: String, size: f32, color: rune::Color) -> El {
    let len = label.len();
    text(label)
        .font(TextStyle::new(size, 300.0).mono())
        .color(color)
        .spans(vec![Span::new(0, len).underline(color)])
}

/// `show_sites`: name each published note's sites (when `site.toml` defines named sites).
pub fn home_view<S, FOpen>(notes: &NoteIndex, author: &str, show_sites: bool, on_open: FOpen) -> El
where
    S: 'static,
    FOpen: Fn(&mut S, PathBuf, &mut Tx) + Clone + 'static,
{
    let mut column = col()
        .key("home-column")
        .w(COLUMN_W)
        .max_w(COLUMN_W)
        .pt(28.0)
        .pb(72.0);

    if !author.trim().is_empty() {
        column = column.child(
            el().w_full().pb(48.0).child(
                text(author.to_string())
                    .font(TextStyle::new(13.5, 300.0).mono())
                    .color(theme::INK),
            ),
        );
    }

    column = column.child(
        row()
            .w_full()
            .pb(40.0)
            .child(spacer())
            .child(underlined("Notes".to_string(), 13.5, theme::INK))
            .child(spacer()),
    );

    let entries = notes.by_date();
    let mut list = col().key("home-list").w_full().gap(24.0);
    for (i, note) in entries.iter().enumerate() {
        let path = note.path.clone();
        let open = on_open.clone();
        let title = if note.title.trim().is_empty() {
            note.stem.clone()
        } else {
            note.title.clone()
        };

        let mut title_row = row()
            .grow(1.0)
            .min_w(0.0)
            .gap(3.0)
            .center_y()
            .child(
                text("•")
                    .font(TextStyle::new(13.5, 300.0).mono())
                    .color(theme::INK),
            )
            .child(underlined(title, 13.5, theme::INK).truncate().min_w(0.0));
        if note.published {
            title_row = title_row.child(
                el().size(6.0, 6.0)
                    .radius(3.0)
                    .fill(theme::PUBLIC_DOT)
                    .label("Published"),
            );
            if show_sites {
                title_row = title_row.child(
                    text(note.sites.join(" · "))
                        .font(TextStyle::new(10.5, 300.0).mono())
                        .color(theme::FAINT),
                );
            }
        }

        let mut line = row().w_full().gap(16.0).center_y().child(title_row);
        let date = nimbus::markdown::format_date(&note.date);
        if !date.trim().is_empty() {
            line = line.child(
                text(date)
                    .font(TextStyle::new(11.5, 300.0).mono())
                    .color(theme::MUTED),
            );
        }

        let mut item = col()
            .key(format!("home-note-{i}"))
            .role("link")
            .label(note.title.clone())
            .focusable(true)
            .w_full()
            .gap(6.0)
            .px(4.0)
            .py(2.0)
            .radius(4.0)
            .hover_fill(theme::INK.alpha(0.04))
            .on_press(move |s: &mut S, tx: &mut Tx| open(s, path.clone(), tx))
            .child(line);
        if !note.summary.trim().is_empty() {
            item = item.child(
                el().w_full().pl(18.0).child(
                    text(note.summary.clone())
                        .w_full()
                        .wrap()
                        .font(TextStyle::new(11.5, 300.0).mono().lh(17.0))
                        .color(theme::MUTED),
                ),
            );
        }
        list = list.child(item);
    }
    column = column.child(list);

    let hint = if entries.is_empty() {
        "No notes yet. Press ⌘N to create one"
    } else {
        "Select a note or press ⌘N to create one"
    };
    column = column.child(
        row()
            .w_full()
            .pt(48.0)
            .child(spacer())
            .child(
                text(hint)
                    .font(TextStyle::new(12.0, 400.0).mono())
                    .color(theme::FAINT),
            )
            .child(spacer()),
    );

    col()
        .key("home")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(row().w_full().child(spacer()).child(column).child(spacer()))
}
