//! The parts of a GitHub Actions workflow the checks look at.

use serde_yaml_ng::Value;

#[derive(Debug, Default)]
pub struct Workflow {
    pub path: String,
    pub text: String,
    pub on_push: bool,
    pub on_pull_request: bool,
    pub permissions: bool,
    pub concurrency: bool,
    /// Every `uses:` that names another repository.
    pub uses: Vec<String>,
}

impl Workflow {
    /// None when it isn't valid YAML or has no jobs.
    pub fn parse(path: &str, text: &str) -> Option<Workflow> {
        let v: Value = serde_yaml_ng::from_str(text).ok()?;
        let jobs = v.get("jobs")?.as_mapping()?;
        let on = v.get("on");
        let has_event = |name: &str| match on {
            Some(Value::String(s)) => s == name,
            Some(Value::Sequence(l)) => l.iter().any(|e| e.as_str() == Some(name)),
            Some(Value::Mapping(m)) => m.contains_key(name),
            _ => false,
        };
        let all_jobs = |key: &str| !jobs.is_empty() && jobs.values().all(|j| j.get(key).is_some());
        let mut uses = Vec::new();
        for job in jobs.values() {
            uses.extend(job.get("uses").and_then(Value::as_str));
            for step in job.get("steps").and_then(Value::as_sequence).into_iter().flatten() {
                uses.extend(step.get("uses").and_then(Value::as_str));
            }
        }
        Some(Workflow {
            path: path.into(),
            text: text.into(),
            on_push: has_event("push"),
            on_pull_request: has_event("pull_request") || has_event("merge_group"),
            permissions: v.get("permissions").is_some() || all_jobs("permissions"),
            concurrency: v.get("concurrency").is_some() || jobs.values().any(|j| j.get("concurrency").is_some()),
            uses: uses
                .into_iter()
                .filter(|u| !u.starts_with("./") && !u.starts_with("docker://"))
                .map(Into::into)
                .collect(),
        })
    }

    pub fn uses_any(&self, names: &[&str]) -> bool {
        self.uses.iter().any(|u| names.iter().any(|n| u.starts_with(n)))
    }

    /// Runs on ordinary code changes.
    pub fn is_ci(&self) -> bool {
        self.on_push || self.on_pull_request
    }
}

pub fn is_pinned(uses: &str) -> bool {
    uses.rsplit_once('@').is_some_and(|(_, r)| r.len() >= 40 && r.chars().all(|c| c.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_workflow() {
        let w = Workflow::parse(
            "ci.yml",
            "on: [push, pull_request]\njobs:\n  a:\n    permissions: {}\n    steps:\n      - uses: actions/checkout@v4\n      - uses: ./local\n",
        )
        .unwrap();
        assert!(w.on_push && w.on_pull_request && w.permissions && !w.concurrency);
        assert_eq!(w.uses, ["actions/checkout@v4"]);
        assert!(!is_pinned(&w.uses[0]));
        assert!(is_pinned("a/b@0123456789012345678901234567890123456789"));
        assert!(Workflow::parse("x", "a: [").is_none());
    }
}
