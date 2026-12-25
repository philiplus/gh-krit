//! GitHub access through the accounts `gh` is signed in to. Browser sign-in (OAuth device flow)
//! is planned for the phones and for desktops without `gh`; it would be another `Access` source.

use crate::error::{Error, Result};
use crate::snapshot::Target;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Account {
    pub login: String,
    pub active: bool,
}

/// A token and whose it is. `Debug` never prints the token.
#[derive(Clone)]
pub struct Access {
    pub login: Option<String>,
    token: Option<String>,
}

impl std::fmt::Debug for Access {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Access").field("login", &self.login).finish_non_exhaustive()
    }
}

fn gh(args: &[&str]) -> Result<String> {
    let out = Command::new("gh")
        .args(args)
        .output()
        .map_err(|_| Error::Auth("GitHub CLI (gh) isn't installed; it provides the sign-in".into()))?;
    if !out.status.success() {
        return Err(Error::Auth(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The github.com accounts `gh` is signed in to.
pub fn accounts() -> Result<Vec<Account>> {
    let v: serde_json::Value = serde_json::from_str(&gh(&["auth", "status", "--json", "hosts"])?)?;
    Ok(v["hosts"]["github.com"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Account {
                login: a["login"].as_str()?.to_string(),
                active: a["active"].as_bool().unwrap_or(false),
            })
        })
        .collect())
}

/// `github.account` from the current folder's repository, if that is a clone of `target`.
fn pinned(target: &Target) -> Option<String> {
    let git = |args: &[&str]| {
        let out = Command::new("git").args(args).output().ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !s.is_empty()).then_some(s)
    };
    let origin = Target::parse(&git(&["config", "--local", "--get", "remote.origin.url"])?).ok()?;
    let same = match (&origin, target) {
        (Target::GitHub { owner: a, name: b }, Target::GitHub { owner: c, name: d }) => {
            a.eq_ignore_ascii_case(c) && b.eq_ignore_ascii_case(d)
        }
        _ => false,
    };
    if same { git(&["config", "--local", "--get", "github.account"]) } else { None }
}

impl Access {
    /// For local folders, which need no account.
    pub fn none() -> Access {
        Access { login: None, token: None }
    }

    /// A token from somewhere other than `gh`. `login` is only shown to the user.
    pub fn from_token(login: Option<String>, token: String) -> Access {
        Access { login, token: Some(token) }
    }

    pub fn account(login: &str) -> Result<Access> {
        let token = gh(&["auth", "token", "--hostname", "github.com", "--user", login])?;
        Ok(Access { login: Some(login.into()), token: Some(token) })
    }

    /// The account to use when none was named: the one pinned with `git config github.account` in
    /// a clone we're running in, the one that owns the repository, or the only one.
    /// To read, gh's active account will do. To write, a choice between several is an error.
    pub fn choose(target: &Target, write: bool) -> Result<Access> {
        let Target::GitHub { owner, .. } = target else { return Ok(Access::none()) };
        if let Some(login) = pinned(target) {
            return Access::account(&login);
        }
        let all = accounts()?;
        let pick = all
            .iter()
            .find(|a| a.login.eq_ignore_ascii_case(owner))
            .or(if all.len() == 1 { all.first() } else { None })
            .or_else(|| if write { None } else { all.iter().find(|a| a.active) });
        match pick {
            Some(a) => Access::account(&a.login),
            None if all.is_empty() => Err(Error::Auth("not signed in; run: gh auth login".into())),
            None => Err(Error::Auth(format!(
                "choose the account to write with: {}",
                all.iter().map(|a| a.login.as_str()).collect::<Vec<_>>().join(", ")
            ))),
        }
    }

    pub(crate) fn token(&self) -> Result<&str> {
        self.token.as_deref().ok_or_else(|| Error::Auth("this needs a GitHub account".into()))
    }
}
