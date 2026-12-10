//! Nimbus Desktop — native Rune notebook & editorial workspace.
//!
//! Run interactively:
//!   cargo run --manifest-path gui/Cargo.toml

#![forbid(unsafe_code)]

mod actions;
mod components;
mod devicons;
mod document;
mod math_svg;
mod state;
mod theme;
mod vim;
mod wiki;
mod workspace;

use std::path::PathBuf;
use std::sync::OnceLock;

use rune::{App, AppSpec, MacWindowOptions, WindowOptions};

use actions::on_key_capture;
use components::shell::app_shell;
use state::AppState;

static INITIAL_OPEN: OnceLock<PathBuf> = OnceLock::new();

fn init_state() -> AppState {
    AppState::new_with_file(INITIAL_OPEN.get().cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(first) = args.first().map(String::as_str) {
        if matches!(
            first,
            "init" | "build" | "serve" | "clean" | "help" | "-h" | "--help"
        ) {
            if let Err(err) = nimbus::run_cli(&args) {
                eprintln!("error: {err}");
                std::process::exit(1);
            }
            return;
        }
    }

    let mut open_file: Option<PathBuf> = None;
    let mut rune_args: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--open" && i + 1 < args.len() {
            open_file = Some(PathBuf::from(&args[i + 1]));
            i += 2;
        } else {
            rune_args.push(args[i].clone());
            i += 1;
        }
    }

    if let Some(path) = open_file {
        let _ = INITIAL_OPEN.set(path);
    }

    rune::prewarm_gpu();
    let spec = AppSpec::<AppState> {
        families: (theme::FONT_FAMILY, theme::FONT_FAMILY),
        setup: Some(|s, w| s.setup(w)),
        poll: Some(|s, _, _| s.poll()),
        ..AppSpec::new("Nimbus", (1280.0, 960.0), init_state, app_shell)
    };

    let mut app = App::new(spec)
        .window_options(WindowOptions::default().transparent(true))
        .macos_window(MacWindowOptions::default().show_title(false))
        .on_key_capture(on_key_capture);
    if !rune_args.is_empty() {
        app = app.args(rune_args);
    }
    app.run();
}
