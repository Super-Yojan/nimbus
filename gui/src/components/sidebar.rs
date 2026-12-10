use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use rune::{
    El, FileDialogOptions, ImageCache, ScrollSpec, TextStyle, Transition, Tx, col, el, row, spacer,
    text,
};

use crate::components::list::{ListIcon, ListItem, list};
use crate::theme;
use crate::workspace::{
    is_ignored_dir, is_nimbus_workspace, is_note_published, load_last_workspace,
};

struct TreeEntry {
    path: PathBuf,
    name: String,
    is_dir: bool,
    published: bool,
    depth: usize,
    expanded: bool,
}

pub struct SidebarState {
    pub open: bool,
    pub root_dir: PathBuf,
    pub is_nimbus: bool,
    expanded: HashSet<PathBuf>,
    entries: Vec<TreeEntry>,
    pub selected: Option<PathBuf>,
    pub selected_dir: Option<PathBuf>,
}

impl SidebarState {
    pub fn new() -> Self {
        let root_dir = load_last_workspace()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let is_nimbus = is_nimbus_workspace(&root_dir);
        let mut s = Self {
            open: true,
            root_dir,
            is_nimbus,
            expanded: HashSet::new(),
            entries: Vec::new(),
            selected: None,
            selected_dir: None,
        };
        if s.is_nimbus {
            s.rebuild_tree();
        }
        s
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub fn set_root_dir(&mut self, dir: PathBuf) {
        self.is_nimbus = is_nimbus_workspace(&dir);
        self.root_dir = dir;
        self.expanded.clear();
        self.selected = None;
        self.selected_dir = None;
        self.entries.clear();
        if self.is_nimbus {
            self.rebuild_tree();
        }
    }

    pub fn mark_initialized(&mut self) {
        self.is_nimbus = true;
        self.rebuild_tree();
    }

    pub fn rebuild_tree(&mut self) {
        self.entries.clear();
        if self.is_nimbus {
            collect_tree(&self.root_dir, 0, &self.expanded, &mut self.entries);
        }
    }

    pub fn expand_path(&mut self, dir: &Path) {
        for anc in dir.ancestors() {
            self.expanded.insert(anc.to_path_buf());
            if anc == self.root_dir {
                break;
            }
        }
    }

    pub fn remap_expanded_prefix(&mut self, old: &Path, new: &Path) {
        let updated: HashSet<PathBuf> = self
            .expanded
            .drain()
            .map(|p| match p.strip_prefix(old) {
                Ok(rel) if rel.as_os_str().is_empty() => new.to_path_buf(),
                Ok(rel) => new.join(rel),
                Err(_) => p,
            })
            .collect();
        self.expanded = updated;
    }

    pub fn active_dir(&self) -> PathBuf {
        if let Some(dir) = &self.selected_dir {
            if dir.is_dir() {
                return dir.clone();
            }
        }
        if let Some(file) = &self.selected {
            if let Some(parent) = file.parent() {
                if parent.is_dir() {
                    return parent.to_path_buf();
                }
            }
        }
        self.root_dir.clone()
    }

    pub fn active_target(&self) -> Option<PathBuf> {
        self.selected.clone().or_else(|| self.selected_dir.clone())
    }

    pub fn activate_entry(&mut self, idx: usize) -> Option<PathBuf> {
        let entry = self.entries.get(idx)?;
        if entry.is_dir {
            let path = entry.path.clone();
            self.selected_dir = Some(path.clone());
            if !self.expanded.remove(&path) {
                self.expanded.insert(path);
            }
            self.rebuild_tree();
            None
        } else {
            let path = entry.path.clone();
            self.selected = Some(path.clone());
            self.selected_dir = path.parent().map(Path::to_path_buf);
            Some(path)
        }
    }

    pub fn open_folder_dialog<S: 'static>(
        &self,
        tx: &mut Tx,
        on_pick: impl FnOnce(&mut S, PathBuf) + 'static,
    ) {
        let mut opts = FileDialogOptions::new();
        opts.title = "Open Nimbus Folder".into();
        opts.directory = Some(self.root_dir.clone());
        tx.open_folder::<S>(opts, |s, result, _tx| {
            if let Ok(Some(path)) = result {
                on_pick(s, path);
            }
        });
    }
}

fn collect_tree(
    dir: &Path,
    depth: usize,
    expanded: &HashSet<PathBuf>,
    out: &mut Vec<TreeEntry>,
) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };

    let mut items: Vec<(PathBuf, String, bool)> = read_dir
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if name.starts_with('.') {
                return None;
            }
            let ft = e.file_type().ok()?;
            let is_dir = ft.is_dir();
            if is_dir && is_ignored_dir(&name) {
                return None;
            }
            if !is_dir && !name.ends_with(".md") {
                return None;
            }
            Some((e.path(), name, is_dir))
        })
        .collect();

    items.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
            .then_with(|| a.1.cmp(&b.1))
    });

    for (path, name, is_dir) in items {
        let is_expanded = is_dir && expanded.contains(&path);
        let published = !is_dir && is_note_published(&path);
        out.push(TreeEntry {
            path: path.clone(),
            name,
            is_dir,
            published,
            depth,
            expanded: is_expanded,
        });
        if is_expanded {
            collect_tree(&path, depth + 1, expanded, out);
        }
    }
}

fn slide_transition() -> Transition {
    Transition::offset(-32.0, 0.0).combined(Transition::opacity())
}

pub fn sidebar_brand(title: &str) -> El {
    el()
        .key("hdr-brand")
        .w_full()
        .h_full()
        .center()
        .window_drag()
        .transition(slide_transition())
        .child(
            text(title.to_string())
                .font(TextStyle::new(12.5, 700.0).mono())
                .color(theme::INK),
        )
}

pub fn sidebar<S, FState, FSelect, FNew, FOpen>(
    state: &SidebarState,
    image_cache: Option<&ImageCache>,
    state_mut: FState,
    on_select_file: FSelect,
    on_new_note: FNew,
    on_open_folder: FOpen,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut SidebarState + Clone + 'static,
    FSelect: Fn(&mut S, PathBuf, &mut Tx) + Clone + 'static,
    FNew: Fn(&mut S, &mut Tx) + 'static,
    FOpen: Fn(&mut S, &mut Tx) + 'static,
{
    let list_items: Vec<ListItem> = state
        .entries
        .iter()
        .map(|entry| {
            let active = !entry.is_dir && state.selected.as_ref() == Some(&entry.path);
            let mut item =
                ListItem::new(entry.name.clone(), active).with_indent(entry.depth as f32 * 14.0);
            if entry.is_dir {
                item = item.with_icon(ListIcon::Folder {
                    expanded: entry.expanded,
                });
            } else {
                item = item.with_icon(ListIcon::Markdown);
                if entry.published {
                    item = item.with_dot(theme::PUBLIC_DOT);
                }
            }
            item
        })
        .collect();

    let empty_msg = if state.is_nimbus {
        "No notes yet"
    } else {
        "Not a Nimbus folder"
    };

    let tree_list = list(
        "sidebar-list",
        &list_items,
        empty_msg,
        image_cache,
        move |s: &mut S, i, tx| {
            if let Some(path) = state_mut(s).activate_entry(i) {
                on_select_file(s, path, tx);
            }
        },
    );

    let mut footer = row()
        .key("sidebar-folder-ftr")
        .w_full()
        .h(28.0)
        .px(4.0)
        .gap(4.0)
        .center_y()
        .child(spacer());

    if state.is_nimbus {
        footer = footer.child(
            el().key("new-note-btn")
                .role("button")
                .label("New note")
                .focusable(true)
                .px(6.0)
                .py(2.0)
                .radius(4.0)
                .hover_fill(theme::INK.alpha(0.06))
                .on_press(on_new_note)
                .child(
                    text("+")
                        .font(TextStyle::new(12.0, 600.0).mono())
                        .color(theme::FAINT),
                ),
        );
    }

    footer = footer.child(
        el().key("open-folder-btn")
            .role("button")
            .label("Open folder")
            .focusable(true)
            .px(6.0)
            .py(2.0)
            .radius(4.0)
            .hover_fill(theme::INK.alpha(0.06))
            .on_press(on_open_folder)
            .child(
                text("Open")
                    .font(TextStyle::new(10.5, 400.0).mono())
                    .color(theme::FAINT),
            ),
    );

    let scroll_area = col()
        .key("sidebar-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(tree_list);

    col()
        .key("sidebar")
        .w_full()
        .h_full()
        .min_h(0.0)
        .px(4.0)
        .gap(6.0)
        .transition(slide_transition())
        .child(scroll_area)
        .child(el().w_full().h(1.0).fill(theme::BORDER_SOFT))
        .child(footer)
}

pub fn sidebar_toggle<S: 'static>(on_toggle: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    el()
        .key("sidebar-toggle")
        .role("button")
        .label("Toggle sidebar")
        .focusable(true)
        .size(26.0, 24.0)
        .radius(5.0)
        .center()
        .hover_fill(theme::INK.alpha(0.06))
        .on_press(on_toggle)
        .child(
            row()
                .size(15.0, 12.0)
                .radius(2.5)
                .border(1.2, theme::FAINT)
                .child(el().w(5.0).h_full().border(0.0, theme::TRANSPARENT))
                .child(el().w(1.0).h_full().fill(theme::FAINT)),
        )
}
