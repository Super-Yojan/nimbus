use rune::{Cx, El, GridTrack, SystemMaterial, Tx, col, el, row, text};

use crate::actions::{Action, commands, run_action};
use crate::components::command_palette::command_palette;
use crate::components::home::home_view;
use crate::components::editor::{
    EditorCommand, EditorStyle, editor_canvas, editor_subheader, editor_title,
};
use crate::components::onboarding::onboarding_view;
use crate::components::prompt_modal::prompt_modal;
use crate::components::sidebar::{sidebar, sidebar_brand, sidebar_toggle};
use crate::components::site_menu::site_menu;
use crate::components::status_tray::status_tray;
use crate::components::wiki_popup::wiki_overlays;
use crate::state::AppState;
use crate::theme;

pub fn app_shell(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let drag_bar = el()
        .key("drag-bar")
        .w_full()
        .h_full()
        .window_drag()
        .grid_place(0, 8, 0, 1);

    let title_cell = editor_title(
        &s.editor,
        |s: &mut AppState| &mut s.editor,
        |s: &mut AppState, tx: &mut Tx| s.commit_title(tx),
    )
    .grid_place(3, 3, 0, 1);

    let subhdr_cell = editor_subheader(
        &s.editor,
        |s: &mut AppState| &mut s.editor,
        |s: &mut AppState| s.toggle_publish(),
    )
    .grid_place(3, 3, 1, 1);

    let cmd_cell = row()
        .key("hdr-cmd")
        .w_full()
        .h_full()
        .center_y()
        .justify_end()
        .grid_place(7, 1, 0, 1)
        .child(
            el().key("cmd-k-btn")
                .role("button")
                .label("Command Palette")
                .focusable(true)
                .px(8.0)
                .py(3.0)
                .radius(4.0)
                .hover_fill(theme::INK.alpha(0.06))
                .on_press(|s: &mut AppState| {
                    s.editor.commit_and_save();
                    s.palette.open();
                })
                .child(
                    text("⌘K")
                        .font(theme::font(11.0, 400.0))
                        .color(theme::FAINT),
                ),
        );

    let show_onboarding = !s.sidebar.is_nimbus || s.onboarding.active;
    // Until a note is open the note list sits centred as the home page; after that it lives
    // in the sidebar.
    let on_home = !show_onboarding && s.editor.path.is_none();
    let show_sidebar = s.sidebar.open && !on_home;
    let is_split = !show_onboarding
        && !on_home
        && s.editor.style == EditorStyle::Continuous
        && s.editor.split_preview;

    let main_area = if on_home {
        home_view(
            &s.editor.notes,
            &s.editor.site_author,
            !s.editor.site_names.is_empty(),
            |s: &mut AppState, path, tx: &mut Tx| run_action(s, Action::OpenFile(path), tx),
        )
        .grid_place(0, 8, 1, 3)
    } else if !show_onboarding {
        let canvas = editor_canvas(
            &s.editor,
            &s.sidebar.root_dir,
            s.images.as_ref(),
            |s: &mut AppState| &mut s.editor,
            |s: &mut AppState, tx: &mut Tx| s.commit_title(tx),
            |s: &mut AppState| s.toggle_publish(),
            |s: &mut AppState, cmd, tx: &mut Tx| match cmd {
                EditorCommand::OpenPalette => {
                    s.editor.commit_and_save();
                    s.palette.open();
                }
                EditorCommand::OpenFileSearch => {
                    s.editor.commit_and_save();
                    s.palette.open_files();
                }
                EditorCommand::ToggleSidebar => {
                    s.sidebar.toggle();
                    s.editor.focus_editor(tx);
                }
                EditorCommand::OpenNote(path) => run_action(s, Action::OpenFile(path), tx),
                EditorCommand::Notify(msg) => s.status = Some(msg),
            },
        );
        if is_split {
            canvas.grid_place(2, 6, 1, 3)
        } else {
            canvas.grid_place(2, 5, 2, 2)
        }
    } else {
        onboarding_view(
            &s.onboarding,
            &s.sidebar.root_dir,
            |s: &mut AppState| &mut s.onboarding,
            |s: &mut AppState, tx: &mut Tx| s.open_folder(tx),
            |s: &mut AppState| s.finish_onboarding(),
            |s: &mut AppState| s.onboarding.active = false,
        )
        .grid_place(2, 5, 1, 3)
    };

    let toggle_cell =
        row()
            .key("ftr-toggle")
            .w_full()
            .h_full()
            .items_end()
            .grid_place(2, 1, 3, 1)
            .child(row().h(28.0).center_y().child(sidebar_toggle(
                |s: &mut AppState, tx: &mut Tx| {
                    s.sidebar.toggle();
                    s.editor.focus_editor(tx);
                },
            )));

    let col_tracks = if show_sidebar {
        [GridTrack::new(0.0, 1.0); 8]
    } else {
        [
            GridTrack::fixed(0.0),
            GridTrack::fixed(0.0),
            GridTrack::new(0.0, 1.0),
            GridTrack::new(0.0, 1.0),
            GridTrack::new(0.0, 1.0),
            GridTrack::new(0.0, 1.0),
            GridTrack::new(0.0, 1.0),
            GridTrack::new(0.0, 1.0),
        ]
    };

    let mut app_grid = el()
        .key("app-grid")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(theme::GLASS_TINT)
        .pl(10.0)
        .pr(10.0)
        .pt(20.0)
        .pb(20.0)
        .gap(10.0)
        .grid_columns(&col_tracks)
        .grid_rows(&[
            GridTrack::fixed(24.0),
            GridTrack::fixed(32.0),
            GridTrack::fixed(12.0),
            GridTrack::new(0.0, 1.0),
        ])
        .child(drag_bar)
        .child(cmd_cell)
        .child(main_area);

    if !on_home {
        app_grid = app_grid.child(toggle_cell);
    }

    if !is_split && !show_onboarding && !on_home {
        app_grid = app_grid.child(title_cell).child(subhdr_cell);
    }

    if show_sidebar {
        app_grid = app_grid
            .child(sidebar_brand("Nimbus").grid_place(0, 2, 0, 1))
            .child(
                sidebar(
                    &s.sidebar,
                    s.images.as_ref(),
                    |s: &mut AppState| &mut s.sidebar,
                    |s: &mut AppState, path, tx: &mut Tx| {
                        s.open_file(path);
                        s.editor.focus_editor(tx);
                    },
                    |s: &mut AppState, tx: &mut Tx| s.new_note(tx),
                    |s: &mut AppState, tx: &mut Tx| s.open_folder(tx),
                )
                .grid_place(0, 2, 1, 3),
            );
    }

    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(theme::BG)
        .system_material(SystemMaterial::Glass)
        .child(app_grid);

    let vim_mode_label = s.editor.vim_mode_label();
    if let Some(tray) = status_tray(
        s.status.as_deref(),
        s.editor.vim_enabled,
        &vim_mode_label,
        s.editor.vim.is_insert(),
        |s: &mut AppState, tx: &mut Tx| {
            s.editor.toggle_vim_mode();
            s.editor.focus_editor(tx);
        },
    ) {
        root = root.child(tray);
    }

    if !show_onboarding && !on_home {
        for el in site_menu(
            &s.editor,
            |s: &mut AppState, site: Option<String>, on, _tx: &mut Tx| {
                s.set_note_site(site.as_deref(), on)
            },
            |s: &mut AppState, tx: &mut Tx| {
                s.editor.site_menu_open = false;
                s.editor.focus_editor(tx);
            },
        ) {
            root = root.child(el);
        }
    }

    if !show_onboarding && !s.palette.open && !s.prompt.is_open() {
        let caret = s.editor.active_field_key().and_then(|key| cx.caret(&key));
        for overlay in wiki_overlays(&s.editor, caret, |s: &mut AppState| &mut s.editor) {
            root = root.child(overlay);
        }
    }

    if s.palette.open {
        let cmds = commands(s);
        root = root.child(command_palette(
            &s.palette,
            &cmds,
            |s: &mut AppState| &mut s.palette,
            run_action,
            |s: &mut AppState, tx: &mut Tx| s.editor.focus_editor(tx),
        ));
    }

    if let Some(modal) = prompt_modal(
        &s.prompt,
        |s: &mut AppState| &mut s.prompt,
        |s: &mut AppState, kind, value| s.handle_prompt_submit(kind, value),
    ) {
        root = root.child(modal);
    }

    root
}
