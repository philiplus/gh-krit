//! The whole path on a real folder: read, critique, plan, apply, and critique again.

use krit_core::*;
use std::fs;
use std::path::{Path, PathBuf};

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(".github/workflows")).unwrap();
    // Its own repository, so the surrounding one doesn't hide it.
    assert!(std::process::Command::new("git").arg("init").arg("-q").arg(&dir).status().unwrap().success());
    fs::write(dir.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    fs::write(dir.join("README.md"), "# Demo\n\nA small tool that does one thing.\n").unwrap();
    fs::write(dir.join(".github/workflows/ci.yml"), "on: [push, pull_request]\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo test\n").unwrap();
    dir
}

fn load(dir: &Path) -> (Snapshot, Critique, Vec<Fix>) {
    let snap = read(&Target::Local { path: dir.into() }, &Access::none()).unwrap();
    let c = critique(&snap, Some("oss-library")).unwrap();
    let p = plan(&snap, &c);
    (snap, c, p)
}

fn files(p: &[Fix]) -> Vec<&Fix> {
    p.iter().filter(|f| matches!(f.kind, FixKind::Files(_))).collect()
}

#[test]
fn applying_every_file_fix_earns_what_was_promised() {
    let dir = folder("all");
    let (snap, before, plan) = load(&dir);
    let chosen = files(&plan);
    assert!(chosen.len() > 8, "{}", chosen.len());
    // Both workflow fixes edit the same file.
    let edits = combine(&snap, &chosen).unwrap();
    let ci = edits.iter().find(|e| e.path == ".github/workflows/ci.yml").unwrap();
    assert!(ci.after.contains("permissions:\n  contents: read") && ci.after.contains("concurrency:"));
    assert!(ci.after.ends_with(ci.before.as_ref().unwrap().split_once('\n').unwrap().1));

    let Applied::Files(written) = apply_files(&snap, &Access::none(), &chosen).unwrap() else { panic!() };
    assert_eq!(written.len(), edits.len());
    let (_, after, _) = load(&dir);
    assert!(after.score > before.score + 15.0, "{} -> {}", before.score, after.score);
    for f in chosen {
        let now = after.finding(&f.check).unwrap();
        assert!(now.ratio > before.finding(&f.check).unwrap().ratio, "{} didn't improve: {}", f.check, now.evidence);
    }
}

#[test]
fn never_overwrites_newer_work() {
    let dir = folder("stale");
    let (snap, _, plan) = load(&dir);
    fs::write(dir.join("SECURITY.md"), "mine").unwrap();
    let chosen = files(&plan);
    assert!(apply_files(&snap, &Access::none(), &chosen).is_err());
    assert_eq!(fs::read_to_string(dir.join("SECURITY.md")).unwrap(), "mine");
    assert!(!dir.join(".editorconfig").exists(), "wrote some files before failing");
}

#[test]
#[cfg(unix)]
fn never_writes_through_a_link() {
    let dir = folder("link");
    let outside = folder("outside");
    let (snap, _, plan) = load(&dir);
    std::os::unix::fs::symlink(&outside, dir.join(".devcontainer")).unwrap();
    let fix: Vec<&Fix> = plan.iter().filter(|f| f.id == "devcontainer").collect();
    assert!(apply_files(&snap, &Access::none(), &fix).is_err());
    assert!(!outside.join("devcontainer.json").exists());
}

#[test]
fn generated_yaml_and_json_parse() {
    let dir = folder("yaml");
    fs::remove_dir_all(dir.join(".github/workflows")).unwrap();
    let (snap, _, plan) = load(&dir);
    for e in combine(&snap, &files(&plan)).unwrap() {
        if e.path.ends_with(".yml") {
            serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&e.after).unwrap_or_else(|x| panic!("{}: {x}", e.path));
        } else if e.path.ends_with(".json") {
            serde_json::from_str::<serde_json::Value>(&e.after).unwrap();
        }
    }
}
