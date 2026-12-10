use std::path::PathBuf;

use rune::{Key, KeyEvent, Tx};

use crate::components::command_palette::{Command, PaletteMode};
use crate::components::editor::{EditorStyle, WikiKey};
use crate::state::AppState;
use crate::workspace::{install_cli_symlink, list_all_notes, load_projects};

#[derive(Clone)]
pub enum Action {
    NewNote,
    NewFolder,
    RenameSelected,
    DeleteSelected,
    TogglePublish,
    /// Publish the open note to this site (`true`) or stop (`false`).
    SetNoteSite(String, bool),
    MakeNotePrivate,
    ToggleEditorStyle,
    ToggleSplitPreview,
    ToggleVimMode,
    SaveNote,
    FormatTables,
    BuildSite,
    PublishSite,
    SaveAndQuit,
    Quit,
    OpenFolder,
    OpenFile(PathBuf),
    SwitchProject(PathBuf),
    OpenProjectSwitcher,
    RunOnboarding,
    SearchFiles,
    InstallCli,
    ToggleSidebar,
}

pub fn commands(s: &AppState) -> Vec<Command<Action>> {
    if s.palette.mode == PaletteMode::Projects {
        let mut items: Vec<Command<Action>> = load_projects()
            .into_iter()
            .map(|dir| {
                let name = dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Project")
                    .to_string();
                let hint = if dir == s.sidebar.root_dir {
                    "active".to_string()
                } else {
                    dir.display().to_string()
                };
                Command::new(name, hint, Action::SwitchProject(dir))
            })
            .collect();
        items.push(Command::new("Open / Add Folder...", "⌘O", Action::OpenFolder));
        return items;
    }

    if s.palette.mode == PaletteMode::Files {
        if !s.sidebar.is_nimbus {
            return Vec::new();
        }
        return list_all_notes(&s.sidebar.root_dir)
            .into_iter()
            .map(|(rel, path)| Command::new(rel, ".md", Action::OpenFile(path)))
            .collect();
    }

    let mut cmds = Vec::new();
    if s.sidebar.is_nimbus {
        cmds.push(
            Command::new("Build & Publish Site", ":publish  ⌘⇧P", Action::PublishSite)
                .with_alias("publish"),
        );
        cmds.push(Command::new("Build Site", ":build", Action::BuildSite).with_alias("build"));
        cmds.push(Command::new("Search Files...", "⌘P", Action::SearchFiles));
        cmds.push(Command::new("New Note", "⌘N", Action::NewNote));
        cmds.push(Command::new("New Folder...", "", Action::NewFolder));
        if s.sidebar.active_target().is_some() {
            cmds.push(Command::new("Rename Selected...", "", Action::RenameSelected));
            cmds.push(Command::new("Delete Selected...", "", Action::DeleteSelected));
        }
        if let Some(doc) = &s.editor.doc {
            let sites = &doc.frontmatter.sites;
            if s.editor.site_names.is_empty() {
                let label = if doc.frontmatter.is_published() {
                    "Make Note Private"
                } else {
                    "Make Note Public"
                };
                cmds.push(Command::new(label, "", Action::TogglePublish));
            } else {
                for (name, title) in &s.editor.site_titles {
                    let on = sites.contains(name);
                    let label = if on {
                        format!("Stop Publishing to {title} ({name})")
                    } else {
                        format!("Publish to {title} ({name})")
                    };
                    cmds.push(Command::new(label, "", Action::SetNoteSite(name.clone(), !on)));
                }
                if !sites.is_empty() {
                    cmds.push(Command::new("Make Note Private", "", Action::MakeNotePrivate));
                }
            }
            cmds.push(Command::new("Save Note", ":w  ⌘S", Action::SaveNote).with_alias("w"));
            cmds.push(Command::new("Format Tables", "", Action::FormatTables));
            cmds.push(
                Command::new("Save & Quit", ":wq", Action::SaveAndQuit).with_alias("wq"),
            );
        }
    }
    let style_label = match s.editor.style {
        EditorStyle::Blocks => "Editor: Switch to Continuous",
        EditorStyle::Continuous => "Editor: Switch to Notion Blocks",
    };
    cmds.push(Command::new(style_label, "", Action::ToggleEditorStyle));
    let split_label = if s.editor.style == EditorStyle::Continuous && s.editor.split_preview {
        "Close Split Preview"
    } else {
        "Open Split Preview"
    };
    cmds.push(Command::new(split_label, "⌘\\", Action::ToggleSplitPreview));
    let vim_label = if s.editor.vim_enabled {
        "Disable Vim Keybindings"
    } else {
        "Enable Vim Keybindings"
    };
    cmds.push(Command::new(vim_label, "", Action::ToggleVimMode));
    cmds.push(Command::new("Switch Project...", "", Action::OpenProjectSwitcher));
    cmds.push(Command::new("Open Folder...", "⌘O", Action::OpenFolder));
    cmds.push(Command::new("Setup Walkthrough...", "", Action::RunOnboarding));
    cmds.push(Command::new("Install 'nimbus' CLI Command", "", Action::InstallCli));
    cmds.push(Command::new("Toggle Sidebar", "⌘B", Action::ToggleSidebar));
    cmds.push(Command::new("Quit", ":q", Action::Quit).with_alias("q"));
    cmds
}

pub fn run_action(s: &mut AppState, action: Action, tx: &mut Tx) {
    match action {
        Action::NewNote => s.new_note(tx),
        Action::NewFolder => {
            if s.sidebar.is_nimbus {
                let dir = s.sidebar.active_dir();
                s.prompt.open_new_folder(dir);
            }
        }
        Action::RenameSelected => {
            if let Some(target) = s.sidebar.active_target() {
                s.prompt.open_rename(target);
            }
        }
        Action::DeleteSelected => {
            if let Some(target) = s.sidebar.active_target() {
                s.prompt.open_delete(target);
            }
        }
        Action::TogglePublish => {
            s.toggle_publish();
            s.editor.focus_editor(tx);
        }
        Action::SetNoteSite(site, on) => {
            s.set_note_site(Some(&site), on);
            s.editor.focus_editor(tx);
        }
        Action::MakeNotePrivate => {
            s.set_note_site(None, false);
            s.editor.focus_editor(tx);
        }
        Action::ToggleEditorStyle => {
            s.editor.toggle_style();
            s.status = Some(match s.editor.style {
                EditorStyle::Blocks => "Notion Blocks editor".to_string(),
                EditorStyle::Continuous => "Continuous Markdown editor".to_string(),
            });
            s.editor.focus_editor(tx);
        }
        Action::ToggleSplitPreview => {
            s.editor.toggle_split_preview();
            s.editor.focus_editor(tx);
        }
        Action::ToggleVimMode => {
            s.editor.toggle_vim_mode();
            s.status = Some(if s.editor.vim_enabled {
                "Vim keybindings enabled".to_string()
            } else {
                "Vim keybindings disabled".to_string()
            });
            s.editor.focus_editor(tx);
        }
        Action::SaveNote => {
            if s.editor.save_now() {
                s.sidebar.rebuild_tree();
                s.status = Some("Saved".to_string());
            }
            s.editor.focus_editor(tx);
        }
        Action::FormatTables => {
            if s.editor.format_tables() {
                s.editor.save_now();
                s.status = Some("Formatted tables".to_string());
            } else {
                s.status = Some("Tables already formatted".to_string());
            }
            s.editor.focus_editor(tx);
        }
        Action::BuildSite => {
            s.run_publish(false);
            s.editor.focus_editor(tx);
        }
        Action::PublishSite => {
            s.run_publish(true);
            s.editor.focus_editor(tx);
        }
        Action::SaveAndQuit => {
            s.editor.save_now();
            tx.quit();
        }
        Action::Quit => {
            tx.quit();
        }
        Action::OpenFolder => s.open_folder(tx),
        Action::SwitchProject(dir) => {
            s.switch_to_project(dir);
            s.editor.focus_editor(tx);
        }
        Action::OpenProjectSwitcher => {
            s.editor.commit_and_save();
            s.palette.open_projects();
        }
        Action::RunOnboarding => {
            let dir = s.sidebar.root_dir.clone();
            s.onboarding.reset_for_dir(&dir, true);
        }
        Action::OpenFile(path) => {
            if let Some(parent) = path.parent() {
                s.sidebar.expand_path(parent);
                s.sidebar.selected_dir = Some(parent.to_path_buf());
            }
            s.sidebar.selected = Some(path.clone());
            s.sidebar.rebuild_tree();
            s.open_file(path);
            s.editor.focus_editor(tx);
        }
        Action::SearchFiles => {
            s.editor.commit_and_save();
            s.palette.open_files();
        }
        Action::InstallCli => {
            s.status = Some(match install_cli_symlink() {
                Ok(msg) => msg,
                Err(err) => err,
            });
            s.editor.focus_editor(tx);
        }
        Action::ToggleSidebar => {
            s.sidebar.toggle();
            s.editor.focus_editor(tx);
        }
    }
}

pub fn on_key_capture(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.editor.site_menu_open && ev.key == Key::Escape {
        s.editor.site_menu_open = false;
        s.editor.focus_editor(tx);
        return true;
    }
    if !s.palette.open && !s.prompt.is_open() {
        match s.editor.handle_wiki_key(ev, tx) {
            WikiKey::Pass => {}
            WikiKey::Handled => return true,
            WikiKey::Open(path) => {
                run_action(s, Action::OpenFile(path), tx);
                return true;
            }
            WikiKey::Failed(msg) => {
                s.status = Some(msg);
                return true;
            }
        }
    }
    if ev.key == Key::Escape {
        if s.prompt.is_open() {
            s.prompt.close();
            return true;
        }
        if s.palette.open {
            s.palette.close();
            s.editor.focus_editor(tx);
            return true;
        }
        if s.onboarding.active && s.sidebar.is_nimbus {
            s.onboarding.active = false;
            s.editor.focus_editor(tx);
            return true;
        }
        if s.editor.is_editing() {
            if s.editor.editing_title {
                s.commit_title(tx);
            } else if s.editor.should_vim_escape_to_normal() {
                s.editor.vim_escape_to_normal();
            } else if s.editor.style == EditorStyle::Blocks || s.editor.editing_date {
                s.editor.commit_and_save();
            }
            return true;
        }
    }
    if ev.is_command('k') {
        s.editor.commit_and_save();
        s.palette.toggle();
        return true;
    }
    if ev.is_command('p') {
        if ev.mods.shift {
            s.run_publish(true);
        } else {
            s.editor.commit_and_save();
            s.palette.open_files();
        }
        return true;
    }
    if ev.is_command('b') {
        s.sidebar.toggle();
        return true;
    }
    if ev.is_command('\\') {
        s.editor.toggle_split_preview();
        return true;
    }
    if ev.is_command('o') {
        s.open_folder(tx);
        return true;
    }
    if ev.is_command('n') {
        s.new_note(tx);
        return true;
    }
    if ev.is_command('s') {
        if s.editor.save_now() {
            s.sidebar.rebuild_tree();
            s.editor.refresh_notes();
            s.status = Some("Saved".to_string());
        }
        return true;
    }
    false
}
