use clap::{Parser, Subcommand};
use krit_core::*;
use std::io::{IsTerminal, Write};
use std::process::ExitCode;
use std::sync::Arc;

/// `println!` that ends quietly when the reader goes away, as in `gh-krit check … | head`.
macro_rules! say {
    ($($t:tt)*) => {
        if writeln!(std::io::stdout(), $($t)*).is_err() {
            std::process::exit(0);
        }
    };
}

/// Critique a GitHub repository or local folder, and fix what it finds.
#[derive(Parser)]
#[command(name = "gh-krit", version)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(clap::Args)]
struct Source {
    /// owner/repo, a GitHub URL, or a folder path such as .
    target: String,
    /// Weigh the checks for this kind of repo: default, oss-library, web-app, portfolio-showcase, private-team
    #[arg(long = "as", value_name = "KIND")]
    archetype: Option<String>,
    /// The account to use: a login, or an entry from `gh-krit accounts`
    #[arg(long, value_name = "LOGIN")]
    account: Option<String>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Score the repository
    Check {
        #[command(flatten)]
        source: Source,
        /// Show every check, not just the summary
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
        /// Exit with code 2 below this score, for CI
        #[arg(long, value_name = "SCORE")]
        min: Option<f64>,
    },
    /// List the fixes, or preview the ones you name
    Fixes {
        #[command(flatten)]
        source: Source,
        ids: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// Apply the fixes you name: files as one pull request, settings after you confirm each
    Apply {
        #[command(flatten)]
        source: Source,
        #[arg(required = true)]
        ids: Vec<String>,
        /// Your own value for a setting
        #[arg(long, value_name = "ID=VALUE")]
        set: Vec<String>,
    },
    /// List the 43 checks
    Rubric,
    /// What GitHub Free gives public and private repos
    Matrix,
    /// Copyable examples
    Patterns,
    /// List the accounts from gh and from `gh-krit login`
    Accounts,
    /// Sign in to GitHub with your browser, if you don't use gh
    Login,
    /// Forget the browser sign-in on this computer
    Logout,
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("gh-krit: {e}");
            ExitCode::FAILURE
        }
    }
}

fn load(s: &Source, write: bool) -> Result<(Snapshot, Access, Critique)> {
    let target = Target::parse(&s.target)?;
    let access = match (&s.account, &target) {
        (Some(login), Target::GitHub { .. }) => Access::account(login)?,
        _ => Access::choose(&target, write)?,
    };
    let snap = read(&target, &access)?;
    let c = critique(&snap, s.archetype.as_deref())?;
    Ok((snap, access, c))
}

fn choose<'a>(plan: &'a [Fix], ids: &[String]) -> Result<Vec<&'a Fix>> {
    ids.iter()
        .map(|id| plan.iter().find(|f| &f.id == id).ok_or_else(|| Error::Invalid(format!("no fix \"{id}\" for this repo; see: gh-krit fixes"))))
        .collect()
}

fn run(cmd: Cmd) -> Result<ExitCode> {
    match cmd {
        Cmd::Check { source, all, json, min } => {
            let (_, _, c) = load(&source, false)?;
            if json {
                say!("{}", serde_json::to_string_pretty(&c)?);
            } else {
                report(&c, all);
            }
            if min.is_some_and(|m| c.score < m) {
                return Ok(ExitCode::from(2));
            }
        }
        Cmd::Fixes { source, ids, json } => {
            let (snap, _, c) = load(&source, false)?;
            let plan = plan(&snap, &c);
            let chosen = choose(&plan, &ids)?;
            if json {
                let shown: Vec<&Fix> = if ids.is_empty() { plan.iter().collect() } else { chosen };
                say!("{}", serde_json::to_string_pretty(&shown)?);
            } else if ids.is_empty() {
                for f in &plan {
                    let kind = match f.kind {
                        FixKind::Files(_) => "file",
                        FixKind::Setting(_) => "setting",
                        FixKind::Guide(_) => "guide",
                    };
                    say!("{:>5}  {:<8} {:<22} {}", format!("+{:.1}", f.gain), kind, f.id, f.title);
                }
                say!("\nPreview: gh-krit fixes {0} ID…\nApply:   gh-krit apply {0} ID…", source.target);
            } else {
                preview(&snap, &chosen)?;
            }
        }
        Cmd::Apply { source, ids, set } => {
            let (snap, access, c) = load(&source, true)?;
            let plan = plan(&snap, &c);
            let mut values = std::collections::HashMap::new();
            for s in &set {
                let (id, v) = s.split_once('=').ok_or_else(|| Error::Invalid(format!("--set {s}: write ID=VALUE")))?;
                if !ids.iter().any(|i| i == id) {
                    return Err(Error::Invalid(format!("--set {id}: that fix isn't being applied")));
                }
                values.insert(id, v);
            }
            let chosen = choose(&plan, &ids)?;
            if let Some(g) = chosen.iter().find(|f| matches!(f.kind, FixKind::Guide(_))) {
                return Err(Error::Invalid(format!("\"{}\" has to be done by hand; see: gh-krit fixes {} {}", g.id, source.target, g.id)));
            }
            let (files, settings): (Vec<&Fix>, Vec<&Fix>) = chosen.into_iter().partition(|f| matches!(f.kind, FixKind::Files(_)));
            if !files.is_empty() {
                preview(&snap, &files)?;
                let (ask, no) = match snap.target {
                    Target::Local { .. } => ("Write these files?".to_string(), "No files written."),
                    Target::GitHub { .. } => (
                        format!("Open a pull request on {} as {}?", snap.name, access.login.as_deref().unwrap_or("?")),
                        "No pull request opened.",
                    ),
                };
                if confirm(&ask)? {
                    match apply_files(&snap, &access, &files)? {
                        Applied::PullRequest { url } => say!("Opened {url}"),
                        Applied::Files(p) => say!("Wrote {}", p.join(", ")),
                    }
                } else {
                    say!("{no}");
                }
            }
            for f in settings {
                let FixKind::Setting(s) = &f.kind else { continue };
                let value = values.get(f.id.as_str()).copied().unwrap_or(&s.proposed);
                say!("\n{} on {}\n  now: {}\n  new: {value}", f.title, snap.name, if s.current.is_empty() { "(empty)" } else { &s.current });
                if let Some(n) = &f.note {
                    say!("  {n}");
                }
                if confirm("Change it?")? {
                    apply_setting(&snap, &access, s, value)?;
                    say!("Changed.");
                } else {
                    say!("Left as it was.");
                }
            }
        }
        Cmd::Rubric => {
            for p in knowledge::pillars() {
                say!("\n{}", p.name);
                for c in knowledge::checks().iter().filter(|c| c.pillar == p.id) {
                    say!("{:>5}  {:<22} {} ({}, {})", c.points, c.id, c.title, c.effort.label().to_lowercase(), c.scope.label().to_lowercase());
                }
            }
        }
        Cmd::Matrix => {
            for m in knowledge::matrix() {
                say!("\n{} [{}]\n  Public:     {}\n  Private:    {}\n  Workaround: {}", m.name, m.category, m.public, m.private, m.workaround);
            }
        }
        Cmd::Patterns => {
            for p in knowledge::patterns() {
                say!("\n── {} [{}]\n{}", p.title, p.tag, p.code);
            }
        }
        Cmd::Accounts => {
            for a in accounts()? {
                say!("{}{}", a.id(), if a.active && a.source == krit_core::Source::Gh { " (active in gh)" } else { "" });
            }
        }
        Cmd::Login => {
            let s = SignIn::start()?;
            say!("Open {} and enter this code: {}\nWaiting…", s.url, s.code);
            let access = s.wait(Arc::new(SystemStore))?;
            say!("Signed in as {}.\nFor private repos and to apply fixes, choose the repos gh-krit may reach: {INSTALL_URL}", access.login.unwrap_or_default());
        }
        Cmd::Logout => {
            sign_out(&SystemStore)?;
            say!("Signed out on this computer. To take the permission back on GitHub too: {REVOKE_URL}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Writing always needs a person at a terminal; there is no flag to skip this.
fn confirm(question: &str) -> Result<bool> {
    if !std::io::stdin().is_terminal() {
        return Err(Error::Invalid("applying asks for confirmation, so run it in a terminal".into()));
    }
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    Ok(matches!(line.trim().to_lowercase().as_str(), "y" | "yes"))
}

fn preview(snap: &Snapshot, fixes: &[&Fix]) -> Result<()> {
    for f in fixes {
        match &f.kind {
            FixKind::Guide(g) => say!("# {}\n{g}\n", f.title),
            FixKind::Setting(s) => say!("# {}\n  now: {}\n  new: {}\n", f.title, s.current, s.proposed),
            FixKind::Files(_) => say!("# {}", f.title),
        }
        if let Some(n) = &f.note {
            say!("  Note: {n}");
        }
    }
    for e in combine(snap, fixes)? {
        say!("\n--- {} {}", e.path, if e.before.is_some() { "(edit)" } else { "(new)" });
        for l in diff_lines(&e) {
            say!("{l}");
        }
    }
    Ok(())
}

/// Every fix only adds lines, so a two-pointer walk is an exact diff.
fn diff_lines(e: &FileEdit) -> Vec<String> {
    let mut old = e.before.as_deref().unwrap_or("").lines().peekable();
    e.after
        .lines()
        .map(|l| if old.peek() == Some(&l) { old.next(); format!("  {l}") } else { format!("+ {l}") })
        .collect()
}

fn report(c: &Critique, all: bool) {
    say!("{}  {:.0}/100  {} {}", c.name, c.score, c.grade, c.grade_label);
    say!("{}\nWeighed as: {}", c.summary, c.archetype.name);
    let t = &c.tally;
    let mut line = format!("{} pass, {} partial, {} fail", t.pass, t.partial, t.fail);
    if t.unknown > 0 {
        line.push_str(&format!(", {} unknown", t.unknown));
    }
    if t.not_applicable > 0 {
        line.push_str(&format!(", {} not for private repos", t.not_applicable));
    }
    say!("{line}\n");
    for p in &c.pillars {
        let pct = p.percent.unwrap_or(0.0);
        let bar = (pct / 5.0).round() as usize;
        let num = p.percent.map_or("  ?".into(), |x| format!("{x:>3.0}%"));
        say!("{:<34} {}{} {num}  weight {:.0}", p.pillar.name, "█".repeat(bar), "░".repeat(20 - bar), p.weight);
    }
    if all {
        for p in &c.pillars {
            say!("\n{}", p.pillar.name);
            for f in c.findings.iter().filter(|f| f.check.pillar == p.pillar.id) {
                let mark = match f.status {
                    Status::Pass => "✓",
                    Status::Partial => "~",
                    Status::Fail => "✗",
                    Status::Unknown => "?",
                    Status::NotApplicable => "·",
                };
                let gain = if f.gain >= 0.05 { format!("+{:.1}", f.gain) } else { String::new() };
                say!("  {mark} {:<52} {gain:>5}  {}", f.check.title, f.evidence);
            }
        }
    } else if !c.quick_wins.is_empty() {
        say!("\nQuick wins");
        for f in c.quick_wins.iter().take(6).filter_map(|id| c.finding(id)) {
            say!("  +{:.1}  {}: {}", f.gain, f.check.title, f.evidence);
        }
    }
    for w in &c.warnings {
        say!("\nNote: {w}");
    }
}
