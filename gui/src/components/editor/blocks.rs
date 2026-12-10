use std::path::Path;

use rune::{
    Align, El, ImageCache, InlineAlign, InlineBox, Span, SurfaceFit, TextStyle, Tx, col, el, row,
    spacer, text,
};

use super::wiki::{attach_wiki_links, wiki_link_spans};
use super::{EditorCommand, EditorState};
use crate::devicons;
use crate::document::{InlineMath, ParsedBlock, parse_block, resolve_image_path};
use crate::math_svg;
use crate::theme;
use crate::wiki::LinkView;

pub(super) struct BlockRenderCtx<'a, FState, FCmd> {
    pub(super) note_path: &'a Path,
    pub(super) workspace_root: &'a Path,
    pub(super) image_cache: Option<&'a ImageCache>,
    pub(super) links: LinkView<'a>,
    pub(super) state_mut: FState,
    pub(super) editable: bool,
    pub(super) on_command: FCmd,
}

pub(super) fn render_formatted_block<S, FState, FCmd>(
    idx: usize,
    raw: &str,
    ctx: BlockRenderCtx<'_, FState, FCmd>,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCmd: Fn(&mut S, EditorCommand, &mut Tx) + Clone + 'static,
{
    let BlockRenderCtx {
        note_path,
        workspace_root,
        image_cache,
        links,
        state_mut,
        editable,
        on_command,
    } = ctx;
    let parsed = parse_block(raw);
    let links_ctx = (links, state_mut.clone(), on_command);
    let state_mut = editable.then_some(state_mut);

    let attach_click = |el_node: El, f: Option<FState>| -> El {
        if let Some(state_mut) = f {
            el_node.on_press(move |s: &mut S| state_mut(s).start_edit_block(idx))
        } else {
            el_node
        }
    };

    match parsed {
        ParsedBlock::Empty => {
            let main = attach_click(
                el().w_full()
                    .min_h(22.0)
                    .px(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(
                        text("Start writing...")
                            .font(TextStyle::new(13.5, 300.0).mono().lh(22.5))
                            .color(theme::FAINT),
                    ),
                state_mut,
            );
            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main)
        }
        ParsedBlock::Heading {
            level,
            text: content,
        } => {
            let (weight, color) = match level {
                1 => (700.0, theme::INK),
                2 => (500.0, theme::INK),
                3 => (300.0, theme::HEADING_3),
                _ => (300.0, theme::MUTED),
            };
            let main = attach_click(
                el().w_full()
                    .px(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(
                        text(content)
                            .w_full()
                            .wrap()
                            .font(TextStyle::new(13.5, weight).mono().lh(18.9))
                            .color(color),
                    ),
                state_mut,
            );
            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main)
        }
        ParsedBlock::Paragraph {
            text: content,
            mut spans,
            inline_math,
            links,
            left_notes,
            right_notes,
        } => {
            let mut para = text(content)
                .w_full()
                .wrap()
                .font(TextStyle::new(13.5, 300.0).mono().lh(22.5))
                .color(theme::INK);
            spans.extend(wiki_link_spans(&links, 0, links_ctx.0));
            if !spans.is_empty() {
                para = para.spans(spans);
            }
            para = attach_wiki_links(para, &links, 0, &links_ctx.1, &links_ctx.2);
            para = attach_inline_math(para, &inline_math, 0, image_cache);
            let main = attach_click(
                el().w_full()
                    .px(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(para),
                state_mut,
            );

            let mut grid = el()
                .key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main);

            if !left_notes.is_empty() {
                grid = grid.child(margin_col(&left_notes, true).grid_place(0, 1, 0, 1));
            }
            if !right_notes.is_empty() {
                grid = grid.child(margin_col(&right_notes, false).grid_place(4, 1, 0, 1));
            }
            grid
        }
        ParsedBlock::Figure { caption, src } => {
            let resolved = resolve_image_path(&src, note_path, workspace_root);
            let loaded = resolved
                .as_ref()
                .and_then(|p| image_cache.map(|c| c.file(p, 520.0, 2.0)));

            let img_box = if let Some(img) = loaded {
                let height = img
                    .intrinsic_size()
                    .map(|[w, h]| {
                        if w > 0.0 {
                            (h / w * 480.0).clamp(120.0, 420.0)
                        } else {
                            300.0
                        }
                    })
                    .unwrap_or(300.0);
                el().w_full()
                    .h(height)
                    .radius(6.0)
                    .pixels_fit(img.pixels(), SurfaceFit::Fit)
            } else {
                el().w_full()
                    .h(180.0)
                    .radius(6.0)
                    .border(1.0, theme::BORDER_SOFT)
                    .center()
                    .child(
                        text(format!("Image not found: {src}"))
                            .font(theme::font(11.0, 400.0))
                            .color(theme::FAINT),
                    )
            };

            let main = attach_click(
                el().w_full()
                    .radius(6.0)
                    .grid_place(1, 3, 0, 1)
                    .child(img_box),
                state_mut,
            );

            let mut grid = el()
                .key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main);

            if !caption.is_empty() {
                let cap = col()
                    .w_full()
                    .h_full()
                    .justify_end()
                    .pr(6.0)
                    .grid_place(0, 1, 0, 1)
                    .child(
                        text(caption)
                            .w_full()
                            .wrap()
                            .align(Align::End)
                            .font(TextStyle::new(10.5, 400.0).mono().italic().lh(15.0))
                            .color(theme::MUTED),
                    );
                grid = grid.child(cap);
            }
            grid
        }
        ParsedBlock::List {
            ordered,
            items,
            left_notes,
            right_notes,
        } => {
            let mut list_col = col().w_full().gap(4.0);
            for (n, item) in items.into_iter().enumerate() {
                let prefix = if ordered {
                    format!("{}. ", n + 1)
                } else {
                    "• ".to_string()
                };
                let mut t = text(format!("{prefix}{}", item.text))
                    .w_full()
                    .wrap()
                    .font(TextStyle::new(13.5, 300.0).mono().lh(22.0))
                    .color(theme::INK);
                let prefix_len = prefix.len() as u32;
                let mut shifted: Vec<Span> = item
                    .spans
                    .into_iter()
                    .map(|mut sp| {
                        sp.start += prefix_len;
                        sp.end += prefix_len;
                        sp
                    })
                    .collect();
                shifted.extend(wiki_link_spans(&item.links, prefix.len(), links_ctx.0));
                if !shifted.is_empty() {
                    t = t.spans(shifted);
                }
                t = attach_wiki_links(t, &item.links, prefix.len(), &links_ctx.1, &links_ctx.2);
                t = attach_inline_math(t, &item.math, prefix.len(), image_cache);
                list_col = list_col.child(t);
            }

            let main = attach_click(
                el().w_full()
                    .px(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(list_col),
                state_mut,
            );

            let mut grid = el()
                .key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main);

            if !left_notes.is_empty() {
                grid = grid.child(margin_col(&left_notes, true).grid_place(0, 1, 0, 1));
            }
            if !right_notes.is_empty() {
                grid = grid.child(margin_col(&right_notes, false).grid_place(4, 1, 0, 1));
            }
            grid
        }
        ParsedBlock::Code { lang, content } => {
            let label = if lang.is_empty() {
                "Code".to_string()
            } else {
                let mut ch = lang.chars();
                match ch.next() {
                    Some(c) => format!("{}{}", c.to_uppercase(), ch.as_str()),
                    None => "Code".to_string(),
                }
            };
            let mut header = row()
                .w_full()
                .h(30.0)
                .px(12.0)
                .gap(7.0)
                .center_y()
                .fill(theme::CODE_HDR);

            if let Some(svg_bytes) = devicons::svg_for_lang(&lang) {
                if let Some(img) = image_cache.map(|c| c.svg(svg_bytes, 14.0, 2.0)) {
                    header = header.child(
                        el().size(13.0, 13.0)
                            .pixels_fit(img.pixels(), SurfaceFit::Fit),
                    );
                }
            } else {
                header = header.child(
                    text("</>")
                        .font(theme::font(10.0, 400.0))
                        .color(theme::FAINT),
                );
            }

            let header = header
                .child(
                    text(label)
                        .font(TextStyle::new(10.5, 400.0).mono())
                        .color(theme::MUTED),
                )
                .child(spacer());

            let code_spans: Vec<Span> = nimbus::highlight::tokenize(&lang, &content)
                .into_iter()
                .map(|(start, end, kind)| {
                    use nimbus::highlight::TokenKind;
                    let sp = Span::new(start, end);
                    match kind {
                        TokenKind::Keyword => sp.color(theme::TOK_KW).weight(500.0),
                        TokenKind::Function => sp.color(theme::TOK_FN),
                        TokenKind::Type => sp.color(theme::TOK_TYPE),
                        TokenKind::String => sp.color(theme::TOK_STR),
                        TokenKind::Number => sp.color(theme::TOK_NUM),
                        TokenKind::Comment => sp.color(theme::TOK_COM).italic(),
                        TokenKind::Operator => sp.color(theme::TOK_OP),
                    }
                })
                .collect();

            let mut code_text = text(content)
                .w_full()
                .wrap()
                .font(TextStyle::new(11.5, 300.0).mono().lh(19.0))
                .color(theme::INK);
            if !code_spans.is_empty() {
                code_text = code_text.spans(code_spans);
            }

            let card = attach_click(
                col()
                    .w_full()
                    .radius(8.0)
                    .clip_rounded(8.0)
                    .fill(theme::CODE_BG)
                    .border(1.0, theme::BORDER)
                    .grid_place(1, 3, 0, 1)
                    .child(header)
                    .child(el().w_full().h(1.0).fill(theme::BORDER_SOFT))
                    .child(el().w_full().padding(14.0).child(code_text)),
                state_mut,
            );

            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(card)
        }
        ParsedBlock::Math(latex) => {
            let content_el = if let Some(rendered) = math_svg::render_latex_svg(&latex, true) {
                let max_w = 420.0_f32;
                let scale = if rendered.width > max_w {
                    max_w / rendered.width
                } else {
                    1.0
                };
                let draw_w = (rendered.width * scale).max(16.0);
                let draw_h = (rendered.height * scale).max(16.0);
                let raster_size = draw_w.max(draw_h);
                if let Some(img) = image_cache.map(|c| c.svg(rendered.bytes, raster_size, 2.0)) {
                    el().w_full().center().py(4.0).child(
                        el().size(draw_w, draw_h)
                            .pixels_fit(img.pixels(), SurfaceFit::Fit),
                    )
                } else {
                    text(nimbus::math::latex_to_unicode(&latex))
                        .w_full()
                        .wrap()
                        .align(Align::Center)
                        .font(theme::font(13.5, 400.0).lh(22.0))
                        .color(theme::INK)
                }
            } else {
                text(nimbus::math::latex_to_unicode(&latex))
                    .w_full()
                    .wrap()
                    .align(Align::Center)
                    .font(theme::font(13.5, 400.0).lh(22.0))
                    .color(theme::INK)
            };

            let card = col()
                .w_full()
                .px(8.0)
                .py(8.0)
                .center()
                .child(content_el);

            let main = attach_click(
                el().w_full().grid_place(1, 3, 0, 1).child(card),
                state_mut,
            );
            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main)
        }
        ParsedBlock::Table {
            headers,
            alignments,
            rows,
        } => {
            let align_for = |c: usize| match alignments
                .get(c)
                .copied()
                .unwrap_or(nimbus::markdown::TableAlign::Left)
            {
                nimbus::markdown::TableAlign::Left => Align::Start,
                nimbus::markdown::TableAlign::Center => Align::Center,
                nimbus::markdown::TableAlign::Right => Align::End,
            };

            let mut header_row = row()
                .w_full()
                .fill(theme::CODE_HDR)
                .px(12.0)
                .py(8.0)
                .gap(10.0);
            for (c, h) in headers.iter().enumerate() {
                header_row = header_row.child(
                    el().grow(1.0).min_w(0.0).child(
                        text(format_cell_text(h))
                            .w_full()
                            .wrap()
                            .align(align_for(c))
                            .font(theme::font(11.5, 600.0).lh(17.0))
                            .color(theme::INK),
                    ),
                );
            }

            let mut table_col = col()
                .w_full()
                .radius(6.0)
                .border(1.0, theme::BORDER_SOFT)
                .fill(theme::CODE_BG)
                .child(header_row);

            for (r_idx, row_cells) in rows.iter().enumerate() {
                table_col = table_col.child(el().w_full().h(1.0).fill(theme::BORDER_SOFT));
                let mut tr = row().w_full().px(12.0).py(7.0).gap(10.0);
                if r_idx % 2 == 1 {
                    tr = tr.fill(theme::CODE_HDR.alpha(0.35));
                }
                for (c, cell) in row_cells.iter().enumerate() {
                    tr = tr.child(
                        el().grow(1.0).min_w(0.0).child(
                            text(format_cell_text(cell))
                                .w_full()
                                .wrap()
                                .align(align_for(c))
                                .font(theme::font(11.5, 300.0).lh(17.0))
                                .color(theme::INK),
                        ),
                    );
                }
                table_col = table_col.child(tr);
            }

            let main = attach_click(
                el().w_full().grid_place(1, 3, 0, 1).child(table_col),
                state_mut,
            );
            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main)
        }
        ParsedBlock::Note(note_text) => {
            let main = attach_click(
                el().w_full()
                    .pl(12.0)
                    .pr(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(
                        text(note_text)
                            .w_full()
                            .wrap()
                            .font(TextStyle::new(12.0, 300.0).mono().italic().lh(19.0))
                            .color(theme::MUTED),
                    ),
                state_mut,
            );
            el().key(format!("blk-row-{idx}"))
                .w_full()
                .equal_columns(5)
                .gap(10.0)
                .child(main)
        }
    }
}

fn attach_inline_math(
    mut t: El,
    inline_math: &[InlineMath],
    offset_shift: usize,
    image_cache: Option<&ImageCache>,
) -> El {
    let Some(cache) = image_cache else {
        return t;
    };
    for m in inline_math {
        if let Some(rendered) = math_svg::render_latex_svg(&m.latex, false) {
            let max_w = 320.0_f32;
            let scale = if rendered.width > max_w {
                max_w / rendered.width
            } else {
                1.0
            };
            let draw_w = (rendered.width * scale).max(6.0);
            let draw_h = (rendered.height * scale).max(10.0);
            let raster_size = draw_w.max(draw_h);
            let img = cache.svg(rendered.bytes, raster_size, 2.0);
            let slot = InlineBox::new(draw_w, draw_h).align(InlineAlign::TextCenter);
            let svg_el = el().pixels_fit(img.pixels(), SurfaceFit::Fit);
            t = t.inline(m.at + offset_shift, slot, svg_el);
        }
    }
    t
}

fn format_cell_text(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('$').and_then(|s| s.strip_suffix('$')) {
        if !inner.is_empty() && !inner.starts_with('$') {
            return nimbus::math::latex_to_unicode(inner);
        }
    }
    trimmed.to_string()
}

fn margin_col(notes: &[String], align_right: bool) -> El {
    let mut c = col().w_full().gap(8.0).px(6.0).pt(3.0);
    for n in notes {
        let stem = el().w(12.0).h(1.0).fill(theme::ACCENT_LINE);
        let dot = el().size(4.5, 4.5).radius(2.5).fill(theme::ACCENT_LINE);
        let connector = if align_right {
            row().pt(5.0).center_y().child(dot).child(stem)
        } else {
            row().pt(5.0).center_y().child(stem).child(dot)
        };

        let mut t = text(n.clone())
            .grow(1.0)
            .min_w(0.0)
            .wrap()
            .font(theme::font(10.5, 300.0).lh(15.0))
            .color(theme::MUTED);
        if align_right {
            t = t.align(Align::End);
        }

        let item = if align_right {
            row().w_full().gap(6.0).child(t).child(connector)
        } else {
            row().w_full().gap(6.0).child(connector).child(t)
        };
        c = c.child(item);
    }
    c
}
