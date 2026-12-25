//! Turns findings into fixes: files to add, small edits, and GitHub settings.

use crate::error::{Error, Result};
use crate::github::unix_now;
use crate::markdown;
use crate::model::{Critique, Status, Visibility};
use crate::snapshot::{GitHubFacts, Pages, Snapshot, Target};
use crate::workflow::Workflow;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Fix {
    /// Unique in a plan. The check's id, with a suffix when a check has several fixes.
    pub id: String,
    pub check: String,
    pub title: String,
    pub gain: f64,
    /// Something to know before applying it.
    pub note: Option<String>,
    pub kind: FixKind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "bindings", derive(uniffi::Enum))]
pub enum FixKind {
    Files(Vec<FileFix>),
    Setting(SettingFix),
    /// Nothing we can do for you; the text says how.
    Guide(String),
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct FileFix {
    pub path: String,
    pub change: Change,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "bindings", derive(uniffi::Enum))]
pub enum Change {
    Create(String),
    Append(String),
    /// Put the text before the first line that equals `line`.
    InsertBefore { line: String, text: String },
}

/// The result of all selected fixes on one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct FileEdit {
    pub path: String,
    pub before: Option<String>,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct DiffLine {
    pub text: String,
    pub added: bool,
}

impl FileEdit {
    /// The file after the edit. Fixes only ever add lines, so walking both texts is an exact diff.
    pub fn lines(&self) -> Vec<DiffLine> {
        let mut old = self.before.as_deref().unwrap_or("").lines().peekable();
        self.after.lines().map(|l| DiffLine { text: l.into(), added: old.next_if_eq(&l).is_none() }).collect()
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct SettingFix {
    pub key: SettingKey,
    pub current: String,
    pub proposed: String,
    /// The user should check or write the value; `proposed` is only a suggestion.
    pub editable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "bindings", derive(uniffi::Enum))]
pub enum SettingKey {
    Description,
    Homepage,
    Topics,
    Discussions,
    CodeqlDefaultSetup,
    PushProtection,
    DefaultBranchRuleset,
}

/// Applies the file changes in order, so several fixes can touch one file.
pub fn combine(snap: &Snapshot, fixes: &[&Fix]) -> Result<Vec<FileEdit>> {
    let mut out: Vec<FileEdit> = Vec::new();
    for fix in fixes {
        let FixKind::Files(files) = &fix.kind else { continue };
        for f in files {
            let at = match out.iter().position(|e| e.path == f.path) {
                Some(i) => i,
                None => {
                    let before = snap.texts.get(&f.path).cloned();
                    out.push(FileEdit { path: f.path.clone(), after: before.clone().unwrap_or_default(), before });
                    out.len() - 1
                }
            };
            let e = &mut out[at];
            match &f.change {
                Change::Create(text) => {
                    if !e.after.is_empty() || snap.find(&[&f.path]).is_some() {
                        return Err(Error::Invalid(format!("{} already exists", f.path)));
                    }
                    e.after = text.clone();
                }
                Change::Append(text) => {
                    if !e.after.ends_with('\n') {
                        e.after.push('\n');
                    }
                    e.after.push_str(text);
                }
                Change::InsertBefore { line, text } => {
                    let mut at = 0;
                    let found = e.after.split_inclusive('\n').any(|l| {
                        let hit = l.trim_end() == line;
                        if !hit {
                            at += l.len();
                        }
                        hit
                    });
                    if !found {
                        return Err(Error::Invalid(format!("{} has no \"{line}\" line", f.path)));
                    }
                    e.after.insert_str(at, text);
                }
            }
        }
    }
    Ok(out)
}

/// Every check not fully earned, largest gain first, with the best fix we have for it.
pub fn plan(snap: &Snapshot, critique: &Critique) -> Vec<Fix> {
    let maker = Maker::new(snap);
    let mut out = Vec::new();
    for f in &critique.findings {
        if !matches!(f.status, Status::Partial | Status::Fail) {
            continue;
        }
        let made = maker.make(&f.check.id);
        if made.is_empty() {
            out.push(Fix {
                id: f.check.id.clone(),
                check: f.check.id.clone(),
                title: f.check.title.clone(),
                gain: f.gain,
                note: None,
                kind: FixKind::Guide(f.check.tip.clone()),
            });
        }
        for (i, m) in made.into_iter().enumerate() {
            out.push(Fix {
                id: if i == 0 { f.check.id.clone() } else { format!("{}_{}", f.check.id, i + 1) },
                check: f.check.id.clone(),
                title: m.title,
                // The first fix is the one that earns the points.
                gain: if i == 0 { f.gain } else { 0.0 },
                note: m.note,
                kind: m.kind,
            });
        }
    }
    out.sort_by(|a, b| b.gain.total_cmp(&a.gain));
    out
}

struct Made {
    title: String,
    note: Option<String>,
    kind: FixKind,
}

impl Made {
    fn note(mut self, n: impl Into<String>) -> Made {
        self.note = Some(n.into());
        self
    }
}

fn create(path: &str, text: impl Into<String>) -> Made {
    Made {
        title: format!("Add {path}"),
        note: None,
        kind: FixKind::Files(vec![FileFix { path: path.into(), change: Change::Create(text.into()) }]),
    }
}

fn setting(title: &str, key: SettingKey, current: impl Into<String>, proposed: impl Into<String>, editable: bool) -> Made {
    Made {
        title: title.into(),
        note: None,
        kind: FixKind::Setting(SettingFix { key, current: current.into(), proposed: proposed.into(), editable }),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stack {
    Rust,
    Node,
    Python,
    Go,
    Other,
}

const CHECKOUT: &str = "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1";

struct Maker<'a> {
    snap: &'a Snapshot,
    stack: Stack,
    flows: Vec<Workflow>,
}

impl<'a> Maker<'a> {
    fn new(snap: &'a Snapshot) -> Self {
        let has = |f: &str| snap.find(&[f]).is_some();
        let stack = if has("Cargo.toml") {
            Stack::Rust
        } else if has("package.json") {
            Stack::Node
        } else if has("pyproject.toml") || has("requirements.txt") {
            Stack::Python
        } else if has("go.mod") {
            Stack::Go
        } else {
            Stack::Other
        };
        let flows = snap.workflows().filter_map(|(p, t)| Workflow::parse(p, t)).collect();
        Maker { snap, stack, flows }
    }

    fn private(&self) -> bool {
        self.snap.visibility == Visibility::Private
    }

    fn owner(&self) -> Option<&str> {
        match &self.snap.target {
            Target::GitHub { .. } => self.snap.name.split('/').next(),
            Target::Local { .. } => None,
        }
    }

    fn title(&self) -> &str {
        self.snap.name.rsplit('/').next().unwrap_or(&self.snap.name)
    }

    /// Settings can only be changed by an admin; others get the tip instead.
    fn admin(&self) -> Option<&GitHubFacts> {
        self.snap.github.as_ref().filter(|g| g.can_admin && !g.archived)
    }

    /// (install, build, test, lint); empty strings where unknown.
    fn commands(&self) -> [String; 4] {
        let s = |a: [&str; 4]| a.map(String::from);
        match self.stack {
            Stack::Rust => s(["", "cargo build", "cargo test", "cargo clippy --all-targets -- -D warnings"]),
            Stack::Go => s(["go mod download", "go build ./...", "go test ./...", "go vet ./..."]),
            Stack::Python => {
                let uv = self.snap.find(&["uv.lock"]).is_some();
                let pytest = self.snap.text("pyproject.toml").contains("pytest");
                match (uv, pytest) {
                    (true, true) => s(["uv sync", "", "uv run pytest", ""]),
                    (true, false) => s(["uv sync", "", "", ""]),
                    (false, true) => s(["pip install -e .", "", "pytest", ""]),
                    _ => s(["pip install -e .", "", "", ""]),
                }
            }
            Stack::Node => {
                let pm = if self.snap.find(&["pnpm-lock.yaml"]).is_some() {
                    "pnpm"
                } else if self.snap.find(&["yarn.lock"]).is_some() {
                    "yarn"
                } else {
                    "npm"
                };
                let pkg: serde_json::Value = serde_json::from_str(self.snap.text("package.json")).unwrap_or_default();
                let run = |n: &str| if pkg["scripts"][n].is_string() { format!("{pm} run {n}") } else { String::new() };
                let locked = self.snap.find(&["package-lock.json"]).is_some();
                let install = if pm == "npm" && locked { "npm ci".into() } else { format!("{pm} install") };
                [install, run("build"), run("test"), run("lint")]
            }
            Stack::Other => s(["", "", "", ""]),
        }
    }

    fn make(&self, id: &str) -> Vec<Made> {
        let missing = |stem: &str| self.snap.find_doc(stem).is_none();
        match id {
            "about_description" => self.admin().map(|g| {
                let intro = self.snap.readme().and_then(|p| markdown::parse(self.snap.text(p)).intro).unwrap_or_default();
                setting("Set the About description", SettingKey::Description, &g.description, clip(&intro, 160), true)
                    .note("The suggestion is the README's first sentence. Rewrite it if you can do better.")
            }).into_iter().collect(),
            "website_url" => self.admin().and_then(|g| match &g.pages {
                Some(Pages::Workflow(u) | Pages::Branch(u)) => {
                    Some(setting("Link About to your Pages site", SettingKey::Homepage, &g.homepage, u, true))
                }
                _ => None,
            }).into_iter().collect(),
            "topics" => self.admin().filter(|g| g.topics.len() < 3).map(|g| {
                let mut t = g.topics.clone();
                for s in self.topics(g) {
                    if t.len() < 8 && !t.contains(&s) {
                        t.push(s);
                    }
                }
                setting("Set topics", SettingKey::Topics, g.topics.join(", "), t.join(", "), true)
                    .note("Add words people would search for. 3 to 10 works best.")
            }).into_iter().collect(),
            "discussions" => self.admin().map(|_| {
                setting("Turn on Discussions", SettingKey::Discussions, "off", "on", false)
                    .note("Only worth it if you'll answer there.")
            }).into_iter().collect(),
            "rulesets" if !self.private() => self.admin().map(|_| {
                setting("Protect the default branch", SettingKey::DefaultBranchRuleset, "no rules", "block force pushes and deletion", false)
                    .note("You can still push directly. Add required reviews or checks later in Settings > Rules.")
            }).into_iter().collect(),
            "scanning" if self.private() => vec![create(".github/workflows/gitleaks.yml", GITLEAKS.replace("{checkout}", CHECKOUT))
                .note("Organisations need a free Gitleaks licence key.")],
            "scanning" => self.admin().map(|g| {
                let mut v = vec![setting("Turn on CodeQL default setup", SettingKey::CodeqlDefaultSetup, "off", "on", false)
                    .note("Only works if the repo has a language CodeQL supports.")];
                if g.push_protection == Some(false) {
                    v.push(setting("Turn on secret push protection", SettingKey::PushProtection, "off", "on", false));
                }
                v
            }).unwrap_or_default(),

            "clean_root" => {
                let mut v = Vec::new();
                if self.snap.find(&[".gitignore"]).is_none() {
                    v.push(create(".gitignore", self.gitignore()));
                }
                if self.snap.find(&[".editorconfig"]).is_none() {
                    v.push(create(".editorconfig", EDITORCONFIG));
                }
                v
            }
            "release_notes_config" => vec![create(".github/release.yml", RELEASE)],
            "ci_workflows" if self.flows.is_empty() => self.ci().into_iter().collect(),
            "least_privilege" => self.edit_flows(
                "Limit workflows to read-only access",
                |w| !w.permissions && !writes(w),
                "permissions:\n  contents: read\n\n",
            ).map(|m| m.note("Skips workflows that look like they publish, deploy or comment. Check the others still pass.")).into_iter().collect(),
            "concurrency" => self.edit_flows(
                "Cancel outdated pull request runs",
                |w| w.on_pull_request && !w.concurrency,
                "concurrency:\n  group: ${{ github.workflow }}-${{ github.ref }}\n  cancel-in-progress: ${{ github.event_name == 'pull_request' }}\n\n",
            ).into_iter().collect(),
            "security_policy" => vec![create("SECURITY.md", self.security())
                .note("Private reporting must be on: Settings > Advanced Security.")],
            "dependabot" => vec![self.dependabot()],
            "supply_chain" if !self.flows.iter().any(|w| w.uses_any(&["ossf/scorecard-action"])) => {
                let branch = self.snap.github.as_ref().map_or("main", |g| &g.default_branch);
                vec![create(".github/workflows/scorecard.yml", SCORECARD.replace("{checkout}", CHECKOUT).replace("{branch}", branch))
                    .note("Publishes the repo's score on scorecard.dev.")]
            }
            "license" if missing("LICENSE") => self.owner().map(|o| {
                let year = 1970 + unix_now() / 31_556_952;
                create("LICENSE", MIT.replace("{year}", &year.to_string()).replace("{owner}", o))
                    .note("This is the MIT licence. Only add it if that's the licence you want.")
            }).into_iter().collect(),
            "contributing_coc" => {
                let g = self.snap.github.as_ref();
                let mut v = Vec::new();
                if missing("CONTRIBUTING") && !g.is_some_and(|g| g.contributing) {
                    v.push(create("CONTRIBUTING.md", self.contributing()));
                }
                if missing("CODE_OF_CONDUCT") && !g.is_some_and(|g| g.code_of_conduct) {
                    v.push(create("CODE_OF_CONDUCT.md", CONDUCT));
                }
                // Each file earns half; the plan gives the whole gain to the first.
                if v.len() == 2 {
                    let coc = v.pop().unwrap();
                    let (FixKind::Files(a), FixKind::Files(b)) = (&mut v[0].kind, coc.kind) else { unreachable!() };
                    a.extend(b);
                    v[0].title = "Add CONTRIBUTING.md and CODE_OF_CONDUCT.md".into();
                }
                v
            }
            "issue_forms" => vec![Made {
                title: "Add issue forms for bugs and ideas".into(),
                note: None,
                kind: FixKind::Files(vec![
                    FileFix { path: ".github/ISSUE_TEMPLATE/bug.yml".into(), change: Change::Create(BUG_FORM.into()) },
                    FileFix { path: ".github/ISSUE_TEMPLATE/feature.yml".into(), change: Change::Create(FEATURE_FORM.into()) },
                ]),
            }],
            "pr_template" => vec![create(".github/pull_request_template.md", PR_TEMPLATE)],
            "devcontainer" => vec![create(".devcontainer/devcontainer.json", self.devcontainer())],
            "ownership_files" => self.owner().map(|o| {
                create(".github/CODEOWNERS", format!("# Asked to review every pull request.\n* @{o}\n"))
                    .note("For an organisation, change this to a person or team with write access.")
            }).into_iter().collect(),
            "agents_md" if self.snap.find(&["AGENTS.md"]).is_none() => vec![create("AGENTS.md", self.agents())
                .note("A starting point. Add the rules an agent can't guess from the code.")],
            "copilot_instructions" => vec![create(
                ".github/copilot-instructions.md",
                "# Copilot instructions\n\nFollow `AGENTS.md` in the root of this repository. It has the commands, layout and rules.\n",
            )].into_iter().filter(|_| self.snap.find(&["AGENTS.md"]).is_some()).collect(),
            _ => vec![],
        }
    }

    fn topics(&self, g: &GitHubFacts) -> Vec<String> {
        let mut t: Vec<String> = g.language.iter().map(|l| l.to_ascii_lowercase().replace('+', "p").replace('#', "sharp").replace(' ', "-")).collect();
        let pkg: serde_json::Value = serde_json::from_str(self.snap.text("package.json")).unwrap_or_default();
        t.extend(pkg["keywords"].as_array().into_iter().flatten().filter_map(|k| k.as_str()).map(|k| k.to_ascii_lowercase().replace(' ', "-")));
        t.retain(|t| valid_topic(t));
        t
    }

    fn edit_flows(&self, title: &str, pick: impl Fn(&Workflow) -> bool, text: &str) -> Option<Made> {
        let files: Vec<FileFix> = self
            .flows
            .iter()
            // Generated files would be overwritten by their generator.
            .filter(|w| pick(w) && !w.path.ends_with(".lock.yml") && w.text.lines().any(|l| l.trim_end() == "jobs:"))
            .map(|w| FileFix { path: w.path.clone(), change: Change::InsertBefore { line: "jobs:".into(), text: text.into() } })
            .collect();
        (!files.is_empty()).then(|| Made { title: title.into(), note: None, kind: FixKind::Files(files) })
    }

    fn gitignore(&self) -> String {
        let own = match self.stack {
            Stack::Rust => "/target/\n",
            Stack::Node => "node_modules/\ndist/\n",
            Stack::Python => "__pycache__/\n*.pyc\n.venv/\ndist/\n",
            Stack::Go => "/bin/\n",
            Stack::Other => "",
        };
        format!("{own}.env\n.DS_Store\n*.log\n")
    }

    fn ecosystem(&self) -> Option<&'static str> {
        Some(match self.stack {
            Stack::Rust => "cargo",
            Stack::Node => "npm",
            Stack::Python if self.snap.find(&["uv.lock"]).is_some() => "uv",
            Stack::Python => "pip",
            Stack::Go => "gomod",
            Stack::Other => return None,
        })
    }

    fn dependabot(&self) -> Made {
        let entry = |e: &str| {
            format!("  - package-ecosystem: \"{e}\"\n    directory: \"/\"\n    schedule:\n      interval: \"weekly\"\n    groups:\n      {e}:\n        patterns: [\"*\"]\n")
        };
        match self.snap.find(&[".github/dependabot.yml", ".github/dependabot.yaml"]) {
            // Appending is only right when the list of updates ends the file.
            Some(p) => {
                let text = self.snap.text(p);
                let last_key = text.lines().rfind(|l| l.starts_with(|c: char| c.is_ascii_alphabetic()));
                let indented = text.lines().any(|l| l.starts_with("  - package-ecosystem"));
                let title = "Let Dependabot update GitHub Actions".to_string();
                if last_key.is_some_and(|k| k.trim_end() == "updates:") && indented {
                    let change = Change::Append(entry("github-actions"));
                    Made { title, note: None, kind: FixKind::Files(vec![FileFix { path: p.into(), change }]) }
                } else {
                    let how = format!("Add this under `updates:` in {p}:\n\n{}", entry("github-actions"));
                    Made { title, note: None, kind: FixKind::Guide(how) }
                }
            }
            None => {
                let own = self.ecosystem().map(entry).unwrap_or_default();
                create(".github/dependabot.yml", format!("version: 2\nupdates:\n{}{own}", entry("github-actions")))
            }
        }
    }

    fn ci(&self) -> Option<Made> {
        let [install, build, test, lint] = self.commands();
        let setup = match self.stack {
            Stack::Rust => "      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3\n".to_string(),
            Stack::Go => "      - uses: actions/setup-go@d8cbb8045d7f43706b9177cceb36c1f91a6644d5 # v7.1.0\n        with:\n          go-version-file: go.mod\n".into(),
            Stack::Node => {
                let pm = install.split(' ').next().unwrap_or("npm");
                let pnpm = if pm == "pnpm" { "      - uses: pnpm/action-setup@73e46992e05b19abd31f2f3c20e0e7370d762115 # v6.1.1\n" } else { "" };
                let lock = self.snap.find(&["package-lock.json", "pnpm-lock.yaml", "yarn.lock"]).is_some();
                let cache = if lock { format!("          cache: {pm}\n") } else { String::new() };
                format!("{pnpm}      - uses: actions/setup-node@8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce # v7.2.0\n        with:\n          node-version: lts/*\n{cache}")
            }
            Stack::Python if install.starts_with("uv") => "      - uses: astral-sh/setup-uv@36300bab3f61b84e19f32b6bd26b7897f3c7e951 # v10.4.2\n".into(),
            Stack::Python => "      - uses: actions/setup-python@6d4fd22b20465ccc0f7354476588e8df7c9ca0e0 # v7.1.0\n        with:\n          python-version: \"3.x\"\n".into(),
            Stack::Other => return None,
        };
        let steps: String = [install, lint, build, test].iter().filter(|c| !c.is_empty()).map(|c| format!("      - run: {c}\n")).collect();
        let branch = self.snap.github.as_ref().map_or("main", |g| &g.default_branch);
        Some(create(
            ".github/workflows/ci.yml",
            format!(
                "name: CI\n\non:\n  push:\n    branches: [\"{branch}\"]\n  pull_request:\n\npermissions:\n  contents: read\n\nconcurrency:\n  group: ${{{{ github.workflow }}}}-${{{{ github.ref }}}}\n  cancel-in-progress: ${{{{ github.event_name == 'pull_request' }}}}\n\njobs:\n  check:\n    runs-on: ubuntu-latest\n    timeout-minutes: 20\n    steps:\n      - uses: {CHECKOUT}\n        with:\n          persist-credentials: false\n{setup}{steps}"
            ),
        ).note("Also covers permissions, concurrency and caching. The commands are guessed from your project files."))
    }

    fn security(&self) -> String {
        let how = match self.snap.target {
            Target::GitHub { .. } => format!("[report it privately](https://github.com/{}/security/advisories/new)", self.snap.name),
            Target::Local { .. } => "use **Report a vulnerability** on this repository's Security tab".into(),
        };
        format!("# Security policy\n\n## Supported versions\n\nOnly the latest release gets security fixes.\n\n## Reporting a vulnerability\n\nPlease don't open a public issue. Instead, {how}.\n\nInclude the version, what happens, and the steps to reproduce it.\n")
    }

    fn command_block(&self) -> String {
        let names = ["Install", "Build", "Test", "Lint"];
        self.commands().iter().zip(names).filter(|(c, _)| !c.is_empty()).map(|(c, n)| format!("- {n}: `{c}`\n")).collect()
    }

    fn contributing(&self) -> String {
        let cmds = self.command_block();
        let run = if cmds.is_empty() { String::new() } else { format!("## Commands\n\n{cmds}\n") };
        format!("# Contributing to {}\n\nThanks for helping. For anything larger than a small fix, open an issue first so we can agree on the approach.\n\n{run}## Pull requests\n\n- Keep each pull request to one change.\n- Add or update tests when behaviour changes.\n- Say what you changed, why, and how you tested it.\n", self.title())
    }

    fn agents(&self) -> String {
        let intro = self.snap.readme().and_then(|p| markdown::parse(self.snap.text(p)).intro);
        let cmds = self.command_block();
        let mut dirs: Vec<&str> = self.snap.files.iter().filter_map(|f| f.split_once('/')).map(|(d, _)| d).filter(|d| !d.starts_with('.')).collect();
        dirs.dedup();
        let mut s = format!("# {}\n", self.title());
        if let Some(i) = intro {
            s.push_str(&format!("\n{i}\n"));
        }
        if !cmds.is_empty() {
            s.push_str(&format!("\n## Commands\n\n{cmds}"));
        }
        if !dirs.is_empty() {
            s.push_str("\n## Layout\n\n");
            s.extend(dirs.iter().take(15).map(|d| format!("- `{d}/`\n")));
        }
        s.push_str("\n## Rules\n\n- Never commit secrets.\n- Update tests when behaviour changes, and run them before you finish.\n- Keep changes small and leave unrelated code alone.\n");
        s
    }

    fn devcontainer(&self) -> String {
        let image = match self.stack {
            Stack::Rust => "rust:1",
            Stack::Node => "javascript-node:24",
            Stack::Python => "python:3",
            Stack::Go => "go:1",
            Stack::Other => "base:ubuntu",
        };
        let install = &self.commands()[0];
        let post = if install.is_empty() { String::new() } else { format!(",\n  \"postCreateCommand\": \"{install}\"") };
        format!("{{\n  \"name\": {},\n  \"image\": \"mcr.microsoft.com/devcontainers/{image}\"{post}\n}}\n", serde_json::json!(self.title()))
    }
}

/// Whether a workflow seems to need more than read access.
fn writes(w: &Workflow) -> bool {
    const SIGNS: &[&str] = &["GITHUB_TOKEN", "github.token", "secrets.", "git push", "gh ", "deploy", "release", "publish", "comment", "github-script", "stale", "label", "upload-sarif", "codeql", "create-pull-request", "attest"];
    let t = w.text.to_ascii_lowercase();
    // A called workflow can't get more than its caller allows, and we can't see what it needs.
    SIGNS.iter().any(|s| t.contains(&s.to_ascii_lowercase())) || w.uses.iter().any(|u| u.contains("/.github/workflows/")) || t.contains("uses: ./")
}

pub(crate) fn valid_topic(t: &str) -> bool {
    (1..=50).contains(&t.len())
        && !t.starts_with('-')
        && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.into();
    }
    let cut: String = s.chars().take(max).collect();
    // Prefer to end on a sentence, else on a word.
    match cut.rfind(". ") {
        Some(i) if i > 35 => cut[..=i].into(),
        _ => cut.rsplit_once(' ').map_or(cut.clone(), |(a, _)| a.trim_end_matches([',', ';', ':']).into()),
    }
}

const EDITORCONFIG: &str = "root = true\n\n[*]\ncharset = utf-8\nend_of_line = lf\ninsert_final_newline = true\ntrim_trailing_whitespace = true\n\n[*.md]\ntrim_trailing_whitespace = false\n";
const RELEASE: &str = "changelog:\n  exclude:\n    labels: [ignore-for-release]\n    authors: [dependabot, renovate]\n  categories:\n    - title: New features\n      labels: [enhancement, feature]\n    - title: Bug fixes\n      labels: [bug, fix]\n    - title: Security\n      labels: [security]\n    - title: Other changes\n      labels: [\"*\"]\n";
const PR_TEMPLATE: &str = "## What and why\n\n<!-- What changes, and what problem it solves. Link the issue: Fixes #123 -->\n\n## How it was tested\n\n<!-- Commands you ran, or steps to check it. Add screenshots for UI changes. -->\n\n- [ ] Tests added or updated\n- [ ] Docs updated\n";
const BUG_FORM: &str = "name: Bug report\ndescription: Something doesn't work as it should\nlabels: [bug]\nbody:\n  - type: textarea\n    id: what\n    attributes:\n      label: What happened?\n      description: Say what you expected as well.\n    validations:\n      required: true\n  - type: textarea\n    id: steps\n    attributes:\n      label: Steps to reproduce\n      placeholder: |\n        1. Run ...\n        2. See ...\n    validations:\n      required: true\n  - type: input\n    id: version\n    attributes:\n      label: Version and system\n      placeholder: 1.2.3 on Ubuntu 26.04\n    validations:\n      required: true\n  - type: textarea\n    id: logs\n    attributes:\n      label: Logs\n      description: Remove any secrets first.\n      render: shell\n";
const FEATURE_FORM: &str = "name: Feature idea\ndescription: Suggest an improvement\nlabels: [enhancement]\nbody:\n  - type: textarea\n    id: problem\n    attributes:\n      label: What problem would this solve?\n    validations:\n      required: true\n  - type: textarea\n    id: idea\n    attributes:\n      label: What would you like to happen?\n    validations:\n      required: true\n";
const CONDUCT: &str = "# Code of conduct\n\nThis project follows the [Contributor Covenant 2.1](https://www.contributor-covenant.org/version/2/1/code_of_conduct/).\n\nBe kind, assume good intent, and keep criticism about the work. Harassment isn't accepted.\n\nTo report a problem, contact a maintainer privately. Reports are handled in confidence.\n";
const GITLEAKS: &str = "name: Secret scan\n\non:\n  push:\n  pull_request:\n\npermissions:\n  contents: read\n\njobs:\n  gitleaks:\n    runs-on: ubuntu-latest\n    timeout-minutes: 10\n    steps:\n      - uses: {checkout}\n        with:\n          fetch-depth: 0\n          persist-credentials: false\n      - uses: gitleaks/gitleaks-action@e0c47f4f8be36e29cdc102c57e68cb5cbf0e8d1e # v3.0.0\n        env:\n          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}\n          GITLEAKS_ENABLE_COMMENTS: \"false\"\n";
const SCORECARD: &str = "name: Scorecard\n\non:\n  branch_protection_rule:\n  schedule:\n    - cron: \"23 4 * * 1\"\n  push:\n    branches: [\"{branch}\"]\n\npermissions: read-all\n\njobs:\n  analysis:\n    runs-on: ubuntu-latest\n    timeout-minutes: 15\n    permissions:\n      contents: read\n      id-token: write\n    steps:\n      - uses: {checkout}\n        with:\n          persist-credentials: false\n      - uses: ossf/scorecard-action@23f22cd43608bae7a1f1fa2603d7314dee9538a5 # v2.6.0\n        with:\n          results_file: results.sarif\n          results_format: sarif\n          publish_results: true\n";
const MIT: &str = "MIT License\n\nCopyright (c) {year} {owner}\n\nPermission is hereby granted, free of charge, to any person obtaining a copy\nof this software and associated documentation files (the \"Software\"), to deal\nin the Software without restriction, including without limitation the rights\nto use, copy, modify, merge, publish, distribute, sublicense, and/or sell\ncopies of the Software, and to permit persons to whom the Software is\nfurnished to do so, subject to the following conditions:\n\nThe above copyright notice and this permission notice shall be included in all\ncopies or substantial portions of the Software.\n\nTHE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR\nIMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,\nFITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE\nAUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER\nLIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,\nOUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE\nSOFTWARE.\n";
