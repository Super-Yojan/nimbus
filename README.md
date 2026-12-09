# Nimbus

A fast, zero-dependency static site generator written in Rust with reusable templates, syntax highlighting, margin sidenotes, and WebSocket live reload.

## Install

```sh
cargo install --path .
```

## Usage

```sh
nimbus build [site_dir]                 # Compile site into dist/ (default: .)
nimbus serve [site_dir] [--port 3000]   # Serve dist/ with live reload
nimbus clean [site_dir]                 # Remove dist/
```

## Site layout

```text
my-site/
  site.toml          # title, author, cname, template, paths
  content/           # Markdown posts (*.md)
  templates/         # Optional local template overrides
  fonts/             # Static assets copied into dist/
  images/            # Static assets copied into dist/
  dist/              # Generated static site (ready for GitHub Pages)
```

## Markdown extras

- **Frontmatter**: `title`, `date` (`YYYY-MM-DD`), `summary`
- **Figures**: `![Fig 1. Caption](./images/diagram.png)`
- **Inline sidenotes**: `==highlighted term==[[right] [Note text here.]]` or `[[left] [...]]`
- **Muted note**: `> [note] Closing note text.`
- **Code blocks**: fenced with language tag (e.g. ```` ```python ````) for syntax highlighting, Devicon language icons, and a copy button.
