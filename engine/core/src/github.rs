use crate::auth::Access;
use crate::error::{Error, Result};
use crate::model::Visibility;
use crate::signin::INSTALL_URL;
use crate::snapshot::{GitHubFacts, MAX_WORKFLOWS, Pages, Release, Snapshot, Target, is_workflow, wanted};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Duration;

const API: &str = "https://api.github.com";
/// Larger files are skipped; nothing the checks read should be near this.
const MAX_BYTES: u64 = 400_000;

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .https_only(true)
        .build()
        .into()
}

pub(crate) struct Client {
    agent: ureq::Agent,
    token: String,
}

impl Client {
    pub fn new(access: &Access) -> Result<Client> {
        Ok(Client { agent: agent(), token: access.token()? })
    }

    pub fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let req = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{API}/{path}"))
            .header("authorization", format!("Bearer {}", self.token))
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28")
            .header("user-agent", "gh-krit");
        let sent = match body {
            Some(b) => {
                let req = req
                    .header("content-type", "application/json")
                    .body(b.to_string())
                    .map_err(|e| Error::Invalid(e.to_string()))?;
                self.agent.run(req)
            }
            None => self.agent.run(req.body(()).map_err(|e| Error::Invalid(e.to_string()))?),
        };
        let mut res = sent.map_err(|e| Error::Network(e.to_string()))?;
        let status = res.status().as_u16();
        let text = res
            .body_mut()
            .with_config()
            .limit(100 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| Error::Network(e.to_string()))?;
        if status >= 400 {
            let v: Value = serde_json::from_str(&text).unwrap_or_default();
            let mut message = v["message"].as_str().unwrap_or("request failed").to_string();
            for e in v["errors"].as_array().into_iter().flatten() {
                if let Some(m) = e["message"].as_str().or(e.as_str()) {
                    message.push_str(&format!("; {m}"));
                }
            }
            // What GitHub says when our app isn't installed there, in words that help.
            if message.starts_with("Resource not accessible by integration") {
                message = format!("the gh-krit app isn't allowed to do this here; install it on this repository: {INSTALL_URL}");
            }
            return Err(Error::GitHub { status, message });
        }
        if text.trim().is_empty() { Ok(Value::Null) } else { Ok(serde_json::from_str(&text)?) }
    }

    pub fn get(&self, path: &str) -> Result<Value> {
        self.call("GET", path, None)
    }

    fn graphql(&self, query: &str, variables: Value) -> Result<Value> {
        let mut v = self.call("POST", "graphql", Some(&json!({"query": query, "variables": variables})))?;
        if v["data"]["repository"].is_null() {
            let message = v["errors"][0]["message"].as_str().unwrap_or("no such repository").to_string();
            return Err(Error::GitHub { status: 404, message });
        }
        Ok(v["data"]["repository"].take())
    }
}

/// "Hidden from us" becomes None; a real failure stays an error.
fn visible(r: Result<Value>) -> Result<Option<Value>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(Error::GitHub { status: 401 | 429, .. }) | Err(Error::Network(_)) => r.map(Some),
        Err(Error::GitHub { status: 403, ref message }) if message.contains("rate limit") => r.map(Some),
        Err(Error::GitHub { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The same, where GitHub answers 404 for "there is none".
fn exists(r: Result<Value>) -> Result<Option<Option<Value>>> {
    match r {
        Err(Error::GitHub { status: 404, .. }) => Ok(Some(None)),
        r => Ok(visible(r)?.map(Some)),
    }
}

const FACTS: &str = r#"query($owner:String!,$name:String!){repository(owner:$owner,name:$name){
  nameWithOwner description homepageUrl isPrivate isArchived pushedAt stargazerCount usesCustomOpenGraphImage
  primaryLanguage{name} licenseInfo{spdxId} viewerPermission hasDiscussionsEnabled isSecurityPolicyEnabled
  repositoryTopics(first:30){nodes{topic{name}}}
  labels(first:100){nodes{name}}
  milestones(states:OPEN){totalCount}
  releases(first:1,orderBy:{field:CREATED_AT,direction:DESC}){totalCount nodes{tagName}}
  latestRelease{tagName immutable releaseAssets{totalCount}}
  codeOfConduct{key} contributingGuidelines{url}
  issueTemplates{filename} pullRequestTemplates{filename}
  defaultBranchRef{name target{oid}}
}}"#;

pub(crate) fn read(owner: &str, name: &str, access: &Access) -> Result<Snapshot> {
    let gh = Client::new(access)?;
    let vars = json!({"owner": owner, "name": name});
    let r = gh.graphql(FACTS, vars.clone()).map_err(|e| match e {
        Error::GitHub { status: 404, .. } => Error::Invalid(format!(
            "{owner}/{name} doesn't exist, or {} can't see it{}",
            access.login.as_deref().unwrap_or("this account"),
            if access.through_app() { format!("; if it's private, install the gh-krit app on it: {INSTALL_URL}") } else { String::new() }
        )),
        e => e,
    })?;
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let full = s(&r["nameWithOwner"]);
    let branch = s(&r["defaultBranchRef"]["name"]);
    let head = s(&r["defaultBranchRef"]["target"]["oid"]);
    if head.is_empty() {
        return Err(Error::Invalid(format!("{full} has no commits yet")));
    }
    let mut warnings = Vec::new();

    let tree = gh.get(&format!("repos/{full}/git/trees/{head}?recursive=1"))?;
    if tree["truncated"].as_bool() == Some(true) {
        warnings.push("GitHub cut the file list short, so some files may be missed.".into());
    }
    let blobs: BTreeMap<String, u64> = tree["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["type"] == "blob")
        .map(|e| (s(&e["path"]), e["size"].as_u64().unwrap_or(0)))
        .collect();
    let files: Vec<String> = blobs.keys().cloned().collect();
    let flows = files.iter().filter(|f| is_workflow(f)).count();
    if flows > MAX_WORKFLOWS {
        warnings.push(format!("Read {MAX_WORKFLOWS} of {flows} workflows."));
    }
    let want: Vec<String> = wanted(&files).into_iter().filter(|f| blobs[f] <= MAX_BYTES).collect();
    let permission = s(&r["viewerPermission"]);
    let can_admin = permission == "ADMIN";
    let branch_path = branch.replace('%', "%25").replace('#', "%23").replace('?', "%3F").replace('&', "%26");

    // Independent requests, so they run side by side.
    let gh = &gh;
    let get = |path: String| move || gh.get(&format!("repos/{path}"));
    let (texts, rest, workflows, runs, pages, rulesets, branch_info, alerts, projects) = std::thread::scope(|t| {
        let texts: Vec<_> = want.chunks(20).map(|c| t.spawn(|| read_texts(gh, owner, name, &head, c))).collect();
        let rest = t.spawn(get(full.clone()));
        let workflows = t.spawn(get(format!("{full}/actions/workflows?per_page=100")));
        let runs = t.spawn(get(format!("{full}/actions/runs?branch={branch_path}&status=completed&per_page=50")));
        let pages = t.spawn(get(format!("{full}/pages")));
        let rulesets = t.spawn(get(format!("{full}/rulesets")));
        let branch_info = t.spawn(get(format!("{full}/branches/{branch_path}")));
        // 204 when on, 404 when off; only admins may ask.
        let alerts = can_admin.then(|| t.spawn(get(format!("{full}/vulnerability-alerts"))));
        // Needs the read:project scope, so it's asked on its own.
        let projects = t.spawn(|| {
            gh.graphql(
                "query($owner:String!,$name:String!){repository(owner:$owner,name:$name){projectsV2(first:1){totalCount}}}",
                vars.clone(),
            )
        });
        (
            texts.into_iter().map(join).collect::<Vec<_>>(),
            join(rest),
            join(workflows),
            join(runs),
            join(pages),
            join(rulesets),
            join(branch_info),
            alerts.map(join),
            join(projects),
        )
    });
    let texts = texts.into_iter().collect::<Result<Vec<_>>>()?.into_iter().flatten().collect();
    let rest = rest?;
    let codeql_default_setup = visible(workflows)?.map(|w| {
        w["workflows"].as_array().into_iter().flatten().any(|w| {
            w["state"] == "active"
                && w["path"].as_str().is_some_and(|p| p.starts_with("dynamic/github-code-scanning"))
        })
    });
    let runs = visible(runs)?.map(|v| {
        let ends: Vec<&str> = v["workflow_runs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r["conclusion"].as_str())
            .filter(|c| matches!(*c, "success" | "failure" | "timed_out" | "startup_failure"))
            .collect();
        (ends.iter().filter(|c| **c == "success").count() as u64, ends.len() as u64)
    });
    let pages = exists(pages)?.map(|p| match p {
        None => Pages::Off,
        Some(p) if p["build_type"] == "workflow" => Pages::Workflow(s(&p["html_url"])),
        Some(p) => Pages::Branch(s(&p["html_url"])),
    });
    let rulesets = visible(rulesets)?.map(|v| {
        v.as_array().into_iter().flatten().filter(|r| r["enforcement"] == "active").count() as u64
    });
    let branch_protected = visible(branch_info)?.and_then(|v| v["protected"].as_bool());
    let vulnerability_alerts = match alerts {
        Some(a) => exists(a)?.map(|a| a.is_some()),
        None => None,
    };
    // An app is only told about public projects, so its zero may hide private ones.
    let projects = projects.ok().and_then(|v| v["projectsV2"]["totalCount"].as_u64()).filter(|n| *n > 0 || !access.through_app());

    let names = |v: &Value, f: &dyn Fn(&Value) -> String| -> Vec<String> {
        v.as_array().into_iter().flatten().map(f).filter(|n| !n.is_empty()).collect()
    };
    let release = &r["latestRelease"];
    let github = GitHubFacts {
        description: s(&r["description"]),
        homepage: s(&r["homepageUrl"]),
        topics: names(&r["repositoryTopics"]["nodes"], &|n| s(&n["topic"]["name"])),
        custom_social_preview: r["usesCustomOpenGraphImage"].as_bool().unwrap_or(false),
        stars: r["stargazerCount"].as_u64().unwrap_or(0),
        language: r["primaryLanguage"]["name"].as_str().map(Into::into),
        license: r["licenseInfo"]["spdxId"].as_str().map(Into::into),
        archived: r["isArchived"].as_bool().unwrap_or(false),
        default_branch: branch,
        head,
        can_push: matches!(permission.as_str(), "ADMIN" | "MAINTAIN" | "WRITE"),
        can_admin,
        discussions: r["hasDiscussionsEnabled"].as_bool().unwrap_or(false),
        labels: names(&r["labels"]["nodes"], &|n| s(&n["name"])),
        open_milestones: r["milestones"]["totalCount"].as_u64().unwrap_or(0),
        projects,
        releases: r["releases"]["totalCount"].as_u64().unwrap_or(0),
        latest_release: if release.is_null() {
            // Only pre-releases or drafts.
            r["releases"]["nodes"][0]["tagName"].as_str().map(|t| Release { tag: t.into(), ..Default::default() })
        } else {
            Some(Release {
                tag: s(&release["tagName"]),
                immutable: release["immutable"].as_bool().unwrap_or(false),
                assets: release["releaseAssets"]["totalCount"].as_u64().unwrap_or(0),
            })
        },
        code_of_conduct: !r["codeOfConduct"].is_null(),
        contributing: !r["contributingGuidelines"].is_null(),
        security_policy: r["isSecurityPolicyEnabled"].as_bool().unwrap_or(false),
        issue_templates: names(&r["issueTemplates"], &|n| s(&n["filename"])),
        pr_template: r["pullRequestTemplates"].as_array().is_some_and(|a| !a.is_empty()),
        pages,
        rulesets,
        branch_protected,
        runs,
        codeql_default_setup,
        push_protection: rest["security_and_analysis"]["secret_scanning_push_protection"]["status"]
            .as_str()
            .map(|s| s == "enabled"),
        vulnerability_alerts,
    };
    Ok(Snapshot {
        target: Target::GitHub { owner: owner.into(), name: name.into() },
        name: full,
        visibility: if r["isPrivate"].as_bool() == Some(true) { Visibility::Private } else { Visibility::Public },
        files,
        texts,
        idle_days: r["pushedAt"].as_str().and_then(days_since),
        github: Some(github),
        warnings,
    })
}

fn join<T>(h: std::thread::ScopedJoinHandle<'_, T>) -> T {
    h.join().unwrap_or_else(|p| std::panic::resume_unwind(p))
}

fn read_texts(gh: &Client, owner: &str, name: &str, head: &str, paths: &[String]) -> Result<BTreeMap<String, String>> {
    let fields: String = paths
        .iter()
        .enumerate()
        .map(|(i, p)| format!("f{i}:object(expression:{}){{... on Blob{{text}}}} ", json!(format!("{head}:{p}"))))
        .collect();
    let q = format!("query($owner:String!,$name:String!){{repository(owner:$owner,name:$name){{{fields}}}}}");
    let v = gh.graphql(&q, json!({"owner": owner, "name": name}))?;
    Ok(paths
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((p.clone(), v[format!("f{i}")]["text"].as_str()?.to_string())))
        .collect())
}

/// Whole days since an ISO 8601 UTC timestamp.
fn days_since(iso: &str) -> Option<i64> {
    let mut p = iso.get(..10)?.split('-').map(|n| n.parse::<i64>().ok());
    let days = days_from_civil(p.next()??, p.next()??, p.next()??);
    Some((unix_now() / 86_400 - days).max(0))
}

pub(crate) fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_days() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2026, 12, 24), 20_811);
    }
}
