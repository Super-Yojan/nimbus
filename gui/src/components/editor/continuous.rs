use std::path::{Path, PathBuf};

use rune::{
    CaretStyle, ClipboardContent, El, ImageCache, KeyEvent, ScrollSpec, TextStyle, Tx, col, el, row,
    spacer, text, text_input,
};

use super::blocks::{BlockRenderCtx, render_formatted_block};
use super::header::{editor_subheader, editor_title};
use super::wiki::attach_field_wiki_links;
use super::{EditorCommand, EditorState, EditorStyle};
use crate::document::Document;
use crate::theme;
use crate::workspace::is_image_file;

pub fn editor_canvas<S, FState, FCommit, FPub, FCmd>(
    state: &EditorState,
    workspace_root: &Path,
    image_cache: Option<&ImageCache>,
    state_mut: FState,
    on_title_committed: FCommit,
    on_toggle_publish: FPub,
    on_command: FCmd,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCommit: Fn(&mut S, &mut Tx) + Clone + 'static,
    FPub: Fn(&mut S) + Clone + 'static,
    FCmd: Fn(&mut S, EditorCommand, &mut Tx) + Clone + 'static,
{
    if let Some(err) = &state.error {
        return col().key("editor-error").w_full().h_full().center().child(
            text(err.clone())
                .font(TextStyle::new(12.0, 400.0).mono())
                .color(theme::DANGER),
        );
    }

    let Some(doc) = &state.doc else {
        return col().key("editor-empty").w_full().h_full().center().child(
            text("Select a note or press ⌘N to create one")
                .font(TextStyle::new(12.0, 400.0).mono())
                .color(theme::FAINT),
        );
    };

    let note_path = state.path.as_deref().unwrap_or(workspace_root);

    let inner = if state.style == EditorStyle::Continuous {
        render_continuous_editor(
            state,
            doc,
            note_path,
            workspace_root,
            image_cache,
            state_mut.clone(),
            on_title_committed,
            on_toggle_publish,
            on_command,
        )
    } else {
        let mut stack = col().key("editor-blocks").w_full().pb(72.0).gap(14.0);

        for (idx, raw_block) in doc.blocks.iter().enumerate() {
            let block_el = if state.editing_block == Some(idx) {
                render_editing_block(
                    idx,
                    state,
                    workspace_root,
                    state_mut.clone(),
                    on_command.clone(),
                )
            } else {
                render_formatted_block(
                    idx,
                    raw_block,
                    BlockRenderCtx {
                        note_path,
                        workspace_root,
                        image_cache,
                        links: state.link_view(),
                        state_mut: state_mut.clone(),
                        editable: true,
                        on_command: on_command.clone(),
                    },
                )
            };
            stack = stack.child(block_el);
        }

        let s_append = state_mut.clone();
        let tail_click = el()
            .key("editor-tail")
            .w_full()
            .min_h(160.0)
            .grow(1.0)
            .on_press(move |s: &mut S| s_append(s).append_and_edit_block());

        stack = stack.child(tail_click);

        col()
            .key("canvas")
            .w_full()
            .h_full()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(stack)
    };

    let ws_drop = workspace_root.to_path_buf();
    let s_hover = state_mut.clone();
    let s_drop = state_mut;

    let mut drop_zone = col()
        .key("editor-drop-zone")
        .w_full()
        .h_full()
        .min_h(0.0)
        .accepts_files(is_image_file)
        .on_drop_hover(move |s: &mut S, hovering: bool, _| {
            s_hover(s).drop_hover = hovering;
        })
        .on_drop_files(move |s: &mut S, files: &[PathBuf], _| {
            s_drop(s).handle_drop_files(files, &ws_drop);
        });

    if state.drop_hover {
        drop_zone = drop_zone
            .border(1.5, theme::ACCENT.alpha(0.6))
            .radius(6.0)
            .child(
                row()
                    .key("drop-banner")
                    .w_full()
                    .py(6.0)
                    .center()
                    .fill(theme::ACCENT.alpha(0.08))
                    .child(
                        text("Drop image to insert")
                            .font(TextStyle::new(11.5, 400.0).mono())
                            .color(theme::ACCENT),
                    ),
            );
    }

    drop_zone.child(inner)
}

fn render_continuous_editor<S, FState, FCommit, FPub, FCmd>(
    state: &EditorState,
    doc: &Document,
    note_path: &Path,
    workspace_root: &Path,
    image_cache: Option<&ImageCache>,
    state_mut: FState,
    on_title_committed: FCommit,
    on_toggle_publish: FPub,
    on_command: FCmd,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCommit: Fn(&mut S, &mut Tx) + Clone + 'static,
    FPub: Fn(&mut S) + Clone + 'static,
    FCmd: Fn(&mut S, EditorCommand, &mut Tx) + Clone + 'static,
{
    let s_edit = state_mut.clone();
    let s_change = state_mut.clone();
    let s_sel = state_mut.clone();
    let s_paste = state_mut.clone();
    let s_key = state_mut.clone();
    let ws_paste = workspace_root.to_path_buf();
    let key_cmd = on_command.clone();

    let mut field = text_input(
        &state.body_edit,
        TextStyle::new(13.5, 300.0).mono().lh(22.5),
    )
    .key("continuous-editor")
    .label("Markdown editor")
    .return_inserts_newline(true)
    .reveal_caret_on_focus(true)
    .w_full()
    .min_h(480.0)
    .color(theme::INK)
    .placeholder("Start writing in Markdown...", theme::FAINT)
    .on_edit(move |s: &mut S| &mut s_edit(s).body_edit)
    .on_input_change(move |s: &mut S, _| {
        let e = s_change(s);
        e.sync_doc_from_body();
        e.refresh_completion();
    })
    .on_input_selection(move |s: &mut S, _| {
        let e = s_sel(s);
        e.on_continuous_selection_change();
        e.refresh_completion();
    })
    .on_input_paste(move |s: &mut S, content: &ClipboardContent, _| {
        s_paste(s).handle_paste(content, &ws_paste)
    })
    .on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
        let (handled, cmd) = s_key(s).handle_continuous_key(ev);
        if let Some(cmd) = cmd {
            key_cmd(s, cmd, tx);
        }
        handled
    });

    field = apply_vim_caret_style(field, state);
    field = attach_field_wiki_links(field, &state.body_edit.text, state, &state_mut, &on_command);

    if !state.split_preview {
        let editor_pane = col()
            .key("continuous-single")
            .w_full()
            .pb(72.0)
            .grid_place(1, 3, 0, 1)
            .child(field);

        let grid = el().w_full().equal_columns(5).gap(10.0).child(editor_pane);

        return col()
            .key("canvas")
            .w_full()
            .h_full()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(grid);
    }

    let left_header = col()
        .key("split-left-hdr")
        .w_full()
        .items_center()
        .gap(6.0)
        .pb(18.0)
        .child(
            el().w_full()
                .h(24.0)
                .child(editor_title(state, state_mut.clone(), on_title_committed)),
        )
        .child(
            el().w_full()
                .h(24.0)
                .child(editor_subheader(state, state_mut.clone(), on_toggle_publish)),
        );

    let left_pane = col()
        .key("split-editor")
        .grow(1.0)
        .h_full()
        .min_h(0.0)
        .pr(16.0)
        .child(left_header)
        .child(
            col()
                .key("split-editor-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .pb(72.0)
                .scroll(ScrollSpec::default())
                .child(field),
        );

    let preview_title = if doc.frontmatter.title.trim().is_empty() {
        "Untitled".to_string()
    } else {
        doc.frontmatter.title.clone()
    };
    let preview_date = nimbus::markdown::format_date(&doc.frontmatter.date);
    let preview_author = state.site_author.clone();

    let mut preview_stack = col()
        .key("split-preview-blocks")
        .w_full()
        .pt(12.0)
        .pb(72.0)
        .gap(18.0);

    if !preview_author.trim().is_empty() {
        let author_row = el()
            .key("preview-author-row")
            .w_full()
            .equal_columns(5)
            .gap(10.0)
            .pb(12.0)
            .child(
                el().w_full()
                    .px(4.0)
                    .grid_place(1, 3, 0, 1)
                    .child(
                        text(preview_author)
                            .font(TextStyle::new(13.5, 300.0).mono())
                            .color(theme::INK),
                    ),
            );
        preview_stack = preview_stack.child(author_row);
    }

    let mut title_line = row()
        .w_full()
        .px(4.0)
        .gap(12.0)
        .center_y()
        .grid_place(1, 3, 0, 1)
        .child(
            text(preview_title)
                .font(TextStyle::new(13.5, 700.0).mono())
                .color(theme::INK),
        )
        .child(spacer());

    if !preview_date.trim().is_empty() {
        title_line = title_line.child(
            text(preview_date)
                .font(TextStyle::new(11.5, 300.0).mono())
                .color(theme::MUTED),
        );
    }

    let title_row = el()
        .key("preview-title-row")
        .w_full()
        .equal_columns(5)
        .gap(10.0)
        .pb(12.0)
        .child(title_line);

    preview_stack = preview_stack.child(title_row);

    for (idx, raw_block) in doc.blocks.iter().enumerate() {
        preview_stack =
            preview_stack.child(render_formatted_block(
                idx,
                raw_block,
                BlockRenderCtx {
                    note_path,
                    workspace_root,
                    image_cache,
                    links: state.link_view(),
                    state_mut: state_mut.clone(),
                    editable: false,
                    on_command: on_command.clone(),
                },
            ));
    }

    let right_pane = col()
        .key("split-preview")
        .grow(1.0)
        .h_full()
        .min_h(0.0)
        .pl(16.0)
        .scroll(ScrollSpec::default())
        .child(preview_stack);

    row()
        .key("canvas-split")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(left_pane)
        .child(el().w(1.0).h_full().fill(theme::BORDER_SOFT))
        .child(right_pane)
}

fn render_editing_block<S, FState, FCmd>(
    idx: usize,
    state: &EditorState,
    workspace_root: &Path,
    state_mut: FState,
    on_command: FCmd,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut EditorState + Clone + 'static,
    FCmd: Fn(&mut S, EditorCommand, &mut Tx) + Clone + 'static,
{
    let s_edit = state_mut.clone();
    let s_change = state_mut.clone();
    let s_sel = state_mut.clone();
    let s_paste = state_mut.clone();
    let s_key = state_mut.clone();
    let ws_paste = workspace_root.to_path_buf();
    let key_cmd = on_command.clone();

    let mut field = text_input(
        &state.block_edit,
        TextStyle::new(13.5, 300.0).mono().lh(22.5),
    )
    .key(format!("block-edit-{idx}"))
    .label("Edit markdown block")
    .return_inserts_newline(true)
    .reveal_caret_on_focus(true)
    .w_full()
    .min_h(22.0)
    .color(theme::INK)
    .placeholder(
        "Type here... (Enter for new block, Shift+Enter for newline)",
        theme::FAINT,
    )
    .on_edit(move |s: &mut S| &mut s_edit(s).block_edit)
    .on_input_change(move |s: &mut S, _| {
        let e = s_change(s);
        e.sync_active_block();
        e.refresh_completion();
    })
    .on_input_selection(move |s: &mut S, _| {
        let e = s_sel(s);
        e.on_block_selection_change();
        e.refresh_completion();
    })
    .on_input_paste(move |s: &mut S, content: &ClipboardContent, _| {
        s_paste(s).handle_paste(content, &ws_paste)
    })
    .on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
        let (handled, cmd) = s_key(s).handle_block_key(idx, ev);
        if let Some(cmd) = cmd {
            key_cmd(s, cmd, tx);
        }
        handled
    });

    field = apply_vim_caret_style(field, state);
    field = attach_field_wiki_links(field, &state.block_edit.text, state, &state_mut, &on_command);

    let is_vim_normal = state.vim_enabled && state.vim.is_normal();

    let mut edit_row = row()
        .w_full()
        .px(4.0)
        .py(2.0)
        .gap(8.0)
        .grid_place(1, 3, 0, 1);

    if is_vim_normal {
        edit_row = edit_row.child(el().w(2.0).h_full().radius(1.0).fill(theme::INK));
    }

    edit_row = edit_row.child(field);

    el().key(format!("blk-row-{idx}"))
        .w_full()
        .equal_columns(5)
        .gap(10.0)
        .child(edit_row)
}

fn apply_vim_caret_style(field: El, state: &EditorState) -> El {
    if state.vim_enabled && state.vim.is_normal() {
        field
            .read_only(true)
            .selection_color(theme::INK.alpha(0.28))
            .caret_style(CaretStyle {
                width: 7.5,
                inset: 2.0,
                radius: 1.5,
                pulse: None,
            })
            .caret_color(theme::INK.alpha(0.28))
            .caret_blink(false)
    } else {
        field
            .read_only(false)
            .selection_color(theme::INK.alpha(0.16))
            .caret_style(CaretStyle::default())
            .caret_color(theme::INK)
            .caret_blink(true)
    }
}
