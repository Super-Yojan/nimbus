# Nimbus

A fast, zero-dependency static site generator written in Rust with reusable templates, syntax highlighting, margin sidenotes, and WebSocket live reload.

**Live Template Gallery**: https://super-yojan.github.io/nimbus/

## Built-in Templates

- `editorial` — Tufte-inspired OpenMono developer blog with margin sidenotes and leader lines
- `developer` — Dark-mode engineering log & portfolio
- `business` — Clean studio / product landing page with case studies & updates
- `hobby` — Warm paper serif journal for personal hobby blogs
- `notes` — Compact hosted notes & digital garden index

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
  site.toml          # title, author, tagline, cname, template, paths
  content/           # Markdown posts (*.md)
  templates/         # Optional local template overrides
  fonts/             # Static assets copied into dist/
  images/            # Static assets copied into dist/
  dist/              # Generated static site (ready for GitHub Pages)
```
