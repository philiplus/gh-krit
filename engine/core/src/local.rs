use crate::error::{Error, Result};
use crate::github::unix_now;
use crate::model::Visibility;
use crate::snapshot::{Snapshot, Target, wanted};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

const SKIP: &[&str] = &[".git", "node_modules", "target", ".venv", "__pycache__"];
const MAX_FILES: usize = 50_000;
const MAX_BYTES: u64 = 400_000;

pub(crate) fn read(path: &Path) -> Result<Snapshot> {
    let root = path.canonicalize().map_err(Error::io(path))?;
    if !root.is_dir() {
        return Err(Error::Invalid(format!("{} isn't a folder", root.display())));
    }
    let mut warnings =
        vec!["Local folder: checks that only GitHub can answer are shown as unknown.".to_string()];
    let files = match git(&root, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"]) {
        Some(out) => out.split('\0').filter(|f| !f.is_empty()).map(Into::into).collect(),
        None => {
            warnings.push("Not a Git repository, so every file in the folder counts.".into());
            let mut files = Vec::new();
            walk(&root, "", &mut files)?;
            files
        }
    };
    // Deleted but still in the index.
    let mut files: Vec<String> = files.into_iter().filter(|f: &String| root.join(f).symlink_metadata().is_ok()).collect();
    files.sort();
    files.dedup();
    let mut texts = BTreeMap::new();
    for f in wanted(&files) {
        let p = root.join(&f);
        // A link could point outside the folder.
        let plain = p.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES);
        if plain && let Ok(bytes) = std::fs::read(&p) {
            texts.insert(f, String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    let idle_days = git(&root, &["log", "-1", "--format=%ct"])
        .and_then(|t| t.trim().parse::<i64>().ok())
        .map(|t| ((unix_now() - t) / 86_400).max(0));
    Ok(Snapshot {
        name: root.file_name().map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into_owned()),
        target: Target::Local { path: root },
        visibility: Visibility::Public,
        files,
        texts,
        idle_days,
        github: None,
        warnings,
    })
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    // fsmonitor is a command the folder's own config could name.
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn walk(root: &Path, rel: &str, out: &mut Vec<String>) -> Result<()> {
    let dir = root.join(rel);
    for e in std::fs::read_dir(&dir).map_err(Error::io(&dir))? {
        let e = e.map_err(Error::io(&dir))?;
        let name = e.file_name().to_string_lossy().into_owned();
        let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let kind = e.file_type().map_err(Error::io(&e.path()))?;
        if kind.is_dir() {
            if !SKIP.contains(&name.as_str()) {
                walk(root, &path, out)?;
            }
        } else {
            out.push(path);
        }
        if out.len() > MAX_FILES {
            return Err(Error::Invalid(format!("{} has over {MAX_FILES} files; is it a project folder?", root.display())));
        }
    }
    Ok(())
}
