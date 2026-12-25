//! One function per check. Each looks at the snapshot and says how much of the check is earned
//! and what it saw. No I/O, and no opinion about points or weights.

use crate::markdown::{self, Readme};
use crate::model::Visibility;
use crate::snapshot::{GitHubFacts, Pages, Snapshot};
use crate::workflow::{Workflow, is_pinned};

pub struct Context<'a> {
    pub snap: &'a Snapshot,
    pub readme: Option<Readme>,
    pub flows: Vec<Workflow>,
}

/// `ratio` is None when we can't tell.
pub struct Outcome {
    pub ratio: Option<f64>,
    pub evidence: String,
}

fn pass(e: impl Into<String>) -> Outcome {
    part(1.0, e)
}
fn part(ratio: f64, e: impl Into<String>) -> Outcome {
    Outcome { ratio: Some(ratio), evidence: e.into() }
}
fn fail(e: impl Into<String>) -> Outcome {
    part(0.0, e)
}
fn unknown(e: impl Into<String>) -> Outcome {
    Outcome { ratio: None, evidence: e.into() }
}
fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

const NEEDS_GITHUB: &str = "Only GitHub knows this; critique the GitHub repo to check it.";
const NO_README: &str = "There is no README.";
const NO_FLOWS: &str = "There are no GitHub Actions workflows.";

impl<'a> Context<'a> {
    pub fn new(snap: &'a Snapshot) -> Context<'a> {
        Context {
            snap,
            readme: snap.readme().map(|p| markdown::parse(snap.text(p))),
            flows: snap.workflows().filter_map(|(p, t)| Workflow::parse(p, t)).collect(),
        }
    }

    fn private(&self) -> bool {
        self.snap.visibility == Visibility::Private
    }

    fn any_flow_text(&self, needles: &[&str]) -> bool {
        self.flows.iter().any(|w| needles.iter().any(|n| w.text.contains(n)))
    }

    /// None when no check has this id.
    pub fn evaluate(&self, id: &str) -> Option<Outcome> {
        let gh = |f: &dyn Fn(&GitHubFacts) -> Outcome| self.snap.github.as_ref().map_or_else(|| unknown(NEEDS_GITHUB), f);
        let readme = |f: &dyn Fn(&Readme) -> Outcome| self.readme.as_ref().map_or_else(|| fail(NO_README), f);
        Some(match id {
            "about_description" => gh(&|g| match g.description.chars().count() {
                0 => fail("No description."),
                n @ 35..=160 => pass(format!("{n} characters.")),
                n => part(0.5, format!("{n} characters; aim for 35 to 160.")),
            }),
            "website_url" => gh(&|g| match (&g.homepage, &g.pages) {
                (h, _) if !h.is_empty() => pass(h.clone()),
                (_, Some(Pages::Workflow(u) | Pages::Branch(u))) => {
                    part(0.5, format!("Pages is live at {u}, but About doesn't link to it."))
                }
                _ => fail("No website in About."),
            }),
            "topics" => gh(&|g| match g.topics.len() {
                0 => fail("No topics."),
                n @ 3..=10 => pass(format!("{n} topics.")),
                n => part(0.5, format!("{}; aim for 3 to 10.", plural(n, "topic"))),
            }),
            "social_preview" => gh(&|g| {
                if g.custom_social_preview {
                    pass("Custom social preview image.")
                } else {
                    fail("Shared links show GitHub's default card.")
                }
            }),
            "visual_hook" => readme(&|r| match r.first_visual {
                Some(n) if n <= 60 => pass(format!("First image or video on README line {n}.")),
                Some(n) => part(0.5, format!("The first image is far down, on README line {n}.")),
                None => fail("The README has no image or video."),
            }),
            "badges" => readme(&|r| match r.badges {
                0 => fail("No badges."),
                n @ 2..=6 => pass(format!("{n} badges.")),
                n => part(0.5, format!("{}; aim for 2 to 6.", plural(n, "badge"))),
            }),
            "clean_root" => self.clean_root(),

            "readme_structure" => readme(&|r| {
                let e = format!("{} words, {}.", r.words, plural(r.h2, "H2 section"));
                if r.words >= 150 && r.h2 >= 3 { pass(e) } else { part(if r.words >= 150 || r.h2 >= 3 { 0.6 } else { 0.3 }, e) }
            }),
            "quickstart" => readme(&|r| {
                let e = plural(r.tagged_fences, "language-tagged code block");
                match (r.tagged_fences, r.quickstart_heading) {
                    (0, _) if r.untagged_fences > 0 => part(0.3, "Code blocks have no language tag."),
                    (0, _) => fail("No code blocks to copy."),
                    (1, _) => part(0.6, format!("Only {e}.")),
                    (_, true) => pass(format!("{e} and an install or usage section.")),
                    (_, false) => part(0.7, format!("{e}, but no install or usage section.")),
                }
            }),
            "alerts" => readme(&|r| match r.alerts {
                0 => fail("No alerts in the README."),
                n => pass(format!("{}.", plural(n, "alert"))),
            }),
            "diagrams" => readme(&|r| match r.diagrams {
                0 => fail("No Mermaid, GeoJSON or STL block in the README."),
                n => pass(format!("{}.", plural(n, "native diagram"))),
            }),
            "theme_media" => readme(&|r| {
                if r.theme_picture {
                    pass("Uses <picture> with prefers-color-scheme.")
                } else if r.legacy_theme_hash {
                    part(0.5, "Uses the old #gh-dark-mode-only links.")
                } else {
                    fail("No theme-aware images.")
                }
            }),
            "tables_details" => readme(&|r| match (r.table, r.details) {
                (true, true) => pass("Uses tables and <details>."),
                (true, false) => part(0.6, "Has tables, but no <details>."),
                (false, true) => part(0.6, "Has <details>, but no tables."),
                _ => fail("No tables or <details>."),
            }),
            "docs_folder" => {
                let n = self.snap.under("docs/").chain(self.snap.under("doc/")).filter(|f| f.ends_with(".md") || f.ends_with(".mdx") || f.ends_with(".rst")).count();
                if n > 0 {
                    pass(format!("{} in docs/.", plural(n, "document")))
                } else if let Some(f) = self.snap.find_doc("ARCHITECTURE") {
                    pass(f)
                } else {
                    fail("No docs/ folder or ARCHITECTURE.md.")
                }
            }

            "pages_or_demo" => self.pages(),
            "semver_releases" => gh(&|g| match &g.latest_release {
                Some(r) if is_semver(&r.tag) => pass(format!("{}, latest {}.", plural(g.releases as usize, "release"), r.tag)),
                Some(r) => part(0.5, format!("Latest release {} isn't a SemVer version.", r.tag)),
                None => fail("No published releases."),
            }),
            "release_notes_config" => {
                let found = self.snap.find(&[
                    ".github/release.yml", ".github/release.yaml", ".github/release-drafter.yml",
                    "release-please-config.json", ".goreleaser.yml", ".goreleaser.yaml", "cliff.toml",
                ]);
                match found {
                    Some(f) => pass(f),
                    None if self.snap.has_under(".changeset/") => pass("Uses changesets."),
                    None => fail("Release notes aren't automated."),
                }
            }
            "release_assets" => gh(&|g| match &g.latest_release {
                Some(r) if r.immutable => pass("The latest release is immutable."),
                Some(r) if r.assets > 0 => pass(format!("{} on the latest release.", plural(r.assets as usize, "asset"))),
                Some(_) => fail("The latest release has no assets and isn't immutable."),
                None => fail("No published releases."),
            }),

            "ci_workflows" => {
                let ci = self.flows.iter().filter(|w| w.is_ci()).count();
                if self.flows.iter().any(|w| w.on_pull_request) {
                    pass(format!("{} on push or pull request.", plural(ci, "workflow")))
                } else if ci > 0 {
                    part(0.7, "Workflows run on push, but not on pull requests.")
                } else if !self.flows.is_empty() {
                    part(0.4, "Workflows exist, but none run on push or pull requests.")
                } else if self.snap.find(&[".gitlab-ci.yml", ".circleci/config.yml", "azure-pipelines.yml", "Jenkinsfile"]).is_some() {
                    part(0.5, "Uses another CI service, not GitHub Actions.")
                } else {
                    fail(NO_FLOWS)
                }
            }
            "ci_health" => gh(&|g| match g.runs {
                None => unknown("GitHub wouldn't show the workflow runs."),
                Some((_, 0)) if self.flows.is_empty() => fail(NO_FLOWS),
                Some((_, 0)) => unknown("No finished runs on the default branch."),
                Some((ok, all)) => {
                    let share = ok as f64 / all as f64;
                    let e = format!("{ok} of the last {all} runs passed.");
                    if share >= 0.8 { pass(e) } else if share >= 0.5 { part(0.5, e) } else { fail(e) }
                }
            }),
            "least_privilege" => self.share_of_flows(|_| true, |w| w.permissions, "declare permissions"),
            "concurrency" => self.share_of_flows(Workflow::is_ci, |w| w.concurrency, "set concurrency"),
            "caching" => {
                const ACTIONS: &[&str] = &["actions/cache", "Swatinem/rust-cache", "gradle/actions/setup-gradle", "actions/setup-go@", "astral-sh/setup-uv", "mozilla-actions/sccache-action", "hendrikmuhs/ccache-action"];
                if self.flows.is_empty() {
                    fail(NO_FLOWS)
                } else if self.flows.iter().any(|w| w.uses_any(ACTIONS))
                    || self.flows.iter().any(|w| w.text.lines().any(|l| {
                        let l = l.trim();
                        l.strip_prefix("cache:").is_some_and(|v| !matches!(v.trim(), "" | "false")) || l.starts_with("cache-from:")
                    }))
                {
                    pass("Workflows cache dependencies or builds.")
                } else {
                    fail("No caching found in the workflows.")
                }
            }
            "step_summary" => {
                if self.flows.is_empty() {
                    fail(NO_FLOWS)
                } else if self.any_flow_text(&["GITHUB_STEP_SUMMARY", "core.summary", "dorny/test-reporter", "sticky-pull-request-comment", "codecov/codecov-action", "dependency-review-action"]) {
                    pass("Workflows write a summary or comment on pull requests.")
                } else {
                    fail("No workflow writes a job summary.")
                }
            }

            "security_policy" => match self.snap.find_doc("SECURITY") {
                Some(f) => pass(f),
                None if self.snap.github.as_ref().is_some_and(|g| g.security_policy) => pass("Inherited from the owner's .github repo."),
                None => fail("No SECURITY.md."),
            },
            "dependabot" => match self.snap.find(&[".github/dependabot.yml", ".github/dependabot.yaml"]) {
                Some(f) if self.snap.text(f).contains("github-actions") => pass("Dependabot is set up, including for Actions."),
                Some(_) => part(0.7, "Dependabot is set up, but doesn't update GitHub Actions."),
                None => match self.snap.find(&["renovate.json", "renovate.json5", ".github/renovate.json", ".github/renovate.json5", ".renovaterc", ".renovaterc.json"]) {
                    Some(f) => pass(format!("Renovate: {f}.")),
                    None => fail("No Dependabot or Renovate config."),
                },
            },
            "rulesets" => self.rulesets(),
            "scanning" => self.scanning(),
            "supply_chain" => {
                let third: Vec<&String> = self.flows.iter().flat_map(|w| &w.uses).filter(|u| !u.starts_with("actions/") && !u.starts_with("github/")).collect();
                let pinned = third.iter().filter(|u| is_pinned(u)).count();
                let mut found = Vec::new();
                if !third.is_empty() && pinned * 10 >= third.len() * 9 {
                    found.push("third-party actions pinned to a commit");
                }
                if self.flows.iter().any(|w| w.uses_any(&["ossf/scorecard-action"])) {
                    found.push("OpenSSF Scorecard");
                }
                if self.any_flow_text(&["attest-build-provenance", "actions/attest", "slsa-framework/", "--provenance"]) {
                    found.push("build provenance");
                }
                match found.len() {
                    0 => fail("No Scorecard, pinned actions or build provenance."),
                    1 => part(0.5, format!("Has {}.", found[0])),
                    _ => pass(format!("Has {}.", found.join(", "))),
                }
            }

            "license" => {
                let spdx = self.snap.github.as_ref().and_then(|g| g.license.as_deref());
                let file = self.snap.find_doc("LICENSE").or(self.snap.find_doc("LICENCE")).or(self.snap.find_doc("COPYING")).or(self.snap.find_doc("UNLICENSE"))
                    .or_else(|| self.snap.files.iter().map(String::as_str).find(|f| f.starts_with("LICENSE-")));
                match (spdx, file) {
                    (Some(id), _) if id != "NOASSERTION" => pass(id),
                    (_, Some(f)) if self.snap.github.is_none() => pass(f),
                    (_, Some(f)) => part(0.5, format!("GitHub doesn't recognise the licence in {f}.")),
                    _ => fail("No licence, so nobody may legally reuse the code."),
                }
            }
            "contributing_coc" => {
                let g = self.snap.github.as_ref();
                let a = self.snap.find_doc("CONTRIBUTING").is_some() || g.is_some_and(|g| g.contributing);
                let b = self.snap.find_doc("CODE_OF_CONDUCT").is_some() || g.is_some_and(|g| g.code_of_conduct);
                match (a, b) {
                    (true, true) => pass("Has both."),
                    (true, false) => part(0.5, "No CODE_OF_CONDUCT.md."),
                    (false, true) => part(0.5, "No CONTRIBUTING.md."),
                    _ => fail("Has neither."),
                }
            }
            "issue_forms" => {
                let inherited = self.snap.github.iter().flat_map(|g| g.issue_templates.iter().map(String::as_str));
                let all: Vec<&str> = self.snap.under(".github/ISSUE_TEMPLATE/").chain(inherited).filter(|f| !f.to_ascii_lowercase().contains("config.y")).collect();
                let forms = all.iter().filter(|f| f.ends_with(".yml") || f.ends_with(".yaml")).count();
                if forms > 0 {
                    pass("Has YAML issue forms.")
                } else if !all.is_empty() {
                    part(0.5, "Has Markdown issue templates, not forms.")
                } else {
                    fail("No issue forms.")
                }
            }
            "pr_template" => {
                if self.snap.find_doc("PULL_REQUEST_TEMPLATE").is_some()
                    || self.snap.has_under(".github/PULL_REQUEST_TEMPLATE/")
                    || self.snap.github.as_ref().is_some_and(|g| g.pr_template)
                {
                    pass("Has a pull request template.")
                } else {
                    fail("No pull request template.")
                }
            }
            "devcontainer" => {
                if self.snap.has_under(".devcontainer/") || self.snap.find(&[".devcontainer.json"]).is_some() {
                    pass("Has a dev container.")
                } else {
                    fail("No dev container.")
                }
            }
            "ownership_files" => {
                let found = self.snap.find(&["CODEOWNERS", ".github/CODEOWNERS", "docs/CODEOWNERS", ".github/FUNDING.yml", "CITATION.cff"]);
                found.map_or_else(|| fail("No CODEOWNERS, FUNDING.yml or CITATION.cff."), pass)
            }

            "discussions" => gh(&|g| if g.discussions { pass("Discussions are on.") } else { fail("Discussions are off.") }),
            "labels" => gh(&|g| {
                const DEFAULT: &[&str] = &["accessibility", "bug", "documentation", "duplicate", "enhancement", "good first issue", "help wanted", "invalid", "question", "wontfix"];
                let own = g.labels.iter().filter(|l| !DEFAULT.contains(&l.as_str())).count();
                match (g.labels.len(), own) {
                    (0, _) => fail("No labels."),
                    (_, 0) => part(0.4, "Only GitHub's default labels."),
                    (_, 1 | 2) => part(0.7, format!("{} beyond the defaults.", plural(own, "label"))),
                    _ => pass(format!("{own} labels beyond the defaults.")),
                }
            }),
            "roadmap" => {
                let file = self.snap.find_doc("ROADMAP");
                match &self.snap.github {
                    Some(g) if g.projects.unwrap_or(0) > 0 => pass("Has a linked project."),
                    Some(g) if g.open_milestones > 0 => pass(format!("{}.", plural(g.open_milestones as usize, "open milestone"))),
                    _ if file.is_some() => part(0.6, "Has a roadmap file, but no project or milestones."),
                    Some(g) if g.projects.is_none() => unknown("No milestones, and this sign-in can't see every project. With gh, allow it with: gh auth refresh -s read:project"),
                    Some(_) => fail("No linked project or open milestones."),
                    None => unknown(NEEDS_GITHUB),
                }
            }
            "cadence" => match (&self.snap.github, self.snap.idle_days) {
                (Some(g), _) if g.archived => pass("Archived, so visitors know it's retired."),
                (_, Some(d)) if d <= 90 => pass(match d {
                    0 => "Last change today.".to_string(),
                    d => format!("Last change {} ago.", plural(d as usize, "day")),
                }),
                (_, Some(d)) if d <= 365 => part(0.5, format!("Last change {d} days ago.")),
                (_, Some(d)) => fail(format!("Last change {d} days ago, and not archived.")),
                _ => unknown("No commits yet."),
            },

            "agents_md" => match self.snap.find(&["AGENTS.md"]) {
                Some(f) => match self.snap.text(f).lines().count() {
                    0..5 => part(0.3, "AGENTS.md is almost empty."),
                    n @ 5..=150 => pass(format!("AGENTS.md, {n} lines.")),
                    n => part(0.7, format!("AGENTS.md is {n} lines; aim for under 150.")),
                },
                None => match self.snap.find(&["CLAUDE.md", "GEMINI.md", ".cursorrules"]) {
                    Some(f) => part(0.5, format!("Has {f}, which only one tool reads.")),
                    None => fail("No AGENTS.md."),
                },
            },
            "copilot_instructions" => {
                let main = self.snap.find(&[".github/copilot-instructions.md"]).is_some();
                let scoped = self.snap.under(".github/instructions/").any(|f| f.ends_with(".instructions.md"));
                match (main, scoped) {
                    (true, _) => pass(if scoped { "Repository and scoped instructions." } else { "Has copilot-instructions.md." }),
                    (false, true) => part(0.7, "Has scoped instructions only."),
                    _ => fail("No Copilot instructions."),
                }
            }
            "custom_agents" => {
                const DIRS: &[&str] = &[".github/agents/", ".github/prompts/", ".github/skills/", ".agents/", ".claude/agents/", ".claude/skills/", ".claude/commands/"];
                if let Some(d) = DIRS.iter().find(|d| self.snap.has_under(d)) {
                    pass(format!("Has {d}"))
                } else if self.snap.files.iter().any(|f| f.starts_with(".github/workflows/") && f.ends_with(".lock.yml")) {
                    pass("Has gh-aw agentic workflows.")
                } else {
                    fail("No shared agents, prompts or agentic workflows.")
                }
            }
            "llms_deprecations" => {
                let old = self.snap.texts.iter().find(|(p, t)| {
                    !p.to_ascii_lowercase().ends_with(".md")
                        && (t.contains("models.github.ai") || t.contains("models.inference.ai.azure.com") || t.contains("actions/ai-inference"))
                });
                if let Some((p, _)) = old {
                    fail(format!("{p} calls GitHub Models, which was shut down on 30 July 2026."))
                } else if self.snap.files.iter().any(|f| f.ends_with("llms.txt")) {
                    pass("Has llms.txt, and nothing retired in the files read.")
                } else {
                    part(0.5, "Nothing retired in the files read, but no llms.txt.")
                }
            }
            _ => return None,
        })
    }

    fn share_of_flows(&self, counts: impl Fn(&Workflow) -> bool, good: impl Fn(&Workflow) -> bool, what: &str) -> Outcome {
        let all: Vec<&Workflow> = self.flows.iter().filter(|w| counts(w)).collect();
        if all.is_empty() {
            return if self.flows.is_empty() { fail(NO_FLOWS) } else { unknown("No workflows run on push or pull requests.") };
        }
        let ok = all.iter().filter(|w| good(w)).count();
        part(ok as f64 / all.len() as f64, format!("{ok} of {} workflows {what}.", all.len()))
    }

    fn clean_root(&self) -> Outcome {
        let junk = self.snap.files.iter().find(|f| {
            let name = f.rsplit('/').next().unwrap_or(f);
            matches!(name, ".DS_Store" | "Thumbs.db" | ".env" | "desktop.ini")
                || name.ends_with(".pyc")
                || f.starts_with("node_modules/")
                || f.contains("/node_modules/") && !f.contains("test") && !f.contains("fixture")
        });
        if let Some(j) = junk {
            return fail(format!("{j} is tracked and shouldn't be."));
        }
        match (self.snap.find(&[".gitignore"]).is_some(), self.snap.find(&[".editorconfig"]).is_some()) {
            (true, true) => pass("Nothing stray tracked; has .gitignore and .editorconfig."),
            (true, false) => part(0.6, "Nothing stray tracked, but no .editorconfig."),
            (false, _) => part(0.3, "No .gitignore."),
        }
    }

    fn pages(&self) -> Outcome {
        const HOSTS: &[&str] = &["cloudflare/", "vercel", "netlify", "wrangler"];
        if let Some(g) = &self.snap.github {
            match &g.pages {
                Some(Pages::Workflow(u)) => return pass(format!("Pages, deployed by Actions: {u}")),
                Some(Pages::Branch(u)) => return part(0.8, format!("Pages, deployed from a branch: {u}")),
                _ => {}
            }
            let own = |h: &str| !h.is_empty() && !h.contains("github.com/");
            if own(&g.homepage) {
                return pass(format!("Live site: {}", g.homepage));
            }
        }
        if self.any_flow_text(&["actions/deploy-pages"]) {
            return pass("A workflow deploys to GitHub Pages.");
        }
        if self.any_flow_text(HOSTS) || self.snap.find(&["vercel.json", "netlify.toml", "wrangler.toml", "wrangler.jsonc"]).is_some() {
            return pass("Set up to deploy to a free host.");
        }
        match &self.snap.github {
            None => unknown(NEEDS_GITHUB),
            Some(_) if self.private() => fail("No preview site. Pages needs a paid plan here; Cloudflare Pages is free."),
            Some(_) => fail("No Pages site or live demo."),
        }
    }

    fn rulesets(&self) -> Outcome {
        let hooks = self.snap.find(&[".pre-commit-config.yaml", "lefthook.yml", ".lefthook.yml"]).or_else(|| self.snap.under(".husky/").chain(self.snap.under(".githooks/")).next());
        let g = self.snap.github.as_ref();
        let rules = g.and_then(|g| g.rulesets);
        let protected = g.and_then(|g| g.branch_protected);
        match (rules, protected) {
            (Some(n), _) if n > 0 => pass(format!("{}.", plural(n as usize, "active ruleset"))),
            (_, Some(true)) => pass("The default branch is protected."),
            _ if self.private() => match hooks {
                Some(f) => pass(format!("Local hooks: {f}.")),
                None => fail("No local hooks. Rulesets need a paid plan on private repos."),
            },
            (Some(_), Some(false)) => fail("No rulesets, and the default branch isn't protected."),
            _ => unknown(if g.is_some() { "GitHub wouldn't show the branch rules." } else { NEEDS_GITHUB }),
        }
    }

    fn scanning(&self) -> Outcome {
        const TOOLS: &[(&str, &str)] = &[
            ("github/codeql-action/analyze", "CodeQL"), ("gitleaks", "Gitleaks"), ("trufflehog", "TruffleHog"),
            ("semgrep", "Semgrep"), ("trivy", "Trivy"), ("zizmor", "zizmor"), ("bandit", "Bandit"),
        ];
        let found: Vec<&str> = TOOLS.iter().filter(|(n, _)| self.any_flow_text(&[n])).map(|(_, l)| *l).collect();
        let default_setup = self.snap.github.as_ref().and_then(|g| g.codeql_default_setup);
        if default_setup == Some(true) {
            pass("CodeQL default setup is on.")
        } else if !found.is_empty() {
            pass(format!("Workflows run {}.", found.join(", ")))
        } else if self.private() {
            fail("No scanning in CI. CodeQL needs a paid plan here; Gitleaks and Semgrep are free.")
        } else if default_setup == Some(false) {
            fail("CodeQL default setup is off and no workflow scans the code.")
        } else {
            unknown("No scanning workflow; GitHub's own setup isn't visible from here.")
        }
    }
}

fn is_semver(tag: &str) -> bool {
    // Allows prefixes such as `v1.2.3` and `package@1.2.3`.
    let tag = tag.rsplit(['@', '/']).next().unwrap_or(tag);
    let core = tag.trim_start_matches(|c: char| !c.is_ascii_digit()).split(['-', '+']).next().unwrap_or("");
    let mut n = 0;
    core.split('.').all(|p| {
        n += 1;
        !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())
    }) && n == 3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_tags() {
        for t in ["v1.2.3", "1.0.0-rc.1", "pkg@2.0.1", "cli/v0.1.0"] {
            assert!(is_semver(t), "{t}");
        }
        for t in ["nightly", "v1", "2026-12-24", "v1.2"] {
            assert!(!is_semver(t), "{t}");
        }
    }
}
