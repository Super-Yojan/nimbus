//! The publish pill's site menu (when `site.toml` defines `[sites.NAME]` sections): tick the
//! sites the open note publishes to, or make it private.

use rune::{Align, El, Side, TextStyle, Tx, col, el, row, spacer, text};

use crate::components::editor::EditorState;
use crate::theme;

/// The menu and its outside-click scrim, as root children, while it is open.
pub fn site_menu<S, FSet, FClose>(state: &EditorState, on_set: FSet, on_close: FClose) -> Vec<El>
where
    S: 'static,
    FSet: Fn(&mut S, Option<String>, bool, &mut Tx) + Clone + 'static,
    FClose: Fn(&mut S, &mut Tx) + Clone + 'static,
{
    let Some(doc) = &state.doc else {
        return Vec::new();
    };
    if !state.site_menu_open || state.site_names.is_empty() {
        return Vec::new();
    }
    let sites = &doc.frontmatter.sites;

    let close_scrim = on_close.clone();
    let scrim = el()
        .key("site-menu-scrim")
        .anchored_backdrop("publish-pill")
        .w_full()
        .h_full()
        .on_press(move |s: &mut S, tx: &mut Tx| close_scrim(s, tx));

    let mut menu = col()
        .key("site-menu")
        .anchored("publish-pill", Side::Bottom, Align::Center, 6.0)
        .w(280.0)
        .py(4.0)
        .fill(theme::BG)
        .border(1.0, theme::BORDER)
        .radius(6.0)
        .shadow(6.0, 18.0, theme::INK.alpha(0.16))
        .child(
            el().px(12.0).pt(4.0).pb(6.0).child(
                text("Publish to")
                    .font(theme::font(10.0, 600.0))
                    .color(theme::FAINT),
            ),
        );

    for (name, title) in &state.site_titles {
        let on = sites.contains(name);
        let set = on_set.clone();
        let site = name.clone();
        menu = menu.child(menu_row(
            format!("site-menu-{name}"),
            on,
            title.clone(),
            Some(name.clone()),
            move |s: &mut S, tx: &mut Tx| set(s, Some(site.clone()), !on, tx),
        ));
    }

    menu = menu.child(el().w_full().h(1.0).my(4.0).fill(theme::BORDER_SOFT));
    let set_private = on_set;
    menu = menu.child(menu_row(
        "site-menu-private".to_string(),
        sites.is_empty(),
        "Private".to_string(),
        None,
        move |s: &mut S, tx: &mut Tx| set_private(s, None, false, tx),
    ));
    menu = menu.child(
        el().w_full().px(12.0).pt(6.0).pb(2.0).child(
            text("Links to notes on other sites publish as plain text.")
                .w_full()
                .wrap()
                .font(theme::font(9.5, 400.0))
                .color(theme::FAINT),
        ),
    );

    vec![scrim, menu]
}

fn menu_row<S: 'static>(
    key: String,
    checked: bool,
    title: String,
    name: Option<String>,
    on_press: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let mut r = row()
        .key(key)
        .role("menuitemcheckbox")
        .label(title.clone())
        .focusable(true)
        .w_full()
        .px(12.0)
        .py(5.0)
        .gap(8.0)
        .center_y()
        .hover_fill(theme::INK.alpha(0.05))
        .on_press(on_press)
        .child(
            el().w(12.0).child(
                text(if checked { "✓" } else { "" })
                    .font(theme::font(11.0, 600.0))
                    .color(theme::INK),
            ),
        )
        .child(
            text(title)
                .truncate()
                .min_w(0.0)
                .font(TextStyle::new(11.5, 400.0).mono())
                .color(theme::INK),
        )
        .child(spacer());
    if let Some(name) = name {
        r = r.child(text(name).font(theme::font(10.0, 400.0)).color(theme::FAINT));
    }
    r
}
