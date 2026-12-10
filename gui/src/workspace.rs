use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub use nimbus::config::is_ignored_dir;

pub const NIMBUS_DIR: &str = ".nimbus";

pub fn is_nimbus_workspace(dir: &Path) -> bool {
    dir.join(NIMBUS_DIR).is_dir()
}

pub fn find_workspace_root(file: &Path) -> Option<PathBuf> {
    let start = if file.is_dir() { file } else { file.parent()? };
    start
        .ancestors()
        .find(|dir| is_nimbus_workspace(dir))
        .map(Path::to_path_buf)
}

pub struct WorkspaceInitOptions {
    pub title: String,
    pub author: String,
    pub template: String,
    pub publish_repo: String,
    pub publish_branch: String,
}

pub fn init_nimbus_workspace_with_options(
    dir: &Path,
    opts: &WorkspaceInitOptions,
) -> Result<(), String> {
    let nimbus_dir = dir.join(NIMBUS_DIR);
    fs::create_dir_all(nimbus_dir.join("images")).map_err(|e| e.to_string())?;
    let config_path = nimbus_dir.join("site.toml");

    let title = if opts.title.trim().is_empty() {
        dir.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("My Nimbus Site")
    } else {
        opts.title.trim()
    };
    let author = opts.author.trim();
    let template = if opts.template.trim().is_empty() {
        "editorial"
    } else {
        opts.template.trim()
    };
    let branch = if opts.publish_branch.trim().is_empty() {
        "main"
    } else {
        opts.publish_branch.trim()
    };
    let publish_repo = opts.publish_repo.trim();

    let cfg = if config_path.exists() {
        let existing = fs::read_to_string(&config_path).map_err(|e| e.to_string())?;
        update_top_level_site_toml(&existing, title, author, template, publish_repo, branch)
    } else {
        let mut fresh = format!(
            "title = \"{}\"\nauthor = \"{}\"\ntagline = \"\"\ntemplate = \"{}\"\n",
            nimbus::config::toml_escape(title),
            nimbus::config::toml_escape(author),
            nimbus::config::toml_escape(template),
        );
        if !publish_repo.is_empty() {
            fresh.push_str(&format!(
                "publish_repo = \"{}\"\npublish_branch = \"{}\"\n",
                nimbus::config::toml_escape(publish_repo),
                nimbus::config::toml_escape(branch),
            ));
        }
        fresh
    };

    fs::write(&config_path, cfg).map_err(|e| e.to_string())?;
    if publish_repo.is_empty() {
        nimbus::config::ensure_pages_workflow(dir, branch, ".nimbus/dist")
            .map_err(|e| e.to_string())?;
    }
    register_project(dir);
    Ok(())
}

fn update_top_level_site_toml(
    existing: &str,
    title: &str,
    author: &str,
    template: &str,
    publish_repo: &str,
    publish_branch: &str,
) -> String {
    let lines: Vec<&str> = existing.lines().collect();
    let section_idx = lines
        .iter()
        .position(|l| l.trim().starts_with('['))
        .unwrap_or(lines.len());
    let header = &lines[..section_idx];
    let tail = &lines[section_idx..];

    let title_line = format!("title = \"{}\"", nimbus::config::toml_escape(title));
    let author_line = format!("author = \"{}\"", nimbus::config::toml_escape(author));
    let template_line = format!("template = \"{}\"", nimbus::config::toml_escape(template));
    let repo_line = format!(
        "publish_repo = \"{}\"",
        nimbus::config::toml_escape(publish_repo)
    );
    let branch_line = format!(
        "publish_branch = \"{}\"",
        nimbus::config::toml_escape(publish_branch)
    );

    let (mut saw_title, mut saw_author, mut saw_template, mut saw_repo, mut saw_branch) =
        (false, false, false, false, false);
    let mut out_header: Vec<String> = Vec::new();

    for &line in header {
        let trimmed = line.trim();
        if !trimmed.is_empty() && !trimmed.starts_with('#') {
            if let Some((k, _)) = trimmed.split_once('=') {
                match k.trim() {
                    "title" => {
                        out_header.push(title_line.clone());
                        saw_title = true;
                        continue;
                    }
                    "author" => {
                        out_header.push(author_line.clone());
                        saw_author = true;
                        continue;
                    }
                    "template" => {
                        out_header.push(template_line.clone());
                        saw_template = true;
                        continue;
                    }
                    "publish_repo" => {
                        if !publish_repo.is_empty() {
                            out_header.push(repo_line.clone());
                            saw_repo = true;
                        }
                        continue;
                    }
                    "publish_branch" => {
                        if !publish_repo.is_empty() || publish_branch != "main" {
                            out_header.push(branch_line.clone());
                            saw_branch = true;
                        }
                        continue;
                    }
                    _ => {}
                }
            }
        }
        out_header.push(line.to_string());
    }

    // Insert missing keys before trailing blank lines of the header so section spacing stays tidy.
    let mut trailing_blanks = Vec::new();
    while out_header.last().is_some_and(|l| l.trim().is_empty()) {
        trailing_blanks.push(out_header.pop().unwrap());
    }
    if !saw_title {
        out_header.push(title_line);
    }
    if !saw_author {
        out_header.push(author_line);
    }
    if !saw_template {
        out_header.push(template_line);
    }
    if !publish_repo.is_empty() {
        if !saw_repo {
            out_header.push(repo_line);
        }
        if !saw_branch {
            out_header.push(branch_line);
        }
    }
    if !tail.is_empty() && trailing_blanks.is_empty() {
        out_header.push(String::new());
    } else {
        while let Some(b) = trailing_blanks.pop() {
            out_header.push(b);
        }
    }

    let mut out = out_header;
    for &line in tail {
        out.push(line.to_string());
    }
    let mut joined = out.join("\n");
    if !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

pub fn load_projects() -> Vec<PathBuf> {
    let Some(path) = config_file_path("projects") else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let dir = PathBuf::from(trimmed);
        if dir.is_dir() && is_nimbus_workspace(&dir) && !out.contains(&dir) {
            out.push(dir);
        }
    }
    out
}

pub fn register_project(dir: &Path) {
    if !is_nimbus_workspace(dir) {
        return;
    }
    let mut projects = load_projects();
    let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    projects.retain(|p| p != &canonical);
    projects.insert(0, canonical);
    if let Some(path) = config_file_path("projects") {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = projects
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("\n");
        let _ = fs::write(path, body);
    }
}

fn config_file_path(name: &str) -> Option<PathBuf> {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok()?;
    Some(PathBuf::from(home).join(".config").join("nimbus").join(name))
}

pub fn load_last_workspace() -> Option<PathBuf> {
    let path = config_file_path("last_workspace")?;
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let dir = PathBuf::from(trimmed);
    if dir.is_dir() { Some(dir) } else { None }
}

pub fn save_last_workspace(dir: &Path) {
    let Some(path) = config_file_path("last_workspace") else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, dir.to_string_lossy().as_bytes());
}

pub fn load_vim_mode() -> bool {
    let Some(path) = config_file_path("vim_mode") else {
        return false;
    };
    fs::read_to_string(path)
        .ok()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("true"))
}

pub fn save_vim_mode(enabled: bool) {
    let Some(path) = config_file_path("vim_mode") else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, if enabled { "true" } else { "false" });
}

pub fn load_continuous_mode() -> bool {
    let Some(path) = config_file_path("editor_style") else {
        return true;
    };
    match fs::read_to_string(path) {
        Ok(s) => !s.trim().eq_ignore_ascii_case("blocks"),
        Err(_) => true,
    }
}

pub fn save_continuous_mode(continuous: bool) {
    let Some(path) = config_file_path("editor_style") else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, if continuous { "continuous" } else { "blocks" });
}

fn utc_ymdhms_from_epoch(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rem = (secs % 86_400) as u32;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32, hh, mm, ss)
}

fn format_utc_ymd(secs: u64) -> String {
    let (y, m, d, _, _, _) = utc_ymdhms_from_epoch(secs);
    format!("{y:04}-{m:02}-{d:02}")
}

fn format_utc_stamp(secs: u64) -> String {
    let (y, m, d, hh, mm, ss) = utc_ymdhms_from_epoch(secs);
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

pub fn today_iso() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| format_utc_ymd(d.as_secs()))
        .unwrap_or_default()
}

pub fn create_note(parent_dir: &Path, base_name: &str) -> Result<PathBuf, String> {
    let stem = base_name.trim().trim_end_matches(".md");
    let stem = if stem.is_empty() { "Untitled" } else { stem };

    let mut candidate = parent_dir.join(format!("{stem}.md"));
    let mut n = 2usize;
    while candidate.exists() {
        candidate = parent_dir.join(format!("{stem} {n}.md"));
        n += 1;
    }

    let title = candidate
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled");
    let date = today_iso();

    let initial = format!("---\ntitle: {title}\ndate: {date}\npublish: false\n---\n\n");
    fs::write(&candidate, initial).map_err(|e| e.to_string())?;
    Ok(candidate)
}

/// Creates the note a wiki link names but no note answers to, titled with the link's text.
/// `[[Name]]` lands beside the note holding the link; `[[folder/Name]]` at that path under the
/// workspace root. Characters a file name can't hold are dropped.
pub fn create_note_for_link(
    workspace_root: &Path,
    from_dir: &Path,
    target: &str,
) -> Result<PathBuf, String> {
    let clean = |part: &str| -> String {
        part.chars()
            .filter(|c| !matches!(c, '\\' | ':' | '\0' | '*' | '?' | '"' | '<' | '>' | '|'))
            .collect::<String>()
            .trim()
            .trim_start_matches('.')
            .trim_end_matches(".md")
            .trim()
            .to_string()
    };
    let parts: Vec<String> = target
        .split('/')
        .map(clean)
        .filter(|p| !p.is_empty() && p != "..")
        .collect();
    let Some((name, folders)) = parts.split_last() else {
        return Err("Link has no note name".to_string());
    };
    let dir = if folders.is_empty() {
        from_dir.to_path_buf()
    } else {
        let dir = folders.iter().fold(workspace_root.to_path_buf(), |d, f| d.join(f));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        dir
    };
    create_note(&dir, name)
}

pub fn rename_note_for_title(old_path: &Path, title: &str) -> Result<PathBuf, String> {
    let sanitized: String = title
        .trim()
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '\0'))
        .collect();
    let stem = sanitized.trim().trim_start_matches('.').trim_end_matches(".md").trim();
    if stem.is_empty() {
        return Ok(old_path.to_path_buf());
    }
    let parent = old_path.parent().ok_or("Missing parent directory")?;
    let desired = parent.join(format!("{stem}.md"));
    if desired == old_path {
        return Ok(old_path.to_path_buf());
    }
    let mut candidate = desired;
    let mut n = 2usize;
    while candidate.exists() && candidate != old_path {
        candidate = parent.join(format!("{stem} {n}.md"));
        n += 1;
    }
    if candidate == old_path {
        return Ok(old_path.to_path_buf());
    }
    fs::rename(old_path, &candidate).map_err(|e| e.to_string())?;
    Ok(candidate)
}

pub fn create_folder(parent_dir: &Path, name: &str) -> Result<PathBuf, String> {
    let clean = name.trim();
    if clean.is_empty() || clean.contains('/') || clean.contains('\\') || clean.starts_with('.') {
        return Err("Invalid folder name".to_string());
    }
    let path = parent_dir.join(clean);
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn rename_entry(old_path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let clean = new_name.trim();
    if clean.is_empty() || clean.contains('/') || clean.contains('\\') || clean.starts_with('.') {
        return Err("Invalid name".to_string());
    }
    let parent = old_path.parent().ok_or("Missing parent directory")?;
    let final_name = if old_path.is_file() && !clean.ends_with(".md") {
        format!("{clean}.md")
    } else {
        clean.to_string()
    };
    let new_path = parent.join(final_name);
    if new_path == old_path {
        return Ok(new_path);
    }
    if new_path.exists() {
        return Err("An item with that name already exists".to_string());
    }
    fs::rename(old_path, &new_path).map_err(|e| e.to_string())?;
    Ok(new_path)
}

pub fn delete_entry(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|e| e.to_string())
    } else {
        fs::remove_file(path).map_err(|e| e.to_string())
    }
}

pub fn build_site(workspace_root: &Path) -> Result<String, String> {
    let cfg = nimbus::config::SiteConfig::load(workspace_root)
        .map_err(|e| format!("Build failed: {e}"))?;
    let built = nimbus::builder::build(&cfg).map_err(|e| format!("Build failed: {e}"))?;
    let names: Vec<String> = built
        .iter()
        .map(|b| format!("{} ({})", b.target.name, b.posts))
        .collect();
    Ok(match built.as_slice() {
        [only] if only.target.is_default() => "Built .nimbus/dist".to_string(),
        _ => format!("Built {}", names.join(", ")),
    })
}

pub fn install_cli_symlink() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Cannot locate executable: {e}"))?;
    let mut candidates = vec![PathBuf::from("/usr/local/bin/nimbus")];
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(home).join(".local").join("bin").join("nimbus"));
    }

    let mut last_err = String::new();
    for dest in candidates {
        if let Some(parent) = dest.parent() {
            if fs::create_dir_all(parent).is_err() {
                continue;
            }
        }
        if dest.exists() || dest.symlink_metadata().is_ok() {
            let _ = fs::remove_file(&dest);
        }
        #[cfg(unix)]
        match std::os::unix::fs::symlink(&exe, &dest) {
            Ok(()) => return Ok(format!("Installed CLI → {}", dest.display())),
            Err(e) => last_err = format!("{}: {e}", dest.display()),
        }
        #[cfg(not(unix))]
        match fs::copy(&exe, &dest) {
            Ok(_) => return Ok(format!("Installed CLI → {}", dest.display())),
            Err(e) => last_err = format!("{}: {e}", dest.display()),
        }
    }

    Err(format!("Could not install CLI ({last_err})"))
}

pub fn publish_site(workspace_root: &Path) -> Result<String, String> {
    let cfg = nimbus::config::SiteConfig::load(workspace_root)
        .map_err(|e| format!("Build failed: {e}"))?;
    let built = nimbus::builder::build(&cfg).map_err(|e| format!("Build failed: {e}"))?;
    let default_built = built.iter().any(|b| b.target.is_default());

    let origin_url = if workspace_root.join(".git").exists() {
        run_git(workspace_root, &["remote", "get-url", "origin"])
            .ok()
            .map(|s| s.trim().to_string())
    } else {
        None
    };

    // A site published to this folder's own remote replaces the notes there, so the notes
    // aren't pushed in that case.
    let same_as_publish_repo = match &origin_url {
        Some(orig) => built.iter().any(|b| {
            b.target
                .repo
                .as_deref()
                .is_some_and(|r| normalize_git_url(r) == normalize_git_url(orig))
        }),
        None => false,
    };

    let mut pushed_private = false;
    if workspace_root.join(".git").exists() && !same_as_publish_repo {
        if default_built && cfg.publish_repo.is_none() {
            nimbus::config::ensure_pages_workflow(
                workspace_root,
                &cfg.publish_branch,
                ".nimbus/dist",
            )
            .map_err(|e| format!("Failed to write GitHub Pages workflow: {e}"))?;
        }
        run_git(workspace_root, &["add", "-A"])?;
        let status = run_git(workspace_root, &["status", "--porcelain"])?;
        if !status.trim().is_empty() {
            run_git(workspace_root, &["commit", "-m", "Update notes"])?;
        }
        if let Err(first_err) = run_git(workspace_root, &["push"]) {
            if first_err.contains("fetch first") || first_err.contains("non-fast-forward") {
                run_git(workspace_root, &["pull", "--rebase", "--autostash"])?;
                run_git(workspace_root, &["push"])?;
            } else {
                return Err(first_err);
            }
        }
        pushed_private = true;
    }

    // Push each site to its own repo; one failing doesn't stop the rest.
    let mut done = Vec::new();
    let mut failed = Vec::new();
    for site in &built {
        let t = &site.target;
        match &t.repo {
            Some(repo) => match push_compiled_dist(&t.out_dir, repo, &t.branch) {
                Ok(true) => done.push(format!("{} ✓", t.name)),
                Ok(false) => done.push(format!("{} up to date", t.name)),
                Err(err) => failed.push(format!("{}: {err}", t.name)),
            },
            // The default site without a repo deploys from the notes repo's workflow.
            None if t.is_default() => {
                if pushed_private {
                    done.push(format!("{} ✓ (via notes repo)", t.name));
                } else {
                    done.push(format!("{} built (no git repo)", t.name));
                }
            }
            None => done.push(format!("{} built only (no repo in site.toml)", t.name)),
        }
    }

    if !failed.is_empty() {
        let mut msg = format!("Publish failed for {}", failed.join("; "));
        if !done.is_empty() {
            msg.push_str(&format!(" · {}", done.join(", ")));
        }
        return Err(msg);
    }

    // One default site: the short messages from before named sites existed.
    if let [only] = built.as_slice() {
        if only.target.is_default() {
            return Ok(match (&only.target.repo, pushed_private) {
                (Some(_), true) => "Synced private repo & published site ✓".to_string(),
                (Some(_), false) => "Published compiled site ✓".to_string(),
                (None, true) => "Published ✓".to_string(),
                (None, false) => "Built .nimbus/dist (no git repo configured)".to_string(),
            });
        }
    }
    let notes = if pushed_private { "Synced notes · " } else { "" };
    Ok(format!("{notes}{}", done.join(", ")))
}

fn normalize_git_url(url: &str) -> String {
    url.trim()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .replace("https://github.com/", "git@github.com:")
        .to_lowercase()
}

/// Publishes the compiled site to `branch` of `remote` as one new commit on top of what the
/// branch already holds, never rewriting it: earlier publishes stay in its history. Returns
/// whether there was anything new to push.
fn push_compiled_dist(dist_dir: &Path, remote: &str, branch: &str) -> Result<bool, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stage = std::env::temp_dir().join(format!("nimbus-pub-{}-{nanos}", std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    let result = publish_from_stage(&stage, dist_dir, remote, branch);
    let _ = fs::remove_dir_all(&stage);
    result
}

fn publish_from_stage(
    stage: &Path,
    dist_dir: &Path,
    remote: &str,
    branch: &str,
) -> Result<bool, String> {
    // Start from the branch as it is (only its tip is needed to add a commit on top). A
    // repo or branch that doesn't exist yet starts empty.
    let parent = stage.parent().ok_or("Bad staging directory")?;
    let stage_str = stage.to_string_lossy().to_string();
    let cloned = run_git(
        parent,
        &["clone", "--quiet", "--depth", "1", "--single-branch", "--branch", branch, remote, &stage_str],
    )
    .is_ok();
    if !cloned {
        let _ = fs::remove_dir_all(stage);
        fs::create_dir_all(stage).map_err(|e| e.to_string())?;
        run_git(stage, &["init", "-q", "-b", branch])?;
    }

    // The new commit's files are exactly the fresh build.
    clear_worktree(stage)?;
    copy_dir_recursive(dist_dir, stage)?;
    nimbus::config::ensure_pages_workflow(stage, branch, ".")
        .map_err(|e| format!("Failed to write GitHub Pages workflow: {e}"))?;

    run_git(stage, &["add", "-A"])?;
    let status = run_git(stage, &["status", "--porcelain"])?;
    if status.trim().is_empty() {
        return Ok(false);
    }
    let date = today_iso();
    let message = if date.is_empty() {
        "Publish compiled site".to_string()
    } else {
        format!("Publish compiled site ({date})")
    };
    run_git(stage, &["commit", "-q", "-m", &message])?;

    let refspec = format!("HEAD:refs/heads/{branch}");
    if let Err(first_err) = run_git(stage, &["push", remote, &refspec]) {
        if !(first_err.contains("fetch first") || first_err.contains("non-fast-forward")) {
            return Err(first_err);
        }
        // Someone pushed meanwhile: put this build on top of their latest commit instead.
        run_git(stage, &["fetch", "--quiet", "--depth", "1", remote, branch])?;
        run_git(stage, &["reset", "--soft", "FETCH_HEAD"])?;
        run_git(stage, &["commit", "-q", "--allow-empty", "-m", &message])?;
        run_git(stage, &["push", remote, &refspec])?;
    }
    Ok(true)
}

/// Removes everything in `dir` except its `.git`.
fn clear_worktree(dir: &Path) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.filter_map(Result::ok) {
        if entry.file_name() == ".git" {
            continue;
        }
        let path = entry.path();
        let res = if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        res.map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let entries = fs::read_dir(src).map_err(|e| e.to_string())?;
    for entry in entries.filter_map(Result::ok) {
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn run_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("git {}: {e}", args.join(" ")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        return Err(format!("git {} failed: {detail}", args[0]));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn is_image_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "avif"
    )
}

pub fn save_pasted_png(workspace_root: &Path, png_bytes: &[u8]) -> Result<String, String> {
    let images_dir = workspace_root.join(NIMBUS_DIR).join("images");
    fs::create_dir_all(&images_dir).map_err(|e| e.to_string())?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| format_utc_stamp(d.as_secs()))
        .unwrap_or_else(|_| "image".to_string());

    let mut filename = format!("pasted-{stamp}.png");
    let mut dest = images_dir.join(&filename);
    let mut n = 2usize;
    while dest.exists() {
        filename = format!("pasted-{stamp}-{n}.png");
        dest = images_dir.join(&filename);
        n += 1;
    }

    fs::write(&dest, png_bytes).map_err(|e| e.to_string())?;
    Ok(format!("./images/{filename}"))
}

pub fn import_image_file(workspace_root: &Path, src: &Path) -> Result<(String, String), String> {
    if !is_image_file(src) {
        return Err("Unsupported image format".to_string());
    }
    let images_dir = workspace_root.join(NIMBUS_DIR).join("images");
    fs::create_dir_all(&images_dir).map_err(|e| e.to_string())?;

    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image")
        .to_string();
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();

    let mut filename = format!("{stem}.{ext}");
    let mut dest = images_dir.join(&filename);
    if dest != src {
        let mut n = 2usize;
        while dest.exists() {
            filename = format!("{stem}-{n}.{ext}");
            dest = images_dir.join(&filename);
            n += 1;
        }
        fs::copy(src, &dest).map_err(|e| e.to_string())?;
    }

    let caption = stem.replace(['-', '_'], " ");
    Ok((caption, format!("./images/{filename}")))
}

pub fn list_all_notes(root_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    collect_all_notes(root_dir, root_dir, &mut out);
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then_with(|| a.0.cmp(&b.0)));
    out
}

fn collect_all_notes(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if ft.is_dir() {
            if !is_ignored_dir(&name) {
                collect_all_notes(root, &path, out);
            }
        } else if name.ends_with(".md") {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .trim_end_matches(".md")
                .to_string();
            out.push((rel, path));
        }
    }
}

/// Whether a note publishes to any site (its `publish:` names one).
pub fn is_note_published(path: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(path) else {
        return false;
    };
    let (fm, _) = nimbus::markdown::split_frontmatter(&raw);
    for line in fm.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("publish") {
                return !nimbus::markdown::parse_publish_value(v.trim()).is_empty();
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_linked_note_beside_or_under_root() {
        let root = std::env::temp_dir().join(format!("nimbus-link-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let here = root.join("journal");
        fs::create_dir_all(&here).unwrap();

        let a = create_note_for_link(&root, &here, "Quarter: Plan").unwrap();
        assert_eq!(a, here.join("Quarter Plan.md"));
        let raw = fs::read_to_string(&a).unwrap();
        assert!(raw.contains("title: Quarter Plan\n"));
        assert!(raw.contains("publish: false"));

        let b = create_note_for_link(&root, &here, "ideas/Big Idea").unwrap();
        assert_eq!(b, root.join("ideas").join("Big Idea.md"));

        assert!(create_note_for_link(&root, &here, "../..").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    fn commit_count(repo: &Path, branch: &str) -> usize {
        run_git(repo, &["rev-list", "--count", branch]).unwrap().trim().parse().unwrap()
    }

    #[test]
    fn publishing_keeps_earlier_commits() {
        let has_identity = run_git(Path::new("."), &["config", "user.email"])
            .is_ok_and(|e| !e.trim().is_empty());
        if !has_identity {
            eprintln!("skipping: no git identity configured");
            return;
        }
        let root = std::env::temp_dir().join(format!("nimbus-pub-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let remote = root.join("site.git");
        let dist = root.join("dist");
        fs::create_dir_all(&dist).unwrap();
        run_git(&root, &["init", "-q", "--bare", "-b", "main", "site.git"]).unwrap();
        let url = remote.to_string_lossy().to_string();

        // First publish creates the branch.
        fs::write(dist.join("index.html"), "v1").unwrap();
        assert!(push_compiled_dist(&dist, &url, "main").unwrap());
        assert_eq!(commit_count(&remote, "main"), 1);

        // Unchanged build: nothing pushed.
        assert!(!push_compiled_dist(&dist, &url, "main").unwrap());

        // Changed build adds a commit on top; files from the old build are gone.
        fs::write(dist.join("index.html"), "v2").unwrap();
        fs::write(dist.join("new.html"), "new").unwrap();
        assert!(push_compiled_dist(&dist, &url, "main").unwrap());
        assert_eq!(commit_count(&remote, "main"), 2);
        let tree = run_git(&remote, &["ls-tree", "--name-only", "main"]).unwrap();
        assert!(tree.contains("new.html") && tree.contains("index.html"));

        fs::remove_file(dist.join("new.html")).unwrap();
        assert!(push_compiled_dist(&dist, &url, "main").unwrap());
        assert_eq!(commit_count(&remote, "main"), 3);
        let tree = run_git(&remote, &["ls-tree", "--name-only", "main"]).unwrap();
        assert!(!tree.contains("new.html"));

        // A commit made elsewhere (say, a CNAME edited on GitHub) survives the next publish.
        let other = root.join("other").to_string_lossy().to_string();
        run_git(&root, &["clone", "-q", "-b", "main", &url, &other]).unwrap();
        fs::write(root.join("other/NOTE.txt"), "hi").unwrap();
        run_git(Path::new(&other), &["add", "-A"]).unwrap();
        run_git(Path::new(&other), &["commit", "-q", "-m", "outside change"]).unwrap();
        run_git(Path::new(&other), &["push", "-q", "origin", "main"]).unwrap();
        fs::write(dist.join("index.html"), "v3").unwrap();
        assert!(push_compiled_dist(&dist, &url, "main").unwrap());
        assert_eq!(commit_count(&remote, "main"), 5);
        let log = run_git(&remote, &["log", "--format=%s", "main"]).unwrap();
        assert!(log.contains("outside change"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn publishes_each_site_to_its_own_repo() {
        let has_identity = run_git(Path::new("."), &["config", "user.email"])
            .is_ok_and(|e| !e.trim().is_empty());
        if !has_identity {
            eprintln!("skipping: no git identity configured");
            return;
        }
        let root = std::env::temp_dir().join(format!("nimbus-multipub-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let ws = root.join("notes");
        fs::create_dir_all(ws.join(".nimbus")).unwrap();
        run_git(&root, &["init", "-q", "--bare", "-b", "main", "blog.git"]).unwrap();
        run_git(&root, &["init", "-q", "--bare", "-b", "main", "work.git"]).unwrap();
        let blog = root.join("blog.git");
        let work = root.join("work.git");
        fs::write(
            ws.join(".nimbus/site.toml"),
            format!(
                "title = \"Blog\"\npublish_repo = \"{}\"\n\n[sites.work]\nrepo = \"{}\"\n\n[sites.draft]\n",
                blog.display(),
                work.display()
            ),
        )
        .unwrap();
        let note = |file: &str, publish: &str| {
            fs::write(
                ws.join(file),
                format!("---\ntitle: {file}\npublish: {publish}\n---\n\nx\n"),
            )
            .unwrap();
        };
        note("a.md", "true");
        note("b.md", "work");
        note("c.md", "[true, work]");
        note("d.md", "false");

        let msg = publish_site(&ws).unwrap();
        assert!(msg.contains("default ✓") && msg.contains("work ✓"), "{msg}");
        assert!(msg.contains("draft built only"), "{msg}");

        let tree = |repo: &Path| run_git(repo, &["ls-tree", "-r", "--name-only", "main"]).unwrap();
        let blog_tree = tree(&blog);
        let work_tree = tree(&work);
        assert!(blog_tree.contains("posts/a.html") && blog_tree.contains("posts/c.html"));
        assert!(!blog_tree.contains("posts/b.html") && !blog_tree.contains("posts/d.html"));
        assert!(work_tree.contains("posts/b.html") && work_tree.contains("posts/c.html"));
        assert!(!work_tree.contains("posts/a.html"));

        // Publishing again with nothing new keeps both histories as they are.
        let msg = publish_site(&ws).unwrap();
        assert!(msg.contains("default up to date") && msg.contains("work up to date"), "{msg}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn utc_date_and_stamp_match_epoch() {
        assert_eq!(format_utc_ymd(0), "1970-01-01");
        assert_eq!(format_utc_stamp(0), "19700101-000000");
        assert_eq!(format_utc_ymd(1_700_000_000), "2023-11-14");
        assert_eq!(format_utc_stamp(1_700_000_000), "20231114-221320");
    }

    #[test]
    fn re_running_onboarding_preserves_sites_and_extra_keys() {
        let root = std::env::temp_dir().join(format!("nimbus-onb-preserve-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(NIMBUS_DIR)).unwrap();
        let initial = "\
title = \"Old\"
author = \"Old Author\"
tagline = \"Keep me\"
cname = \"blog.example.com\"
template = \"editorial\"

[sites.work]
title = \"Work\"
repo = \"git@x:me/work.git\"
";
        fs::write(root.join(NIMBUS_DIR).join("site.toml"), initial).unwrap();

        let opts = WorkspaceInitOptions {
            title: "New \"Quoted\" Title".to_string(),
            author: "Ana".to_string(),
            template: "developer".to_string(),
            publish_repo: "git@x:me/main.git".to_string(),
            publish_branch: "gh-pages".to_string(),
        };
        init_nimbus_workspace_with_options(&root, &opts).unwrap();

        let updated = fs::read_to_string(root.join(NIMBUS_DIR).join("site.toml")).unwrap();
        assert!(updated.contains("tagline = \"Keep me\""), "{updated}");
        assert!(updated.contains("cname = \"blog.example.com\""), "{updated}");
        assert!(updated.contains("[sites.work]"), "{updated}");
        assert!(updated.contains("repo = \"git@x:me/work.git\""), "{updated}");

        assert!(updated.contains(r#"title = "New \"Quoted\" Title""#), "{updated}");
        let cfg = nimbus::config::SiteConfig::load(&root).unwrap();
        assert_eq!(cfg.author, "Ana");
        assert_eq!(cfg.template, "developer");
        let _ = fs::remove_dir_all(&root);
    }
}
