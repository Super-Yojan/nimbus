use std::path::Path;

use rune::{El, TextEdit, TextStyle, Tx, col, el, row, spacer, text, text_input};

use crate::theme;
use crate::workspace::WorkspaceInitOptions;

const TEMPLATES: &[(&str, &str)] = &[
    ("editorial", "Editorial"),
    ("developer", "Developer"),
    ("business", "Business"),
    ("hobby", "Hobby"),
    ("notes", "Notes"),
];

pub struct OnboardingState {
    pub active: bool,
    pub can_cancel: bool,
    pub step: usize,
    pub title: TextEdit,
    pub author: TextEdit,
    pub template: String,
    pub publish_repo: TextEdit,
    pub publish_branch: TextEdit,
}

impl OnboardingState {
    pub fn for_dir(dir: &Path, active: bool) -> Self {
        let mut s = Self {
            active,
            can_cancel: false,
            step: 0,
            title: TextEdit::new(""),
            author: TextEdit::new(""),
            template: "editorial".to_string(),
            publish_repo: TextEdit::new(""),
            publish_branch: TextEdit::new("main"),
        };
        s.reset_for_dir(dir, active);
        s
    }

    pub fn reset_for_dir(&mut self, dir: &Path, active: bool) {
        self.active = active;
        self.step = 0;
        if let Ok(cfg) = nimbus::config::SiteConfig::load(dir) {
            self.can_cancel = true;
            self.title = TextEdit::new(&cfg.title);
            self.author = TextEdit::new(&cfg.author);
            self.template = if cfg.template.trim().is_empty() {
                "editorial".to_string()
            } else {
                cfg.template
            };
            self.publish_repo = TextEdit::new(cfg.publish_repo.as_deref().unwrap_or(""));
            self.publish_branch = TextEdit::new(&cfg.publish_branch);
        } else {
            let default_title = dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("My Nimbus Site");
            self.can_cancel = false;
            self.title = TextEdit::new(default_title);
            self.author = TextEdit::new("");
            self.template = "editorial".to_string();
            self.publish_repo = TextEdit::new("");
            self.publish_branch = TextEdit::new("main");
        }
    }

    pub fn to_options(&self) -> WorkspaceInitOptions {
        WorkspaceInitOptions {
            title: self.title.text.clone(),
            author: self.author.text.clone(),
            template: self.template.clone(),
            publish_repo: self.publish_repo.text.clone(),
            publish_branch: self.publish_branch.text.clone(),
        }
    }
}

pub fn onboarding_view<S, FState, FOpen, FFinish, FCancel>(
    state: &OnboardingState,
    dir: &Path,
    state_mut: FState,
    on_open_folder: FOpen,
    on_finish: FFinish,
    on_cancel: FCancel,
) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut OnboardingState + Clone + 'static,
    FOpen: Fn(&mut S, &mut Tx) + 'static,
    FFinish: Fn(&mut S) + 'static,
    FCancel: Fn(&mut S) + 'static,
{
    let step_dots = {
        let mut dots = row().gap(6.0).center_y();
        for i in 0..4 {
            let active = i == state.step;
            dots = dots.child(
                el().w(if active { 20.0 } else { 6.0 })
                    .h(6.0)
                    .radius(3.0)
                    .fill(if active { theme::INK } else { theme::BORDER }),
            );
        }
        dots
    };

    let body = match state.step {
        0 => render_welcome_step(dir),
        1 => render_project_step(state, state_mut.clone()),
        2 => render_publish_step(state, state_mut.clone()),
        _ => render_walkthrough_step(state),
    };

    let s_back = state_mut.clone();
    let s_next = state_mut;

    let mut nav = row().w_full().pt(12.0).gap(10.0).center_y();

    if state.step == 0 {
        nav = nav.child(
            el().key("onb-open-other")
                .role("button")
                .label("Open existing project")
                .focusable(true)
                .px(12.0)
                .py(7.0)
                .radius(6.0)
                .border(1.0, theme::BORDER)
                .hover_fill(theme::INK.alpha(0.05))
                .on_press(on_open_folder)
                .child(
                    text("Open Existing Folder")
                        .font(TextStyle::new(11.5, 400.0).mono())
                        .color(theme::INK),
                ),
        );
    } else {
        nav = nav.child(
            el().key("onb-back")
                .role("button")
                .label("Back")
                .focusable(true)
                .px(12.0)
                .py(7.0)
                .radius(6.0)
                .border(1.0, theme::BORDER)
                .hover_fill(theme::INK.alpha(0.05))
                .on_press(move |s: &mut S| {
                    let st = s_back(s);
                    st.step = st.step.saturating_sub(1);
                })
                .child(
                    text("← Back")
                        .font(TextStyle::new(11.5, 400.0).mono())
                        .color(theme::INK),
                ),
        );
    }

    nav = nav.child(spacer());

    if state.can_cancel {
        nav = nav.child(
            el().key("onb-cancel")
                .role("button")
                .label("Cancel")
                .focusable(true)
                .px(12.0)
                .py(7.0)
                .radius(6.0)
                .border(1.0, theme::BORDER)
                .hover_fill(theme::INK.alpha(0.05))
                .on_press(on_cancel)
                .child(
                    text("Cancel")
                        .font(TextStyle::new(11.5, 400.0).mono())
                        .color(theme::MUTED),
                ),
        );
    }

    if state.step < 3 {
        let next_label = if state.step == 0 {
            "Get Started →"
        } else {
            "Continue →"
        };
        nav = nav.child(
            el().key("onb-next")
                .role("button")
                .label(next_label)
                .focusable(true)
                .px(14.0)
                .py(7.0)
                .radius(6.0)
                .fill(theme::INK)
                .on_press(move |s: &mut S| {
                    let st = s_next(s);
                    if st.step < 3 {
                        st.step += 1;
                    }
                })
                .child(
                    text(next_label)
                        .font(TextStyle::new(11.5, 500.0).mono())
                        .color(theme::BG),
                ),
        );
    } else {
        let finish_label = if state.can_cancel {
            "Save Settings"
        } else {
            "Create Workspace & Start Writing"
        };
        nav = nav.child(
            el().key("onb-finish")
                .role("button")
                .label("Initialize Workspace")
                .focusable(true)
                .px(14.0)
                .py(7.0)
                .radius(6.0)
                .fill(theme::INK)
                .on_press(on_finish)
                .child(
                    text(finish_label)
                        .font(TextStyle::new(11.5, 500.0).mono())
                        .color(theme::BG),
                ),
        );
    }

    let card = col()
        .key("onboarding-card")
        .w(540.0)
        .padding(24.0)
        .gap(16.0)
        .radius(12.0)
        .fill(theme::CODE_BG)
        .border(1.0, theme::BORDER)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text(format!("Step {} of 4", state.step + 1))
                        .font(TextStyle::new(10.5, 400.0).mono())
                        .color(theme::FAINT),
                )
                .child(spacer())
                .child(step_dots),
        )
        .child(body)
        .child(nav);

    col()
        .key("onboarding-root")
        .w_full()
        .h_full()
        .center()
        .child(card)
}

fn render_welcome_step(dir: &Path) -> El {
    let dir_str = dir.display().to_string();
    col()
        .w_full()
        .gap(12.0)
        .child(
            text("Welcome to Nimbus")
                .font(TextStyle::new(16.0, 700.0).mono())
                .color(theme::INK),
        )
        .child(
            text("A quiet notebook and static publisher where your folder stays pure Markdown, and all config lives hidden in .nimbus/.")
                .w_full()
                .wrap()
                .font(TextStyle::new(12.5, 300.0).mono().lh(20.0))
                .color(theme::MUTED),
        )
        .child(
            col()
                .w_full()
                .padding(12.0)
                .gap(8.0)
                .radius(8.0)
                .border(1.0, theme::BORDER_SOFT)
                .child(feature_line("Pure Notes", "Keep private drafts and public docs together in one folder."))
                .child(feature_line("Split Publishing", "Push all notes to a private repo, and only compiled HTML to a public repo."))
                .child(feature_line("Multi-Project", "Switch between docs, blogs, and notebooks instantly from ⌘K.")),
        )
        .child(
            text(format!("Folder: {dir_str}"))
                .w_full()
                .wrap()
                .font(TextStyle::new(10.5, 400.0).mono())
                .color(theme::FAINT),
        )
}

fn render_project_step<S, FState>(state: &OnboardingState, state_mut: FState) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut OnboardingState + Clone + 'static,
{
    let s_title = state_mut.clone();
    let s_author = state_mut.clone();

    let title_input = text_input(&state.title, TextStyle::new(12.5, 400.0).mono())
        .key("onb-title-input")
        .label("Project title")
        .single_line()
        .w_full()
        .color(theme::INK)
        .placeholder("My Docs or Blog", theme::FAINT)
        .on_edit(move |s: &mut S| &mut s_title(s).title);

    let author_input = text_input(&state.author, TextStyle::new(12.5, 400.0).mono())
        .key("onb-author-input")
        .label("Author name")
        .single_line()
        .w_full()
        .color(theme::INK)
        .placeholder("Your Name", theme::FAINT)
        .on_edit(move |s: &mut S| &mut s_author(s).author);

    let mut tmpl_row = row().w_full().gap(6.0);
    for &(id, label) in TEMPLATES {
        let active = state.template == id;
        let s_t = state_mut.clone();
        tmpl_row = tmpl_row.child(
            el().key(format!("onb-tmpl-{id}"))
                .role("button")
                .label(label)
                .focusable(true)
                .px(10.0)
                .py(5.0)
                .radius(6.0)
                .border(1.0, if active { theme::INK } else { theme::BORDER })
                .fill(if active { theme::INK } else { theme::BG })
                .on_press(move |s: &mut S| s_t(s).template = id.to_string())
                .child(
                    text(label)
                        .font(TextStyle::new(11.0, if active { 600.0 } else { 400.0 }).mono())
                        .color(if active { theme::BG } else { theme::INK }),
                ),
        );
    }

    col()
        .w_full()
        .gap(12.0)
        .child(
            text("Project Details")
                .font(TextStyle::new(15.0, 700.0).mono())
                .color(theme::INK),
        )
        .child(labeled_field("Site Title", title_input))
        .child(labeled_field("Author", author_input))
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("Template")
                        .font(TextStyle::new(11.0, 500.0).mono())
                        .color(theme::MUTED),
                )
                .child(tmpl_row),
        )
}

fn render_publish_step<S, FState>(state: &OnboardingState, state_mut: FState) -> El
where
    S: 'static,
    FState: Fn(&mut S) -> &mut OnboardingState + Clone + 'static,
{
    let s_repo = state_mut.clone();
    let s_branch = state_mut;

    let repo_input = text_input(&state.publish_repo, TextStyle::new(12.0, 400.0).mono())
        .key("onb-repo-input")
        .label("Public publish repository")
        .single_line()
        .w_full()
        .color(theme::INK)
        .placeholder("git@github.com:you/you.github.io.git (optional)", theme::FAINT)
        .on_edit(move |s: &mut S| &mut s_repo(s).publish_repo);

    let branch_input = text_input(&state.publish_branch, TextStyle::new(12.0, 400.0).mono())
        .key("onb-branch-input")
        .label("Publish branch")
        .single_line()
        .w_full()
        .color(theme::INK)
        .placeholder("main", theme::FAINT)
        .on_edit(move |s: &mut S| &mut s_branch(s).publish_branch);

    col()
        .w_full()
        .gap(12.0)
        .child(
            text("Private & Public Repositories")
                .font(TextStyle::new(15.0, 700.0).mono())
                .color(theme::INK),
        )
        .child(
            text("Keep this folder in a private Git repo for all your notes. Optionally set a separate public repo below — Publish will push only compiled HTML from notes marked Public.")
                .w_full()
                .wrap()
                .font(TextStyle::new(12.0, 300.0).mono().lh(19.0))
                .color(theme::MUTED),
        )
        .child(labeled_field("Public Publish Repo (optional)", repo_input))
        .child(labeled_field("Publish Branch", branch_input))
}

fn render_walkthrough_step(state: &OnboardingState) -> El {
    let pub_summary = if state.publish_repo.text.trim().is_empty() {
        "Builds into .nimbus/dist/ and pushes current repo".to_string()
    } else {
        format!(
            "Compiles public notes → pushes HTML only to {} ({})",
            state.publish_repo.text.trim(),
            state.publish_branch.text.trim()
        )
    };

    col()
        .w_full()
        .gap(12.0)
        .child(
            text("How Nimbus Works")
                .font(TextStyle::new(15.0, 700.0).mono())
                .color(theme::INK),
        )
        .child(
            col()
                .w_full()
                .padding(12.0)
                .gap(8.0)
                .radius(8.0)
                .border(1.0, theme::BORDER_SOFT)
                .child(shortcut_line("⌘N", "Create a new Private note (date added automatically)"))
                .child(shortcut_line("Private / Public", "Click the header pill to choose which notes publish"))
                .child(shortcut_line("⌘\\", "Toggle the live split preview pane"))
                .child(shortcut_line("⌘⇧P  /  :publish", "Build .nimbus/dist/ and publish"))
                .child(shortcut_line("⌘K  /  <Space><Space>", "Command palette, project switcher, and file search")),
        )
        .child(
            text(pub_summary)
                .w_full()
                .wrap()
                .font(TextStyle::new(11.0, 400.0).mono().lh(17.0))
                .color(theme::MUTED),
        )
}

fn feature_line(title: &str, desc: &str) -> El {
    row()
        .w_full()
        .gap(10.0)
        .child(
            text(title)
                .w(118.0)
                .font(TextStyle::new(11.5, 600.0).mono())
                .color(theme::INK),
        )
        .child(
            text(desc)
                .grow(1.0)
                .wrap()
                .font(TextStyle::new(11.5, 300.0).mono().lh(17.0))
                .color(theme::MUTED),
        )
}

fn shortcut_line(keys: &str, desc: &str) -> El {
    row()
        .w_full()
        .gap(10.0)
        .child(
            text(keys)
                .w(150.0)
                .font(TextStyle::new(11.0, 600.0).mono())
                .color(theme::INK),
        )
        .child(
            text(desc)
                .grow(1.0)
                .wrap()
                .font(TextStyle::new(11.0, 300.0).mono().lh(16.0))
                .color(theme::MUTED),
        )
}

fn labeled_field(label: &str, input: El) -> El {
    col()
        .w_full()
        .gap(5.0)
        .child(
            text(label)
                .font(TextStyle::new(11.0, 500.0).mono())
                .color(theme::MUTED),
        )
        .child(
            el().w_full()
                .px(10.0)
                .py(7.0)
                .radius(6.0)
                .fill(theme::BG)
                .border(1.0, theme::BORDER)
                .child(input),
        )
}
