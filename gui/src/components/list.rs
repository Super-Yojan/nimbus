use rune::{Color, El, ImageCache, SurfaceFit, TextStyle, Tx, col, el, row, spacer, text};

use crate::devicons;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListIcon {
    None,
    Markdown,
    Folder { expanded: bool },
}

pub struct ListItem {
    pub label: String,
    pub icon: ListIcon,
    pub hint: Option<String>,
    pub dot: Option<Color>,
    pub indent: f32,
    pub active: bool,
}

impl ListItem {
    pub fn new(label: impl Into<String>, active: bool) -> Self {
        Self {
            label: label.into(),
            icon: ListIcon::None,
            hint: None,
            dot: None,
            indent: 0.0,
            active,
        }
    }

    pub fn with_icon(mut self, icon: ListIcon) -> Self {
        self.icon = icon;
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_dot(mut self, color: Color) -> Self {
        self.dot = Some(color);
        self
    }

    pub fn with_indent(mut self, indent: f32) -> Self {
        self.indent = indent;
        self
    }
}

pub fn list<S, F>(
    id: &str,
    items: &[ListItem],
    empty_label: &str,
    image_cache: Option<&ImageCache>,
    on_select: F,
) -> El
where
    S: 'static,
    F: Fn(&mut S, usize, &mut Tx) + Clone + 'static,
{
    let mut container = col().key(id).w_full().gap(2.0);

    if items.is_empty() {
        if !empty_label.is_empty() {
            container = container.child(
                text(empty_label.to_string())
                    .font(TextStyle::new(11.5, 400.0).mono())
                    .color(theme::FAINT),
            );
        }
        return container;
    }

    for (i, item) in items.iter().enumerate() {
        let on_select = on_select.clone();
        let fg = if item.active { theme::INK } else { theme::FAINT };
        let weight = if item.active { 600.0 } else { 400.0 };

        let mut row_el = row()
            .key(format!("{id}-{i}"))
            .role("button")
            .label(item.label.clone())
            .focusable(true)
            .w_full()
            .h(28.0)
            .pl(10.0 + item.indent)
            .pr(10.0)
            .gap(6.0)
            .radius(6.0)
            .center_y()
            .hover_fill(theme::INK.alpha(0.05))
            .on_press(move |s: &mut S, tx: &mut Tx| on_select(s, i, tx));

        match item.icon {
            ListIcon::Markdown => {
                let loaded = image_cache.map(|c| c.svg(devicons::MARKDOWN_SVG, 16.0, 2.0));
                let icon_el = if let Some(img) = loaded {
                    el().size(16.0, 14.0)
                        .opacity(if item.active { 1.0 } else { 0.45 })
                        .pixels_fit(img.pixels(), SurfaceFit::Fit)
                } else {
                    el().size(18.0, 13.0)
                        .radius(2.5)
                        .border(1.1, fg)
                        .center()
                        .child(text("M↓").font(TextStyle::new(8.0, 700.0).mono()).color(fg))
                };
                row_el = row_el.child(icon_el);
            }
            ListIcon::Folder { expanded } => {
                let chevron = if expanded { "▾" } else { "▸" };
                row_el = row_el.child(
                    el().w(18.0).center().child(
                        text(chevron)
                            .font(TextStyle::new(11.0, 400.0).mono())
                            .color(theme::FAINT),
                    ),
                );
            }
            ListIcon::None => {}
        }

        row_el = row_el.child(
            text(item.label.clone())
                .font(TextStyle::new(12.0, weight).mono())
                .color(fg)
                .truncate(),
        );

        if let Some(dot_color) = item.dot {
            row_el = row_el
                .child(spacer())
                .child(el().size(5.0, 5.0).radius(3.0).fill(dot_color));
        } else if let Some(hint) = &item.hint {
            row_el = row_el.child(spacer()).child(
                text(hint.clone())
                    .font(TextStyle::new(10.5, 400.0).mono())
                    .color(theme::FAINT),
            );
        }

        container = container.child(row_el);
    }

    container
}
