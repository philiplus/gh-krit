use crate::error::{Error, Result};
use crate::model::Visibility;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    GitHub { owner: String, name: String },
    Local { path: PathBuf },
}

impl Target {
    /// Accepts `owner/repo`, a GitHub URL, or a folder path (`.`, `/…`, `./…`, `~/…`).
    pub fn parse(input: &str) -> Result<Target> {
        let input = input.trim();
        if let Some(rest) = input.strip_prefix("~/") {
            let home = std::env::var_os("HOME")
                .ok_or_else(|| Error::Invalid("HOME isn't set, so ~ can't be resolved".into()))?;
            return Ok(Target::Local { path: PathBuf::from(home).join(rest) });
        }
        if input.starts_with(['.', '/']) {
            return Ok(Target::Local { path: input.into() });
        }
        let slug = ["https://github.com/", "http://github.com/", "git@github.com:", "github.com/"]
            .iter()
            .find_map(|p| input.strip_prefix(p))
            .unwrap_or(input);
        let slug = slug.split(['?', '#']).next().unwrap_or(slug);
        let mut parts = slug.split('/').filter(|p| !p.is_empty());
        let is_name = |s: &str| {
            s != "."
                && s != ".."
                && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        match (parts.next(), parts.next()) {
            (Some(owner), Some(name)) if is_name(owner) && is_name(name) => Ok(Target::GitHub {
                owner: owner.into(),
                name: name.strip_suffix(".git").unwrap_or(name).into(),
            }),
            _ => Err(Error::Invalid(format!(
                "\"{input}\" isn't owner/repo, a GitHub URL or a folder path"
            ))),
        }
    }
}

/// Everything the checks look at, read once. Checks never do I/O themselves.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub target: Target,
    pub name: String,
    pub visibility: Visibility,
    /// Tracked files, as paths from the root.
    pub files: Vec<String>,
    /// Contents of the files the checks read.
    pub texts: BTreeMap<String, String>,
    /// Days since the last commit or push.
    pub idle_days: Option<i64>,
    /// None for a local folder.
    pub github: Option<GitHubFacts>,
    pub warnings: Vec<String>,
}

/// What only GitHub knows. An inner `Option` is None when GitHub wouldn't tell us.
#[derive(Debug, Clone, Default)]
pub struct GitHubFacts {
    pub description: String,
    pub homepage: String,
    pub topics: Vec<String>,
    pub custom_social_preview: bool,
    pub stars: u64,
    pub language: Option<String>,
    pub license: Option<String>,
    pub archived: bool,
    pub default_branch: String,
    pub head: String,
    pub can_push: bool,
    pub can_admin: bool,
    pub discussions: bool,
    pub labels: Vec<String>,
    pub open_milestones: u64,
    pub projects: Option<u64>,
    pub releases: u64,
    pub latest_release: Option<Release>,
    pub code_of_conduct: bool,
    pub contributing: bool,
    pub security_policy: bool,
    pub issue_templates: Vec<String>,
    pub pr_template: bool,
    pub pages: Option<Pages>,
    pub rulesets: Option<u64>,
    pub branch_protected: Option<bool>,
    /// Finished runs on the default branch: (succeeded, total).
    pub runs: Option<(u64, u64)>,
    pub codeql_default_setup: Option<bool>,
    pub push_protection: Option<bool>,
    pub vulnerability_alerts: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct Release {
    pub tag: String,
    pub immutable: bool,
    pub assets: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pages {
    Off,
    Workflow(String),
    Branch(String),
}

impl Snapshot {
    /// Whether file fixes can be delivered: always to a folder, and to a GitHub repo when the
    /// account that read it may push.
    pub fn can_send_files(&self) -> bool {
        self.github.as_ref().is_none_or(|g| g.can_push && !g.archived)
    }

    /// The tracked path equal to one of `names`, ignoring case.
    pub fn find(&self, names: &[&str]) -> Option<&str> {
        names.iter().find_map(|n| {
            self.files.iter().find(|f| f.eq_ignore_ascii_case(n)).map(String::as_str)
        })
    }

    /// A community file in the root, `.github/` or `docs/`, with any of the usual extensions.
    pub fn find_doc(&self, stem: &str) -> Option<&str> {
        self.files.iter().map(String::as_str).find(|f| {
            let (dir, file) = f.rsplit_once('/').unwrap_or(("", f));
            let base = file.split_once('.').map_or(file, |(b, _)| b);
            let ext = file.rsplit_once('.').map_or("", |(_, e)| e);
            ["", ".github", "docs"].iter().any(|d| dir.eq_ignore_ascii_case(d))
                && base.eq_ignore_ascii_case(stem)
                && matches!(ext.to_ascii_lowercase().as_str(), "" | "md" | "txt" | "rst" | "adoc")
        })
    }

    pub fn has_under(&self, dir: &str) -> bool {
        self.under(dir).next().is_some()
    }

    pub fn under<'a>(&'a self, dir: &'a str) -> impl Iterator<Item = &'a str> {
        self.files.iter().map(String::as_str).filter(move |f| f.starts_with(dir))
    }

    pub fn text(&self, path: &str) -> &str {
        self.texts.get(path).map_or("", String::as_str)
    }

    pub fn readme(&self) -> Option<&str> {
        self.find_doc("README")
    }

    /// Workflow files with their text.
    pub fn workflows(&self) -> impl Iterator<Item = (&str, &str)> {
        self.texts
            .iter()
            .filter(|(p, _)| is_workflow(p))
            .map(|(p, t)| (p.as_str(), t.as_str()))
    }
}

pub(crate) fn is_workflow(path: &str) -> bool {
    path.strip_prefix(".github/workflows/")
        .is_some_and(|f| !f.contains('/') && (f.ends_with(".yml") || f.ends_with(".yaml")))
}

/// At most this many workflows are read; a few repositories have hundreds.
pub(crate) const MAX_WORKFLOWS: usize = 30;

/// The files whose contents the checks need.
pub(crate) fn wanted(files: &[String]) -> Vec<String> {
    const EXACT: &[&str] = &[
        "agents.md", "claude.md", "gemini.md", "llms.txt", "architecture.md", "package.json",
        "cargo.toml", "pyproject.toml", "go.mod", "cmakelists.txt", ".gitignore",
        ".github/copilot-instructions.md", ".github/dependabot.yml", ".github/dependabot.yaml",
        ".pre-commit-config.yaml", "license", "license.md", "license.txt", "copying",
    ];
    let mut out: Vec<String> = files
        .iter()
        .filter(|f| {
            let l = f.to_ascii_lowercase();
            EXACT.contains(&l.as_str())
                || l.rsplit('/').next().is_some_and(|n| n.starts_with("readme"))
                    && matches!(l.rsplit_once('/').map_or("", |(d, _)| d), "" | ".github" | "docs")
        })
        .cloned()
        .collect();
    // Hand-written workflows first: generated .lock.yml files are the ones to drop.
    let mut flows: Vec<&String> = files.iter().filter(|f| is_workflow(f)).collect();
    flows.sort_by_key(|f| f.ends_with(".lock.yml"));
    out.extend(flows.into_iter().take(MAX_WORKFLOWS).cloned());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_targets() {
        let gh = Target::GitHub { owner: "cli".into(), name: "cli".into() };
        for s in ["cli/cli", "https://github.com/cli/cli", "git@github.com:cli/cli.git", "https://github.com/cli/cli/tree/trunk?x=1"] {
            assert_eq!(Target::parse(s).unwrap(), gh, "{s}");
        }
        assert!(matches!(Target::parse(".").unwrap(), Target::Local { .. }));
        for s in ["", "cli", "a b/c", "a/.."] {
            assert!(Target::parse(s).is_err(), "{s}");
        }
    }
}
