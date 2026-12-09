//! Nimbus Desktop — Variant D (Seamless Editorial Notebook) built with Rune.
//!
//! Run interactively:
//!   cargo run --manifest-path gui/Cargo.toml
//!
//! Render headless PNG snapshots:
//!   cargo run --manifest-path gui/Cargo.toml -- --snap nimbus.png --size 1280x960 --scale 2 --settle
//!   cargo run --manifest-path gui/Cargo.toml -- --snap nimbus-palette.png --scene palette --size 1280x960 --scale 2 --settle

#![forbid(unsafe_code)]

use std::sync::Arc;

use rune::{
    Align, App, AppSpec, Color, Cx, El, Image, ImageCache, Key, KeyEvent, MacWindowOptions,
    ScrollSpec, Span, SurfaceFit, TextEdit, TextStyle, Tx, Waker, col, el, row, spacer, text,
    text_input,
};

const DIAGRAM_PNG: &[u8] = include_bytes!("../../prototype/attention-mlx.png");

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Template {
    Editorial,
    Developer,
    Business,
    Hobby,
    Notes,
}

impl Template {
    const ALL: [Template; 5] = [
        Template::Editorial,
        Template::Developer,
        Template::Business,
        Template::Hobby,
        Template::Notes,
    ];

    fn name(self) -> &'static str {
        match self {
            Template::Editorial => "Editorial",
            Template::Developer => "Developer",
            Template::Business => "Business",
            Template::Hobby => "Hobby",
            Template::Notes => "Notes",
        }
    }

    fn palette(self) -> Palette {
        match self {
            Template::Editorial => Palette {
                bg: rgb(255, 255, 255),
                ink: rgb(23, 23, 23),
                muted: rgb(115, 115, 115),
                faint: rgb(163, 163, 163),
                accent: rgb(217, 72, 59),
                accent_line: rgb(239, 154, 154),
                code_bg: rgb(255, 255, 255),
                code_hdr: rgb(245, 245, 245),
                border: rgb(212, 212, 216),
                border_soft: rgb(228, 228, 231),
                mono_body: true,
            },
            Template::Developer => Palette {
                bg: rgb(11, 13, 17),
                ink: rgb(228, 228, 231),
                muted: rgb(161, 161, 170),
                faint: rgb(113, 113, 122),
                accent: rgb(52, 211, 153),
                accent_line: rgb(16, 185, 129),
                code_bg: rgb(17, 19, 24),
                code_hdr: rgb(24, 27, 34),
                border: rgb(39, 39, 42),
                border_soft: rgb(39, 39, 42),
                mono_body: false,
            },
            Template::Business => Palette {
                bg: rgb(248, 250, 252),
                ink: rgb(15, 23, 42),
                muted: rgb(100, 116, 139),
                faint: rgb(148, 163, 184),
                accent: rgb(79, 70, 229),
                accent_line: rgb(165, 180, 252),
                code_bg: rgb(255, 255, 255),
                code_hdr: rgb(241, 245, 249),
                border: rgb(203, 213, 225),
                border_soft: rgb(226, 232, 240),
                mono_body: false,
            },
            Template::Hobby => Palette {
                bg: rgb(250, 247, 242),
                ink: rgb(44, 36, 27),
                muted: rgb(110, 93, 75),
                faint: rgb(154, 136, 117),
                accent: rgb(154, 91, 59),
                accent_line: rgb(214, 178, 152),
                code_bg: rgb(255, 253, 249),
                code_hdr: rgb(242, 236, 226),
                border: rgb(214, 201, 184),
                border_soft: rgb(231, 223, 211),
                mono_body: false,
            },
            Template::Notes => Palette {
                bg: rgb(255, 255, 255),
                ink: rgb(24, 24, 27),
                muted: rgb(113, 113, 122),
                faint: rgb(161, 161, 170),
                accent: rgb(180, 83, 9),
                accent_line: rgb(252, 211, 77),
                code_bg: rgb(250, 250, 250),
                code_hdr: rgb(244, 244, 245),
                border: rgb(212, 212, 216),
                border_soft: rgb(228, 228, 231),
                mono_body: false,
            },
        }
    }
}

#[derive(Clone, Copy)]
struct Palette {
    bg: Color,
    ink: Color,
    muted: Color,
    faint: Color,
    accent: Color,
    accent_line: Color,
    code_bg: Color,
    code_hdr: Color,
    border: Color,
    border_soft: Color,
    mono_body: bool,
}

impl Palette {
    fn body_style(self, size: f32, weight: f32, lh: f32) -> TextStyle {
        let base = TextStyle::new(size, weight).lh(lh);
        if self.mono_body { base.mono() } else { base }
    }
}

struct Note {
    filename: String,
    title: String,
    date: String,
    body: String,
}

struct State {
    notes: Vec<Note>,
    selected: usize,
    sidebar_open: bool,
    raw_mode: bool,
    template: Template,
    editor: TextEdit,
    palette_open: bool,
    palette_query: TextEdit,
    palette_picked: usize,
    status: String,
    cache: Option<ImageCache>,
    diagram: Option<Image>,
}

impl State {
    fn initial() -> Self {
        let notes = default_notes();
        let editor = TextEdit::new(&notes[0].body);
        Self {
            notes,
            selected: 0,
            sidebar_open: true,
            raw_mode: false,
            template: Template::Editorial,
            editor,
            palette_open: false,
            palette_query: TextEdit::new(""),
            palette_picked: 0,
            status: String::new(),
            cache: None,
            diagram: None,
        }
    }

    fn load_assets(&mut self, waker: Waker, wait: bool) {
        if self.cache.is_none() {
            let cache = ImageCache::new(waker);
            let img = cache.load(DIAGRAM_PNG);
            if wait {
                let _ = img.wait();
            }
            self.diagram = Some(img);
            self.cache = Some(cache);
        } else if wait {
            if let Some(img) = &self.diagram {
                let _ = img.wait();
            }
        }
    }

    fn select_note(&mut self, idx: usize) {
        if idx < self.notes.len() {
            self.sync_editor_to_note();
            self.selected = idx;
            self.editor = TextEdit::new(&self.notes[idx].body);
        }
    }

    fn sync_editor_to_note(&mut self) {
        if self.raw_mode && self.selected < self.notes.len() {
            self.notes[self.selected].body = self.editor.text.clone();
        }
    }

    fn toggle_raw(&mut self) {
        if self.raw_mode {
            self.sync_editor_to_note();
            self.raw_mode = false;
            self.status = "Live Editorial view".to_string();
        } else {
            self.editor = TextEdit::new(&self.notes[self.selected].body);
            self.editor.focused = true;
            self.raw_mode = true;
            self.status = "Raw Markdown editor (⌘E to return)".to_string();
        }
    }

    fn new_note(&mut self) {
        self.sync_editor_to_note();
        let n = self.notes.len() + 1;
        self.notes.insert(
            0,
            Note {
                filename: format!("Untitled Note {n}.md"),
                title: format!("Untitled Note {n}"),
                date: "Dec 09, 2026".to_string(),
                body: "Start writing in Markdown...\n\nHighlight any term with ==sidenotes==[[right] [Notes appear cleanly in the margin.]].".to_string(),
            },
        );
        self.selected = 0;
        self.editor = TextEdit::new(&self.notes[0].body);
        self.status = format!("Created Untitled Note {n}.md");
    }

    fn open_palette(&mut self) {
        self.palette_open = true;
        self.palette_query = TextEdit::new("");
        self.palette_query.focused = true;
        self.palette_picked = 0;
    }

    fn close_palette(&mut self) {
        self.palette_open = false;
        self.palette_query.focused = false;
    }
}

#[derive(Clone)]
enum CmdAction {
    ToggleSidebar,
    ToggleRaw,
    NewNote,
    Publish,
    SetTemplate(Template),
    OpenNote(usize),
}

struct CmdItem {
    label: String,
    hint: &'static str,
    action: CmdAction,
}

fn palette_items(s: &State) -> Vec<CmdItem> {
    let mut all = vec![
        CmdItem { label: "Toggle Sidebar".into(), hint: "⌘B", action: CmdAction::ToggleSidebar },
        CmdItem { label: "Toggle Raw Markdown / Editorial".into(), hint: "⌘E", action: CmdAction::ToggleRaw },
        CmdItem { label: "New Note (.md)".into(), hint: "⌘N", action: CmdAction::NewNote },
        CmdItem { label: "Build & Publish Site".into(), hint: "⌘⇧P", action: CmdAction::Publish },
    ];
    for t in Template::ALL {
        all.push(CmdItem {
            label: format!("Template: {}", t.name()),
            hint: if s.template == t { "active" } else { "switch" },
            action: CmdAction::SetTemplate(t),
        });
    }
    for (i, n) in s.notes.iter().enumerate() {
        all.push(CmdItem {
            label: format!("Open: {}", n.filename),
            hint: "note",
            action: CmdAction::OpenNote(i),
        });
    }
    let q = s.palette_query.text.trim().to_lowercase();
    if q.is_empty() {
        all
    } else {
        all.into_iter()
            .filter(|c| c.label.to_lowercase().contains(&q) || c.hint.to_lowercase().contains(&q))
            .collect()
    }
}

fn run_cmd(s: &mut State, action: CmdAction) {
    s.close_palette();
    match action {
        CmdAction::ToggleSidebar => s.sidebar_open = !s.sidebar_open,
        CmdAction::ToggleRaw => s.toggle_raw(),
        CmdAction::NewNote => s.new_note(),
        CmdAction::Publish => {
            s.sync_editor_to_note();
            s.status = format!("Built {} notes ({}) → dist/", s.notes.len(), s.template.name());
        }
        CmdAction::SetTemplate(t) => {
            s.template = t;
            s.status = format!("Template → {}", t.name());
        }
        CmdAction::OpenNote(i) => s.select_note(i),
    }
}

fn on_key_capture(s: &mut State, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    if ev.is_command('k') {
        if s.palette_open { s.close_palette(); } else { s.open_palette(); }
        return true;
    }
    if ev.key == Key::Escape && s.palette_open {
        s.close_palette();
        return true;
    }
    if ev.is_command('b') {
        s.sidebar_open = !s.sidebar_open;
        return true;
    }
    if ev.is_command('e') {
        s.toggle_raw();
        return true;
    }
    if ev.is_command('n') {
        s.new_note();
        return true;
    }
    if ev.is_command('p') && ev.mods.shift {
        run_cmd(s, CmdAction::Publish);
        return true;
    }
    false
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let p = s.template.palette();
    let note = &s.notes[s.selected];

    // Minimal seamless top bar (matching Variant D mockup)
    let sidebar_toggle = el()
        .key("sidebar-toggle")
        .role("button")
        .label("Toggle sidebar")
        .focusable(true)
        .size(26.0, 24.0)
        .radius(5.0)
        .center()
        .hover_fill(p.ink.alpha(0.06))
        .on_press(|s: &mut State| s.sidebar_open = !s.sidebar_open)
        .child(
            row()
                .size(15.0, 12.0)
                .radius(2.5)
                .border(1.2, p.faint)
                .child(el().w(5.0).h_full().border(0.0, Color::TRANSPARENT))
                .child(el().w(1.0).h_full().fill(p.faint)),
        );

    let left_hdr = if s.sidebar_open {
        row()
            .key("hdr-left")
            .w(240.0)
            .h_full()
            .center_y()
            .pl(72.0)
            .pr(8.0)
            .child(text("Nimbus").font(TextStyle::new(12.5, 700.0).mono()).color(p.ink))
            .child(spacer())
            .child(sidebar_toggle)
    } else {
        row()
            .key("hdr-left-collapsed")
            .w(110.0)
            .h_full()
            .center_y()
            .pl(72.0)
            .child(sidebar_toggle)
    };

    let cmd_hint = el()
        .key("cmd-k-btn")
        .role("button")
        .label("Command Palette")
        .focusable(true)
        .px(8.0)
        .py(3.0)
        .radius(4.0)
        .hover_fill(p.ink.alpha(0.06))
        .on_press(|s: &mut State| s.open_palette())
        .child(text("⌘K").font(TextStyle::new(11.0, 400.0).mono()).color(p.faint));

    let title_area = el()
        .key("hdr-title-area")
        .grow(1.0)
        .h_full()
        .center()
        .child(text(note.title.clone()).font(TextStyle::new(12.5, 700.0).mono()).color(p.ink))
        .child(
            row()
                .pin(None, Some(0.0), Some(16.0), Some(0.0))
                .center_y()
                .child(cmd_hint),
        );

    let top_bar = row()
        .key("top-bar")
        .w_full()
        .h(46.0)
        .center_y()
        .window_drag()
        .child(left_hdr)
        .child(title_area);

    // Collapsible borderless left file sidebar
    let mut sidebar = col().key("sidebar").w(240.0).h_full().pl(20.0).pr(12.0).pt(24.0).gap(12.0);
    for (i, n) in s.notes.iter().enumerate() {
        let active = i == s.selected;
        let fg = if active { p.ink } else { p.faint };
        let md_badge = el()
            .size(18.0, 13.0)
            .radius(2.5)
            .border(1.1, fg)
            .center()
            .child(text("M↓").font(TextStyle::new(8.0, 700.0).mono()).color(fg));

        let item = row()
            .key(format!("file-{i}"))
            .role("button")
            .label(n.filename.clone())
            .focusable(true)
            .gap(8.0)
            .center_y()
            .py(2.0)
            .on_press(move |s: &mut State| s.select_note(i))
            .child(md_badge)
            .child(
                text(n.filename.clone())
                    .font(TextStyle::new(12.0, if active { 700.0 } else { 400.0 }).mono())
                    .color(fg)
                    .truncate(),
            );
        sidebar = sidebar.child(item);
    }

    // Main document canvas (scrollable)
    let canvas_inner = if s.raw_mode {
        let field = text_input(&s.editor, p.body_style(13.0, 400.0, 22.0))
            .key("raw-editor")
            .w(560.0)
            .min_h(520.0)
            .color(p.ink)
            .on_edit(|s: &mut State| &mut s.editor)
            .on_input_change(|s: &mut State, _| {
                s.notes[s.selected].body = s.editor.text.clone();
            });
        col()
            .w_full()
            .items_center()
            .pt(8.0)
            .pb(64.0)
            .gap(16.0)
            .child(text(note.date.clone()).font(TextStyle::new(11.0, 400.0).mono()).color(p.faint))
            .child(field)
    } else {
        render_editorial_document(note, s.diagram.as_ref(), p)
    };

    let canvas = col()
        .key("canvas")
        .grow(1.0)
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(canvas_inner);

    let mut body_row = row().key("workspace").w_full().grow(1.0).min_h(0.0);
    if s.sidebar_open {
        body_row = body_row.child(sidebar);
    }
    body_row = body_row.child(canvas);

    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(p.bg)
        .child(top_bar)
        .child(body_row);

    // Subtle status toast in bottom-right when present
    if !s.status.is_empty() {
        root = root.child(
            el().key("status-pill")
                .pin(None, None, Some(16.0), Some(14.0))
                .px(10.0)
                .py(5.0)
                .radius(6.0)
                .fill(p.ink.alpha(0.88))
                .child(text(s.status.clone()).font(TextStyle::new(10.5, 400.0).mono()).color(p.bg)),
        );
    }

    // Command Palette overlay (⌘K)
    if s.palette_open {
        root = root.child(render_command_palette(s, p));
    }

    root
}

fn render_editorial_document(note: &Note, diagram: Option<&Image>, p: Palette) -> El {
    let mut doc = col()
        .key("doc")
        .w_full()
        .items_center()
        .px(24.0)
        .pt(6.0)
        .pb(72.0)
        .gap(24.0)
        .child(
            text(note.date.clone())
                .font(TextStyle::new(11.0, 400.0).mono())
                .color(p.faint),
        );

    let blocks = parse_blocks(&note.body, p);
    for (idx, block) in blocks.into_iter().enumerate() {
        doc = doc.child(render_block(idx, block, diagram, p));
    }
    doc
}

enum DocBlock {
    Paragraph {
        text: String,
        spans: Vec<Span>,
        left_notes: Vec<String>,
        right_notes: Vec<String>,
    },
    Figure {
        caption: String,
    },
    OrderedList {
        items: Vec<(String, Vec<Span>)>,
        left_notes: Vec<String>,
        right_notes: Vec<String>,
    },
    Code {
        lang: String,
        content: String,
    },
    Note(String),
}

fn render_block(idx: usize, block: DocBlock, diagram: Option<&Image>, p: Palette) -> El {
    let margin_w = 155.0;
    let main_w = 520.0;

    match block {
        DocBlock::Paragraph { text: content, spans, left_notes, right_notes } => {
            let left_col = margin_col(margin_w, &left_notes, true, p);
            let right_col = margin_col(margin_w, &right_notes, false, p);
            let mut para = text(content)
                .w(main_w)
                .wrap()
                .font(p.body_style(13.0, 400.0, 22.0))
                .color(p.ink);
            if !spans.is_empty() {
                para = para.spans(spans);
            }
            row()
                .key(format!("blk-{idx}"))
                .gap(24.0)
                .items_center()
                .child(left_col)
                .child(para)
                .child(right_col)
        }
        DocBlock::Figure { caption } => {
            let cap = col()
                .w(margin_w)
                .items_end()
                .child(
                    text(caption)
                        .w(margin_w)
                        .wrap()
                        .align(Align::End)
                        .font(TextStyle::new(10.5, 400.0).mono().italic().lh(15.0))
                        .color(p.muted),
                );
            let img_box = if let Some(img) = diagram.filter(|i| i.size().is_some()) {
                el().w(main_w)
                    .h(325.0)
                    .pixels_fit(img.pixels(), SurfaceFit::Fit)
            } else {
                el().w(main_w)
                    .h(220.0)
                    .radius(6.0)
                    .border(1.0, p.border_soft)
                    .center()
                    .child(text("Figure").font(TextStyle::new(11.0, 400.0).mono()).color(p.faint))
            };
            row()
                .key(format!("blk-{idx}"))
                .gap(24.0)
                .items_end()
                .child(cap)
                .child(img_box)
                .child(el().w(margin_w))
        }
        DocBlock::OrderedList { items, left_notes, right_notes } => {
            let left_col = margin_col(margin_w, &left_notes, true, p);
            let right_col = margin_col(margin_w, &right_notes, false, p);
            let mut list = col().gap(4.0);
            for (n, (item_text, spans)) in items.into_iter().enumerate() {
                let mut t = text(format!("{}. {}", n + 1, item_text))
                    .font(p.body_style(13.0, 400.0, 21.0))
                    .color(p.ink);
                if !spans.is_empty() {
                    let prefix_len = format!("{}. ", n + 1).len() as u32;
                    let shifted: Vec<Span> = spans
                        .into_iter()
                        .map(|mut sp| {
                            sp.start += prefix_len;
                            sp.end += prefix_len;
                            sp
                        })
                        .collect();
                    t = t.spans(shifted);
                }
                list = list.child(t);
            }
            let centered = row().w(main_w).justify_center().child(list);
            row()
                .key(format!("blk-{idx}"))
                .gap(24.0)
                .items_center()
                .child(left_col)
                .child(centered)
                .child(right_col)
        }
        DocBlock::Code { lang, content } => {
            let label = if lang.is_empty() {
                "Code".to_string()
            } else {
                let mut ch = lang.chars();
                match ch.next() {
                    Some(c) => format!("{}{}", c.to_uppercase(), ch.as_str()),
                    None => "Code".to_string(),
                }
            };
            let header = row()
                .w_full()
                .h(30.0)
                .px(12.0)
                .center_y()
                .fill(p.code_hdr)
                .child(text(label).font(TextStyle::new(10.5, 400.0).mono()).color(p.muted))
                .child(spacer())
                .child(
                    el().key(format!("copy-{idx}"))
                        .role("button")
                        .label("Copy code")
                        .focusable(true)
                        .px(6.0)
                        .py(2.0)
                        .radius(4.0)
                        .hover_fill(p.ink.alpha(0.06))
                        .on_press(|s: &mut State| s.status = "Copied code block".to_string())
                        .child(text("⧉").font(TextStyle::new(11.0, 400.0).mono()).color(p.muted)),
                );
            let card = col()
                .w(main_w)
                .radius(8.0)
                .clip_rounded(8.0)
                .fill(p.code_bg)
                .border(1.0, p.border)
                .child(header)
                .child(el().w_full().h(1.0).fill(p.border_soft))
                .child(
                    el().w_full().padding(14.0).child(
                        text(content)
                            .w_full()
                            .wrap()
                            .font(TextStyle::new(11.5, 400.0).mono().lh(19.0))
                            .color(p.ink),
                    ),
                );
            row()
                .key(format!("blk-{idx}"))
                .gap(24.0)
                .child(el().w(margin_w))
                .child(card)
                .child(el().w(margin_w))
        }
        DocBlock::Note(note_text) => row()
            .key(format!("blk-{idx}"))
            .gap(24.0)
            .child(el().w(margin_w))
            .child(
                text(note_text)
                    .w(main_w)
                    .wrap()
                    .font(p.body_style(12.0, 400.0, 19.0))
                    .color(p.muted),
            )
            .child(el().w(margin_w)),
    }
}

fn margin_col(w: f32, notes: &[String], align_right: bool, p: Palette) -> El {
    let mut c = col().w(w).gap(8.0);
    for n in notes {
        let mut t = text(n.clone())
            .w(w)
            .wrap()
            .font(TextStyle::new(10.5, 400.0).mono().lh(15.0))
            .color(p.muted);
        if align_right {
            t = t.align(Align::End);
        }
        c = c.child(t);
    }
    c
}

fn render_command_palette(s: &State, p: Palette) -> El {
    let items = palette_items(s);
    let count = items.len();
    let picked = if count == 0 { 0 } else { s.palette_picked.min(count - 1) };

    let input = text_input(&s.palette_query, TextStyle::new(12.5, 400.0).mono())
        .key("palette-input")
        .label("Command palette search")
        .grow(1.0)
        .placeholder("Type a command, note, or template...", p.faint)
        .color(p.ink)
        .on_edit(|s: &mut State| &mut s.palette_query)
        .on_input_change(|s: &mut State, _| {
            s.palette_picked = 0;
        })
        .on_input_key(move |s: &mut State, ev: &KeyEvent, _| {
            let n = palette_items(s).len();
            match ev.key {
                Key::Down if n > 0 => s.palette_picked = (s.palette_picked + 1) % n,
                Key::Up if n > 0 => s.palette_picked = (s.palette_picked + n - 1) % n,
                Key::Escape => s.close_palette(),
                _ => return false,
            }
            true
        })
        .on_submit(|s: &mut State, _| {
            let list = palette_items(s);
            if let Some(item) = list.get(s.palette_picked) {
                run_cmd(s, item.action.clone());
            }
        });

    let mut list_col = col().key("palette-list").w_full().padding(6.0).gap(2.0);
    for (i, item) in items.into_iter().take(9).enumerate() {
        let on = i == picked;
        let action = item.action.clone();
        list_col = list_col.child(
            row()
                .key(format!("cmd-{i}"))
                .w_full()
                .h(30.0)
                .px(10.0)
                .radius(6.0)
                .center_y()
                .fill(if on { p.ink.alpha(0.09) } else { Color::TRANSPARENT })
                .on_press(move |s: &mut State| run_cmd(s, action.clone()))
                .child(text(item.label).font(TextStyle::new(12.0, if on { 600.0 } else { 400.0 }).mono()).color(p.ink))
                .child(spacer())
                .child(text(item.hint).font(TextStyle::new(10.5, 400.0).mono()).color(p.faint)),
        );
    }

    let modal = col()
        .key("palette-modal")
        .w(460.0)
        .radius(10.0)
        .clip_rounded(10.0)
        .fill(p.bg)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .h(42.0)
                .px(14.0)
                .gap(8.0)
                .center_y()
                .child(text(">").font(TextStyle::new(12.0, 700.0).mono()).color(p.faint))
                .child(input),
        )
        .child(el().w_full().h(1.0).fill(p.border_soft))
        .child(list_col);

    col()
        .key("palette-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.18))
        .pt(88.0)
        .items_center()
        .on_press(|s: &mut State| s.close_palette())
        .child(modal)
}

fn parse_blocks(body: &str, p: Palette) -> Vec<DocBlock> {
    let lines: Vec<&str> = body.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let t = lines[i].trim();
        if t.is_empty() {
            i += 1;
            continue;
        }
        if let Some(lang) = t.strip_prefix("```") {
            let lang = lang.trim().to_string();
            i += 1;
            let mut code = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push(DocBlock::Code { lang, content: code.join("\n") });
            continue;
        }
        if t.starts_with("![") && t.ends_with(')') {
            if let Some((cap, _)) = t.strip_prefix("![").and_then(|r| r.split_once("](")) {
                blocks.push(DocBlock::Figure { caption: cap.trim().to_string() });
                i += 1;
                continue;
            }
        }
        if t.starts_with('>') {
            let clean = t.trim_start_matches('>').trim().trim_start_matches("[note]").trim();
            blocks.push(DocBlock::Note(clean.to_string()));
            i += 1;
            continue;
        }
        if is_ordered(t) {
            let mut items = Vec::new();
            let mut left = Vec::new();
            let mut right = Vec::new();
            while i < lines.len() && is_ordered(lines[i].trim()) {
                let raw = lines[i].trim().split_once(". ").map(|(_, r)| r).unwrap_or("");
                items.push(parse_inline_highlights(raw, &mut left, &mut right, p));
                i += 1;
            }
            blocks.push(DocBlock::OrderedList { items, left_notes: left, right_notes: right });
            continue;
        }

        let mut para = Vec::new();
        while i < lines.len() {
            let cur = lines[i].trim();
            if cur.is_empty()
                || cur.starts_with("```")
                || cur.starts_with('>')
                || is_ordered(cur)
                || (cur.starts_with("![") && cur.ends_with(')'))
            {
                break;
            }
            para.push(cur);
            i += 1;
        }
        let mut left = Vec::new();
        let mut right = Vec::new();
        let (clean_text, spans) = parse_inline_highlights(&para.join(" "), &mut left, &mut right, p);
        let indented = if !left.is_empty() || !right.is_empty() {
            let mut shifted = Vec::with_capacity(spans.len());
            for mut sp in spans {
                sp.start += 2;
                sp.end += 2;
                shifted.push(sp);
            }
            (format!("  {clean_text}"), shifted)
        } else {
            (clean_text, spans)
        };
        blocks.push(DocBlock::Paragraph {
            text: indented.0,
            spans: indented.1,
            left_notes: left,
            right_notes: right,
        });
    }

    blocks
}

fn is_ordered(s: &str) -> bool {
    s.split_once(". ")
        .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

fn parse_inline_highlights(
    input: &str,
    left_notes: &mut Vec<String>,
    right_notes: &mut Vec<String>,
    p: Palette,
) -> (String, Vec<Span>) {
    let mut out = String::new();
    let mut spans = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if i + 1 < bytes.len() && &input[i..i + 2] == "==" {
            if let Some(rel_end) = input[i + 2..].find("==") {
                let term = &input[i + 2..i + 2 + rel_end];
                let start = out.len();
                out.push_str(term);
                let end = out.len();
                spans.push(
                    Span::new(start, end)
                        .color(p.accent)
                        .underline(p.accent_line),
                );
                i = i + 2 + rel_end + 2;

                if input[i..].starts_with("[[") {
                    if let Some(close) = input[i + 2..].find("]]") {
                        let inner = &input[i + 2..i + 2 + close];
                        if let Some((side, rest)) = inner.split_once(']') {
                            let note = rest.trim().trim_start_matches('[').trim();
                            if side.trim().eq_ignore_ascii_case("left") {
                                left_notes.push(note.to_string());
                            } else {
                                right_notes.push(note.to_string());
                            }
                        }
                        i = i + 2 + close + 2;
                    }
                }
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    (out, spans)
}

fn default_notes() -> Vec<Note> {
    vec![
        Note {
            filename: "Attention in MLX.md".into(),
            title: "Attention in MLX".into(),
            date: "Dec 08, 2026".into(),
            body: r#"Unified memory changes how we think about attention kernels on Apple Silicon. Instead of copying query, key, and value tensors across a PCIe bus, MLX evaluates operations lazily within a single shared address space. This eliminates host-to-device bottlenecks and keeps small-batch inference fast on edge hardware.

![Fig 1. Image showing attention layers](./attention-mlx.png)

Standard scaled dot-product attention scales quadratically with sequence length, quickly saturating ==memory bandwidth==[[right] [Memory bandwidth is the rate at which data can move to and from memory.]] before compute units reach peak utilization. In MLX, fusing the softmax normalization with the matrix multiplication keeps intermediate attention scores inside fast on-chip SRAM rather than writing them back to main memory. By aligning threadgroup tiles with Apple Silicon's GPU architecture and leveraging lazy graph evaluation, we can dispatch custom Metal kernels directly from Python or Swift without sacrificing readability or zero-copy array semantics.

1. Compute the ==scale==[[left] [The scale depends on the query's head dimension.]]
2. Call the fused kernel
3. Evaluate before timing

```python
import mlx.core as mx

def attention(q, k, v):
  scale = q.shape[-1] ** -0.5
  sdpa = mx.fast.scaled_dot_product_attention
  return sdpa(q, k, v, scale=scale)
```

> [note] Benchmark with representative sequence lengths, and evaluate the result before stopping the timer."#
                .into(),
        },
        Note {
            filename: "Event Driven Robotics.md".into(),
            title: "Event Driven Robotics".into(),
            date: "Nov 29, 2026".into(),
            body: r#"Most embedded robotics stacks waste cycles polling sensor registers on fixed timers. Moving to an ==event-driven bus==[[right] [Interrupt-driven messages wake only the tasks whose inputs actually changed.]] cuts jitter and keeps latency predictable under load.

1. Timestamp every IMU packet in hardware
2. Dispatch state updates over lock-free ring buffers
3. Run the estimator only when fresh observations arrive

```rust
pub enum SensorEvent {
    Imu { ts_us: u64, accel: [f32; 3], gyro: [f32; 3] },
    Encoder { ts_us: u64, ticks: i32 },
}
```

> [note] Measure worst-case tail latency, not just average loop frequency."#
                .into(),
        },
        Note {
            filename: "Using iPhone as Sensors.md".into(),
            title: "Using iPhone as Sensors".into(),
            date: "Nov 18, 2026".into(),
            body: r#"An old iPhone is one of the best calibrated sensor pods you can mount on a rover: 100 Hz IMU, synchronized RGB frames, and short-range ==LiDAR depth==[[left] [ARKit exposes metric depth maps aligned directly to the camera intrinsics.]] out of the box.

1. Stream UDP packets over a dedicated local hotspot
2. Sync clocks with a single NTP offset
3. Feed poses straight into your local visualization rig"#
                .into(),
        },
    ]
}

fn main() {
    rune::prewarm_gpu();
    let spec = AppSpec::<State> {
        setup: Some(|s, w| s.load_assets(w, false)),
        scenes: &[
            ("default", |s| s.load_assets(Arc::new(|| {}), true)),
            ("palette", |s| {
                s.load_assets(Arc::new(|| {}), true);
                s.open_palette();
            }),
            ("developer", |s| {
                s.load_assets(Arc::new(|| {}), true);
                s.template = Template::Developer;
            }),
            ("edit", |s| {
                s.load_assets(Arc::new(|| {}), true);
                s.toggle_raw();
            }),
        ],
        ..AppSpec::new("Nimbus", (1280.0, 960.0), State::initial, view)
    };

    App::new(spec)
        .macos_window(MacWindowOptions::default().show_title(false))
        .on_key_capture(on_key_capture)
        .run();
}
