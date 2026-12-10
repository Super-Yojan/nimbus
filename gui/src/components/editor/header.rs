use rune::{Align, El, Key, KeyEvent, TextStyle, Tx, el, row, text, text_input};

use super::EditorState;
use crate::theme;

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
