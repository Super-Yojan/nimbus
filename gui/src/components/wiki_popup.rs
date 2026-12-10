//! Floating wiki-link UI drawn at the window root: the `[[` completion list under the caret,
//! and the note preview card beside a hovered link (or the caret, for vim `K`).

use rune::{Align, El, Side, TextStyle, Tx, col, el, row, spacer, text};

use crate::components::editor::EditorState;
use crate::document::{ParsedBlock, parse_block};
use crate::theme;
use crate::wiki::{LinkState, PreviewAnchor, PreviewNote};

const COMPLETION_W: f32 = 340.0;
const PREVIEW_W: f32 = 400.0;
/// Characters of one preview block shown before it is cut.
const PREVIEW_BLOCK_CHARS: usize = 360;

/// The completion list and preview card, if open, as root children. `caret` is the active
/// field's caret rect from `Cx::caret`.
pub fn wiki_overlays<S, FState>(
    state: &EditorState,
    caret: Option<[f32; 4]>,
    state_mut: FState,
) -> Vec<El>
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
{
    let mut out = Vec::new();

    if let (Some(completion), Some(rect)) = (&state.completion, caret) {
        out.push(anchor_box("wiki-caret-anchor", rect));
        out.push(
            completion_list(state, completion.selected, &completion.query, state_mut)
                .anchored("wiki-caret-anchor", Side::Bottom, Align::Start, 6.0),
        );
    } else if let Some(preview) = &state.preview {
        let rect = match preview.anchor {
            PreviewAnchor::Rect(r) => Some(r),
            PreviewAnchor::Caret => caret,
        };
        if let Some(rect) = rect {
            let hint = match preview.anchor {
                PreviewAnchor::Rect(_) => "⌘-click to open",
                PreviewAnchor::Caret => "↵ open · esc close",
            };
            out.push(anchor_box("wiki-preview-anchor", rect));
            out.push(
                preview_card(
                    &preview.target,
                    preview.note.as_ref(),
                    hint,
                    state.link_view().state(&preview.target),
                    state.site_names.is_empty(),
                )
                    .anchored("wiki-preview-anchor", Side::Bottom, Align::Start, 6.0),
            );
        }
    }
    out
}

/// An invisible box over `rect` (window points) for a card to anchor to.
fn anchor_box(key: &str, rect: [f32; 4]) -> El {
    let [x, y, w, h] = rect;
    el().key(key)
        .absolute(x, y)
        .w(w.max(1.0))
        .h(h.max(1.0))
        .inert()
}

fn card(key: &str, width: f32) -> El {
    col()
        .key(key)
        .w(width)
        .fill(theme::BG)
        .border(1.0, theme::BORDER)
        .radius(6.0)
        .shadow(6.0, 18.0, theme::INK.alpha(0.16))
}

/// `private`, `public` (only the default site exists) or the note's site names.
fn privacy_badge(sites: &[String], only_default_site: bool) -> El {
    let (label, fg) = if sites.is_empty() {
        ("private".to_string(), theme::FAINT)
    } else if only_default_site {
        ("public".to_string(), theme::PUBLIC_DOT)
    } else {
        (sites.join(" · "), theme::PUBLIC_DOT)
    };
    el().px(5.0)
        .py(1.0)
        .radius(3.0)
        .border(1.0, fg.alpha(0.5))
        .child(text(label).font(theme::font(9.5, 500.0)).color(fg))
}

fn completion_list<S, FState>(
    state: &EditorState,
    selected: usize,
    query: &str,
    state_mut: FState,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
{
    let matches = state.completion_matches();
    let mut list = card("wiki-completion", COMPLETION_W).py(4.0);

    if matches.is_empty() {
        let msg = if query.trim().is_empty() {
            "No other notes yet".to_string()
        } else {
            format!("No note matches “{}”", query.trim())
        };
        return list.child(
            el().px(10.0)
                .py(6.0)
                .child(text(msg).font(theme::font(11.0, 400.0)).color(theme::FAINT)),
        );
    }

    let selected = selected.min(matches.len() - 1);
    for (i, note) in matches.iter().enumerate() {
        let s_pick = state_mut.clone();
        let mut item = row()
            .key(format!("wiki-completion-{i}"))
            .w_full()
            .px(10.0)
            .py(5.0)
            .gap(8.0)
            .center_y()
            .preserve_focus_on_press(true)
            .hover_fill(theme::INK.alpha(0.05))
            .on_press(move |s: &mut S, tx: &mut Tx| {
                let e = s_pick(s);
                e.accept_completion(Some(i));
                if let Some(key) = e.active_field_key() {
                    tx.focus(key, false);
                }
            })
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .child(
                        text(note.title.clone())
                            .truncate()
                            .font(theme::font(12.0, 500.0))
                            .color(theme::INK),
                    )
                    .child(
                        text(note.rel.clone())
                            .truncate()
                            .font(theme::font(10.0, 400.0))
                            .color(theme::FAINT),
                    ),
            )
            .child(privacy_badge(&note.sites, state.site_names.is_empty()));
        if i == selected {
            item = item.fill(theme::INK.alpha(0.08));
        }
        list = list.child(item);
    }

    list.child(
        el().w_full().px(10.0).pt(4.0).pb(2.0).child(
            text("tab/↵ insert · ↑↓ choose · esc dismiss")
                .font(theme::font(9.5, 400.0))
                .color(theme::FAINT),
        ),
    )
}

fn preview_card(
    target: &str,
    note: Option<&PreviewNote>,
    hint: &str,
    link: LinkState,
    only_default_site: bool,
) -> El {
    let mut c = card("wiki-preview", PREVIEW_W).px(14.0).py(12.0).gap(8.0).inert();

    let Some(note) = note else {
        return c
            .child(
                text(format!("No note named “{target}”"))
                    .font(theme::font(12.0, 600.0))
                    .color(theme::INK),
            )
            .child(
                text("Following this link creates the note, titled with the link's name. Until then it publishes as plain text.")
                    .w_full()
                    .wrap()
                    .font(theme::font(11.0, 400.0))
                    .color(theme::MUTED),
            )
            .child(
                row().w_full().child(spacer()).child(
                    text(hint.replace("open", "create"))
                        .font(theme::font(9.5, 400.0))
                        .color(theme::FAINT),
                ),
            );
    };

    c = c.child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                text(note.title.clone())
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .font(theme::font(13.0, 700.0))
                    .color(theme::INK),
            )
            .child(privacy_badge(&note.sites, only_default_site)),
    );
    if !note.date.trim().is_empty() {
        c = c.child(
            text(nimbus::markdown::format_date(&note.date))
                .font(theme::font(10.5, 400.0))
                .color(theme::MUTED),
        );
    }
    let why_plain = match link {
        LinkState::Private => Some("Private: links to it publish as plain text.".to_string()),
        LinkState::OtherSite => Some(format!(
            "Only on {}: this link publishes as plain text.",
            note.sites.join(" · ")
        )),
        LinkState::Live | LinkState::Missing => None,
    };
    if let Some(why) = why_plain {
        c = c.child(
            text(why)
                .w_full()
                .wrap()
                .font(theme::font(10.0, 400.0))
                .color(theme::FAINT),
        );
    }
    c = c.child(el().w_full().h(1.0).fill(theme::BORDER_SOFT));

    if note.blocks.is_empty() {
        c = c.child(text("Empty note").font(theme::font(11.0, 400.0)).color(theme::FAINT));
    }
    for block in &note.blocks {
        if let Some(b) = preview_block(block) {
            c = c.child(b);
        }
    }

    c.child(
        row()
            .w_full()
            .pt(2.0)
            .child(spacer())
            .child(text(hint.to_string()).font(theme::font(9.5, 400.0)).color(theme::FAINT)),
    )
}

fn clip(s: &str) -> String {
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= PREVIEW_BLOCK_CHARS {
        return flat;
    }
    let cut: String = flat.chars().take(PREVIEW_BLOCK_CHARS).collect();
    format!("{}…", cut.trim_end())
}

fn body_text(s: String) -> El {
    text(s)
        .w_full()
        .wrap()
        .font(TextStyle::new(11.5, 300.0).mono().lh(17.0))
        .color(theme::INK)
}

/// One block of a note, compactly, for the preview card.
fn preview_block(raw: &str) -> Option<El> {
    Some(match parse_block(raw) {
        ParsedBlock::Empty => return None,
        ParsedBlock::Heading { text: t, .. } => text(clip(&t))
            .w_full()
            .wrap()
            .font(theme::font(12.0, 600.0))
            .color(theme::INK),
        ParsedBlock::Paragraph { text: t, .. } => body_text(clip(&t)),
        ParsedBlock::Note(t) => body_text(clip(&t)).color(theme::MUTED),
        ParsedBlock::List { ordered, items, .. } => {
            let mut lines = Vec::new();
            for (n, item) in items.iter().take(6).enumerate() {
                let bullet = if ordered { format!("{}.", n + 1) } else { "•".to_string() };
                lines.push(format!("{bullet} {}", clip(&item.text)));
            }
            body_text(lines.join("\n"))
        }
        ParsedBlock::Code { content, .. } => {
            let snippet: Vec<&str> = content.lines().take(5).collect();
            el().w_full().px(8.0).py(6.0).radius(4.0).fill(theme::CODE_BG).child(
                text(snippet.join("\n"))
                    .font(TextStyle::new(10.5, 400.0).mono().lh(15.0))
                    .color(theme::INK),
            )
        }
        ParsedBlock::Math(latex) => body_text(nimbus::math::latex_to_unicode(&latex))
            .color(theme::TOK_FN),
        ParsedBlock::Figure { caption, .. } => {
            let label = if caption.is_empty() { "Image".to_string() } else { caption };
            text(format!("▣ {label}"))
                .font(theme::font(10.5, 400.0).italic())
                .color(theme::MUTED)
        }
        ParsedBlock::Table { headers, rows, .. } => {
            text(format!("▦ Table: {} · {} rows", headers.join(" | "), rows.len()))
                .w_full()
                .truncate()
                .font(theme::font(10.5, 400.0))
                .color(theme::MUTED)
        }
    })
}
