use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use rune::{ImageCache, Tx, Waker};

use crate::components::command_palette::PaletteState;
use crate::components::editor::EditorState;
use crate::components::onboarding::OnboardingState;
use crate::components::prompt_modal::{PromptKind, PromptState};
use crate::components::sidebar::SidebarState;
use crate::workspace::{
    build_site, create_folder, create_note, delete_entry, find_workspace_root,
    init_nimbus_workspace_with_options, publish_site, register_project, rename_entry,
    save_last_workspace,
};

pub struct AppState {
    pub sidebar: SidebarState,
    pub editor: EditorState,
    pub onboarding: OnboardingState,
    pub palette: PaletteState,
    pub prompt: PromptState,
    pub images: Option<ImageCache>,
    pub waker: Option<Waker>,
    pub bg_status: Arc<Mutex<Option<String>>>,
    pub publishing: bool,
    pub status: Option<String>,
}

impl AppState {
    pub fn new_with_file(initial_file: Option<PathBuf>) -> Self {
        let mut sidebar = SidebarState::new();
        if let Some(ref file) = initial_file {
            if let Some(root) = find_workspace_root(file) {
                sidebar.set_root_dir(root);
            } else if let Some(parent) = file.parent() {
                sidebar.set_root_dir(parent.to_path_buf());
                sidebar.is_nimbus = true;
            }
        }
        if sidebar.is_nimbus {
            register_project(&sidebar.root_dir);
        }
        let onboarding = OnboardingState::for_dir(&sidebar.root_dir, !sidebar.is_nimbus);
        let mut editor = EditorState::new();
        if sidebar.is_nimbus {
            editor.workspace_root = Some(sidebar.root_dir.clone());
            editor.refresh_notes();
        }
        if let Some(file) = initial_file {
            if let Some(parent) = file.parent() {
                sidebar.expand_path(parent);
            }
            sidebar.selected = Some(file.clone());
            sidebar.rebuild_tree();
            editor.open_file(file);
        }
        Self {
            sidebar,
            editor,
            onboarding,
            palette: PaletteState::new(),
            prompt: PromptState::new(),
            images: None,
            waker: None,
            bg_status: Arc::new(Mutex::new(None)),
            publishing: false,
            status: None,
        }
    }

    pub fn setup(&mut self, waker: Waker) {
        self.images = Some(ImageCache::new(waker.clone()));
        self.waker = Some(waker);
    }

    pub fn poll(&mut self) -> bool {
        let result = self.bg_status.lock().ok().and_then(|mut g| g.take());
        if let Some(msg) = result {
            self.publishing = false;
            self.status = Some(msg);
            return true;
        }
        false
    }

    pub fn run_publish(&mut self, push: bool) {
        if !self.sidebar.is_nimbus || self.publishing {
            return;
        }
        self.editor.commit_and_save();
        self.publishing = true;
        self.status = Some(if push {
            "Publishing...".to_string()
        } else {
            "Building...".to_string()
        });

        let root = self.sidebar.root_dir.clone();
        let slot = Arc::clone(&self.bg_status);
        let waker = self.waker.clone();

        thread::spawn(move || {
            let outcome = if push {
                publish_site(&root)
            } else {
                build_site(&root)
            };
            let msg = match outcome {
                Ok(ok) => ok,
                Err(err) => err,
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(msg);
            }
            if let Some(w) = waker {
                w();
            }
        });
    }

    pub fn open_file(&mut self, path: PathBuf) {
        self.status = None;
        self.editor.open_file(path);
    }

    pub fn switch_to_project(&mut self, path: PathBuf) {
        self.editor.clear();
        self.sidebar.set_root_dir(path.clone());
        self.editor.workspace_root = Some(path.clone());
        self.editor.refresh_notes();
        if self.sidebar.is_nimbus {
            save_last_workspace(&path);
            register_project(&path);
            self.onboarding.active = false;
        } else {
            self.onboarding.reset_for_dir(&path, true);
        }
        self.status = None;
    }

    pub fn open_folder(&mut self, tx: &mut Tx) {
        self.editor.commit_and_save();
        self.sidebar.open_folder_dialog::<AppState>(tx, |s, path| {
            s.switch_to_project(path);
        });
    }

    pub fn finish_onboarding(&mut self) {
        let dir = self.sidebar.root_dir.clone();
        let opts = self.onboarding.to_options();
        match init_nimbus_workspace_with_options(&dir, &opts) {
            Ok(()) => {
                save_last_workspace(&dir);
                self.sidebar.mark_initialized();
                self.editor.workspace_root = Some(dir.clone());
                self.editor.refresh_notes();
                self.onboarding.active = false;
                self.status = Some("Workspace ready ✓".to_string());
            }
            Err(err) => {
                self.status = Some(format!("Setup failed: {err}"));
            }
        }
    }

    pub fn new_note(&mut self, tx: &mut Tx) {
        if !self.sidebar.is_nimbus {
            return;
        }
        self.editor.commit_and_save();
        let dir = self.sidebar.active_dir();
        match create_note(&dir, "Untitled") {
            Ok(path) => {
                self.sidebar.expand_path(&dir);
                self.sidebar.selected = Some(path.clone());
                self.sidebar.selected_dir = Some(dir);
                self.sidebar.rebuild_tree();
                self.editor.open_file(path);
                self.editor.start_edit_title();
                tx.focus("title-input", false);
                self.status = None;
            }
            Err(err) => {
                self.status = Some(format!("Could not create note: {err}"));
            }
        }
    }

    pub fn commit_title(&mut self, tx: &mut Tx) {
        if let Some(new_path) = self.editor.commit_title_and_focus_body(tx) {
            self.sidebar.selected = Some(new_path);
            self.sidebar.rebuild_tree();
        }
        self.editor.refresh_notes();
    }

    /// The publish pill: a Private/Public toggle with only the default site, else the site
    /// menu.
    pub fn toggle_publish(&mut self) {
        if self.editor.doc.is_none() {
            return;
        }
        if !self.editor.site_names.is_empty() {
            self.editor.site_menu_open = !self.editor.site_menu_open;
            return;
        }
        self.editor.toggle_publish();
        self.after_sites_changed();
    }

    /// Publishes the open note to `site` or stops; `None` makes it private.
    pub fn set_note_site(&mut self, site: Option<&str>, on: bool) {
        if self.editor.doc.is_none() {
            return;
        }
        match site {
            Some(site) => self.editor.set_note_site(site, on),
            None => self.editor.set_note_sites(Vec::new()),
        }
        self.after_sites_changed();
    }

    fn after_sites_changed(&mut self) {
        self.editor.refresh_notes();
        self.sidebar.rebuild_tree();
    }

    pub fn handle_prompt_submit(&mut self, kind: PromptKind, value: String) {
        match kind {
            PromptKind::NewFolder { parent } => match create_folder(&parent, &value) {
                Ok(dir) => {
                    self.sidebar.expand_path(&parent);
                    self.sidebar.selected_dir = Some(dir);
                    self.sidebar.rebuild_tree();
                    self.prompt.close();
                }
                Err(err) => self.prompt.error = Some(err),
            },
            PromptKind::Rename { target } => {
                self.editor.commit_and_save();
                let was_open_exact = self.editor.path.as_ref() == Some(&target);
                let open_inside = self
                    .editor
                    .path
                    .as_ref()
                    .and_then(|p| p.strip_prefix(&target).ok().map(|rel| rel.to_path_buf()));
                match rename_entry(&target, &value) {
                    Ok(new_path) => {
                        self.sidebar.remap_expanded_prefix(&target, &new_path);
                        if let Some(sel) = self.sidebar.selected.clone() {
                            if let Ok(rel) = sel.strip_prefix(&target) {
                                self.sidebar.selected = Some(if rel.as_os_str().is_empty() {
                                    new_path.clone()
                                } else {
                                    new_path.join(rel)
                                });
                            }
                        }
                        if let Some(sel_dir) = self.sidebar.selected_dir.clone() {
                            if let Ok(rel) = sel_dir.strip_prefix(&target) {
                                self.sidebar.selected_dir = Some(if rel.as_os_str().is_empty() {
                                    new_path.clone()
                                } else {
                                    new_path.join(rel)
                                });
                            }
                        }
                        if was_open_exact {
                            self.sidebar.selected = Some(new_path.clone());
                            self.editor.open_file(new_path);
                        } else if let Some(rel) = open_inside {
                            self.editor.path = Some(new_path.join(rel));
                        }
                        self.sidebar.rebuild_tree();
                        self.editor.refresh_notes();
                        self.prompt.close();
                    }
                    Err(err) => self.prompt.error = Some(err),
                }
            }
            PromptKind::ConfirmDelete { target, .. } => match delete_entry(&target) {
                Ok(()) => {
                    if self.editor.path.as_ref().is_some_and(|p| p.starts_with(&target)) {
                        self.editor.path = None;
                        self.editor.doc = None;
                        self.editor.dirty = false;
                    }
                    if self.sidebar.selected.as_ref().is_some_and(|p| p.starts_with(&target)) {
                        self.sidebar.selected = None;
                    }
                    if self
                        .sidebar
                        .selected_dir
                        .as_ref()
                        .is_some_and(|p| p.starts_with(&target))
                    {
                        self.sidebar.selected_dir = None;
                    }
                    self.sidebar.rebuild_tree();
                    self.editor.refresh_notes();
                    self.prompt.close();
                }
                Err(err) => self.prompt.error = Some(err),
            },
        }
    }
}
