use crate::checks::Context;
use crate::error::{Error, Result};
use crate::knowledge;
use crate::model::*;
use crate::snapshot::Snapshot;

/// Scores a snapshot. `archetype` is an id from `knowledge::archetypes()`; None picks one.
pub fn critique(snap: &Snapshot, archetype: Option<&str>) -> Result<Critique> {
    let id = archetype.unwrap_or_else(|| detect(snap));
    let archetype = knowledge::archetype(id).ok_or_else(|| {
        let all: Vec<&str> = knowledge::archetypes().iter().map(|a| a.id.as_str()).collect();
        Error::Invalid(format!("no archetype \"{id}\"; choose from {}", all.join(", ")))
    })?;
    let cx = Context::new(snap);
    let mut findings: Vec<Finding> = knowledge::checks().iter().map(|c| judge(&cx, c)).collect();

    // Checks we can't judge leave the score. A pillar's weight shrinks with its unknown share, so
    // that one visible check can't stand in for the rest. Checks that don't count for private
    // repos don't shrink it: the private weights already allow for them.
    let judged = |f: &Finding| !matches!(f.status, Status::Unknown | Status::NotApplicable);
    let possible = |p: &str| -> f64 { findings.iter().filter(|f| f.check.pillar == p && judged(f)).map(|f| f.check.points).sum() };
    let pillars: Vec<PillarScore> = knowledge::pillars()
        .iter()
        .map(|p| {
            let max = possible(&p.id);
            let got: f64 = findings.iter().filter(|f| f.check.pillar == p.id && judged(f)).map(|f| f.check.points * f.ratio).sum();
            let hidden: f64 = findings.iter().filter(|f| f.check.pillar == p.id && f.status == Status::Unknown).map(|f| f.check.points).sum();
            let known = if max > 0.0 { max / (max + hidden) } else { 0.0 };
            PillarScore {
                pillar: p.clone(),
                weight: archetype.weights[&p.id] * known,
                percent: (max > 0.0).then(|| 100.0 * got / max),
            }
        })
        .collect();
    let weight: f64 = pillars.iter().map(|p| p.weight).sum();
    let score = pillars.iter().filter_map(|p| p.percent.map(|x| x * p.weight)).sum::<f64>() / weight.max(1.0);
    let gains: Vec<f64> = findings
        .iter()
        .map(|f| {
            if judged(f) {
                let own = pillars.iter().find(|p| p.pillar.id == f.check.pillar).map_or(0.0, |p| p.weight);
                let share = own / weight.max(1.0);
                100.0 * share * f.check.points * (1.0 - f.ratio) / possible(&f.check.pillar)
            } else {
                0.0
            }
        })
        .collect();
    for (f, g) in findings.iter_mut().zip(gains) {
        f.gain = g;
    }

    let mut tally = Tally::default();
    for f in &findings {
        *match f.status {
            Status::Pass => &mut tally.pass,
            Status::Partial => &mut tally.partial,
            Status::Fail => &mut tally.fail,
            Status::Unknown => &mut tally.unknown,
            Status::NotApplicable => &mut tally.not_applicable,
        } += 1;
    }
    let ids = |keep: &dyn Fn(&Finding) -> bool, by: &dyn Fn(&Finding) -> f64| -> Vec<String> {
        let mut v: Vec<&Finding> = findings.iter().filter(|f| keep(f)).collect();
        v.sort_by(|a, b| by(b).total_cmp(&by(a)));
        v.into_iter().map(|f| f.check.id.clone()).collect()
    };
    let quick_wins = ids(&|f| f.gain > 0.0 && f.check.effort == Effort::QuickWin, &|f| f.gain);
    let strengths = ids(&|f| f.status == Status::Pass, &|f| f.check.points);
    let (grade, label) = grade(score);
    Ok(Critique {
        name: snap.name.clone(),
        summary: summary(snap),
        visibility: snap.visibility,
        archetype: archetype.clone(),
        score,
        grade: grade.into(),
        grade_label: label.into(),
        tally,
        pillars,
        findings,
        quick_wins,
        strengths,
        warnings: snap.warnings.clone(),
    })
}

fn judge(cx: &Context, check: &Check) -> Finding {
    let make = |status, ratio, evidence: String| Finding { check: check.clone(), status, ratio, evidence, gain: 0.0 };
    if check.scope == Scope::PublicOnly && cx.snap.visibility == Visibility::Private {
        return make(Status::NotApplicable, 0.0, "Doesn't count for private repos.".into());
    }
    let out = cx.evaluate(&check.id).unwrap_or_else(|| panic!("no code for check {}", check.id));
    match out.ratio {
        None => make(Status::Unknown, 0.0, out.evidence),
        Some(r) if r >= 0.999 => make(Status::Pass, 1.0, out.evidence),
        Some(r) if r <= 0.001 => make(Status::Fail, 0.0, out.evidence),
        Some(r) => make(Status::Partial, r, out.evidence),
    }
}

fn grade(score: f64) -> (&'static str, &'static str) {
    match score.round() as i64 {
        93.. => ("A+", "Exemplary"),
        85.. => ("A", "Excellent"),
        70.. => ("B", "Solid"),
        55.. => ("C", "Fair"),
        40.. => ("D", "Weak"),
        _ => ("F", "Bare"),
    }
}

fn detect(snap: &Snapshot) -> &'static str {
    if snap.visibility == Visibility::Private {
        return "private-team";
    }
    let pkg = snap.text("package.json");
    let web = ["\"next\"", "\"react-dom\"", "\"vue\"", "\"svelte\"", "\"@angular/core\"", "\"astro\"", "\"nuxt\""].iter().any(|d| pkg.contains(d));
    if web && pkg.contains("\"private\": true") {
        "web-app"
    } else if snap.find(&["Cargo.toml", "go.mod", "pyproject.toml", "package.json", "setup.py", "pom.xml", "build.gradle.kts", "CMakeLists.txt"]).is_some() {
        "oss-library"
    } else {
        "default"
    }
}

fn summary(snap: &Snapshot) -> String {
    let mut parts = Vec::new();
    if let Some(g) = &snap.github {
        parts.extend(g.language.clone());
        parts.push(format!("{} star{}", g.stars, if g.stars == 1 { "" } else { "s" }));
        parts.extend(g.license.clone().filter(|l| l != "NOASSERTION"));
        if g.archived {
            parts.push("archived".into());
        }
    }
    parts.push(format!("{} files", snap.files.len()));
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::{GitHubFacts, Target};

    fn snap(visibility: Visibility, github: Option<GitHubFacts>) -> Snapshot {
        Snapshot {
            target: Target::Local { path: "/x".into() },
            name: "x".into(),
            visibility,
            files: vec![],
            texts: Default::default(),
            idle_days: None,
            github,
            warnings: vec![],
        }
    }

    #[test]
    fn rubric_adds_up() {
        assert_eq!(knowledge::checks().len(), 43);
        assert_eq!(knowledge::checks().iter().map(|c| c.points).sum::<f64>(), 100.0);
        for a in knowledge::archetypes() {
            assert_eq!(a.weights.values().sum::<f64>(), 100.0, "{}", a.id);
            assert_eq!(a.weights.len(), knowledge::pillars().len());
        }
    }

    #[test]
    fn every_check_has_code_and_gains_close_the_gap() {
        for v in [Visibility::Public, Visibility::Private] {
            for g in [None, Some(GitHubFacts::default())] {
                for a in knowledge::archetypes() {
                    let c = critique(&snap(v, g.clone()), Some(&a.id)).unwrap();
                    let total = c.score + c.findings.iter().map(|f| f.gain).sum::<f64>();
                    assert!((total - 100.0).abs() < 1e-6, "{} {total}", a.id);
                }
            }
        }
    }

    #[test]
    fn labels_github_adds_itself_dont_count() {
        let github = ["accessibility", "bug", "documentation", "duplicate", "enhancement", "good first issue", "help wanted", "invalid", "question", "wontfix"];
        let facts = GitHubFacts { labels: github.map(Into::into).to_vec(), ..Default::default() };
        let c = critique(&snap(Visibility::Public, Some(facts)), None).unwrap();
        assert_eq!(c.finding("labels").unwrap().evidence, "Only GitHub's default labels.");
    }

    #[test]
    fn unknown_never_costs_points() {
        let c = critique(&snap(Visibility::Public, None), None).unwrap();
        // One 2-point check is all we can see of Pages & Releases; it mustn't act for all 10.
        assert!(c.finding("release_notes_config").unwrap().gain < 4.0);
        let f = c.finding("topics").unwrap();
        assert_eq!((f.status, f.gain), (Status::Unknown, 0.0));
        let private = critique(&snap(Visibility::Private, None), None).unwrap();
        assert_eq!(private.archetype.id, "private-team");
        assert_eq!(private.finding("license").unwrap().status, Status::NotApplicable);
    }
}
