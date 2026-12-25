//! The only code that changes anything. File fixes become one pull request (or uncommitted files
//! in a local folder); settings change one at a time, and only from the value the user saw.

use crate::auth::Access;
use crate::error::{Error, Result};
use crate::fixes::{Fix, SettingFix, SettingKey, combine, valid_topic};
use crate::github::{Client, unix_now};
use crate::snapshot::{Snapshot, Target};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Component, Path};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "bindings", derive(uniffi::Enum))]
pub enum Applied {
    PullRequest { url: String },
    Files(Vec<String>),
}

pub fn apply_files(snap: &Snapshot, access: &Access, fixes: &[&Fix]) -> Result<Applied> {
    let edits = combine(snap, fixes)?;
    if edits.is_empty() {
        return Err(Error::Invalid("none of the chosen fixes change files".into()));
    }
    let root = match &snap.target {
        Target::Local { path } => path,
        Target::GitHub { .. } => return pull_request(snap, access, fixes),
    };
    // Check everything before writing anything.
    for e in &edits {
        let path = inside(root, &e.path)?;
        let now = match std::fs::read(&path) {
            Ok(b) => Some(String::from_utf8_lossy(&b).into_owned()),
            Err(x) if x.kind() == std::io::ErrorKind::NotFound => None,
            Err(x) => return Err(Error::io(&path)(x)),
        };
        if now != e.before {
            return Err(Error::Invalid(format!("{} changed since it was read; critique the folder again", e.path)));
        }
    }
    let mut done = Vec::new();
    for e in edits {
        let path = root.join(&e.path);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(Error::io(dir))?;
        }
        std::fs::write(&path, &e.after).map_err(Error::io(&path))?;
        done.push(e.path);
    }
    Ok(Applied::Files(done))
}

/// Refuses paths that leave the folder, directly or through a link.
fn inside(root: &Path, rel: &str) -> Result<std::path::PathBuf> {
    let bad = || Error::Invalid(format!("{rel} is outside the folder"));
    let mut path = root.to_path_buf();
    for c in Path::new(rel).components() {
        let Component::Normal(c) = c else { return Err(bad()) };
        path.push(c);
        if path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return Err(bad());
        }
    }
    Ok(path)
}

fn pull_request(snap: &Snapshot, access: &Access, fixes: &[&Fix]) -> Result<Applied> {
    let g = snap.github.as_ref().ok_or_else(|| Error::Invalid("not a GitHub repo".into()))?;
    if g.archived {
        return Err(Error::Invalid(format!("{} is archived", snap.name)));
    }
    if !g.can_push {
        return Err(Error::Auth(format!("{} can't push to {}", access.login.as_deref().unwrap_or("this account"), snap.name)));
    }
    let gh = Client::new(access)?;
    let repo = format!("repos/{}", snap.name);
    let text = |v: &Value, what: &str| -> Result<String> {
        v.as_str().map(Into::into).ok_or_else(|| Error::Invalid(format!("GitHub sent no {what}")))
    };
    let base = gh.get(&format!("{repo}/git/commits/{}", g.head))?;
    let files: Vec<Value> = combine(snap, fixes)?
        .iter()
        .map(|e| json!({"path": e.path, "mode": "100644", "type": "blob", "content": e.after}))
        .collect();
    let tree = gh.call("POST", &format!("{repo}/git/trees"), Some(&json!({"base_tree": text(&base["tree"]["sha"], "tree")?, "tree": files})))?;
    let title = if fixes.len() == 1 { fixes[0].title.clone() } else { "Improve repository setup".into() };
    let commit = gh.call("POST", &format!("{repo}/git/commits"), Some(&json!({"message": title, "tree": text(&tree["sha"], "tree")?, "parents": [g.head]})))?;
    let branch = format!("gh-krit/fixes-{}", unix_now());
    gh.call("POST", &format!("{repo}/git/refs"), Some(&json!({"ref": format!("refs/heads/{branch}"), "sha": text(&commit["sha"], "commit")?})))?;

    let mut body = String::from("Suggested by gh-krit:\n\n");
    for f in fixes {
        body.push_str(&format!("- {}\n", f.title));
        if let Some(n) = &f.note {
            body.push_str(&format!("  - {n}\n"));
        }
    }
    let pr = json!({"title": title, "head": branch, "base": g.default_branch, "body": body});
    match gh.call("POST", &format!("{repo}/pulls"), Some(&pr)) {
        Ok(v) => Ok(Applied::PullRequest { url: text(&v["html_url"], "address")? }),
        Err(e) => {
            // Don't leave a branch nobody asked for.
            let _ = gh.call("DELETE", &format!("{repo}/git/refs/heads/{branch}"), None);
            Err(e)
        }
    }
}

/// Changes one setting to `value` (ignored for on/off settings). Ask the user first.
pub fn apply_setting(snap: &Snapshot, access: &Access, fix: &SettingFix, value: &str) -> Result<()> {
    let value = value.trim();
    let repo = match &snap.target {
        Target::GitHub { .. } => format!("repos/{}", snap.name),
        Target::Local { .. } => return Err(Error::Invalid("a local folder has no GitHub settings".into())),
    };
    let topics: Vec<&str> = value.split([',', ' ']).filter(|t| !t.is_empty()).collect();
    match fix.key {
        SettingKey::Description if value.is_empty() || value.chars().count() > 350 => {
            return Err(Error::Invalid("the description must be 1 to 350 characters".into()));
        }
        SettingKey::Homepage if !value.starts_with("https://") && !value.starts_with("http://") => {
            return Err(Error::Invalid("the website must start with https://".into()));
        }
        SettingKey::Topics if topics.is_empty() || topics.len() > 20 || !topics.iter().all(|t| valid_topic(t)) => {
            return Err(Error::Invalid("use 1 to 20 topics of lowercase letters, digits and dashes".into()));
        }
        _ => {}
    }
    let gh = Client::new(access)?;
    if fix.editable {
        let r = gh.get(&repo)?;
        let now = match fix.key {
            SettingKey::Description => r["description"].as_str().unwrap_or_default().to_string(),
            SettingKey::Homepage => r["homepage"].as_str().unwrap_or_default().to_string(),
            _ => r["topics"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        };
        let sorted = |s: &str| {
            let mut v: Vec<String> = s.split(", ").map(Into::into).collect();
            v.sort();
            v
        };
        let same = if fix.key == SettingKey::Topics { sorted(&now) == sorted(&fix.current) } else { now == fix.current };
        if !same {
            return Err(Error::Invalid(format!("it changed on GitHub since it was read, to \"{now}\"; critique again")));
        }
    }
    let (method, path, body) = match fix.key {
        SettingKey::Description => ("PATCH", repo, json!({"description": value})),
        SettingKey::Homepage => ("PATCH", repo, json!({"homepage": value})),
        SettingKey::Topics => ("PUT", format!("{repo}/topics"), json!({"names": topics})),
        SettingKey::Discussions => ("PATCH", repo, json!({"has_discussions": true})),
        SettingKey::CodeqlDefaultSetup => ("PATCH", format!("{repo}/code-scanning/default-setup"), json!({"state": "configured"})),
        SettingKey::PushProtection => (
            "PATCH",
            repo,
            json!({"security_and_analysis": {"secret_scanning": {"status": "enabled"}, "secret_scanning_push_protection": {"status": "enabled"}}}),
        ),
        SettingKey::DefaultBranchRuleset => (
            "POST",
            format!("{repo}/rulesets"),
            json!({
                "name": "Protect default branch",
                "target": "branch",
                "enforcement": "active",
                "conditions": {"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []}},
                "rules": [{"type": "deletion"}, {"type": "non_fast_forward"}],
            }),
        ),
    };
    gh.call(method, &path, Some(&body)).map(|_| ())
}
