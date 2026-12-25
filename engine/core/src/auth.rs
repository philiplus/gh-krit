//! Who reads and writes on GitHub: an account `gh` is signed in to, or the one from our own
//! browser sign-in (`signin.rs`).

use crate::error::{Error, Result};
use crate::signin::{self, SystemStore, TokenStore};
use crate::snapshot::Target;
use std::process::Command;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Account {
    pub login: String,
    pub active: bool,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "bindings", derive(uniffi::Enum))]
pub enum Source {
    Gh,
    Browser,
}

/// Can't be part of a login, so `ada@browser` is never someone's name.
const BROWSER: &str = "@browser";

impl Account {
    /// What `Access::account` takes to get exactly this one.
    pub fn id(&self) -> String {
        match self.source {
            Source::Gh => self.login.clone(),
            Source::Browser => format!("{}{BROWSER}", self.login),
        }
    }
}

/// A token and whose it is. `Debug` never prints the token.
#[derive(Clone)]
pub struct Access {
    pub login: Option<String>,
    token: Token,
}

#[derive(Clone)]
enum Token {
    None,
    Fixed(String),
    /// Asked for each time, because it expires while a window is open.
    Stored(Arc<dyn TokenStore>),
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
        .map_err(|_| Error::Auth("not signed in to GitHub; sign in with your browser (gh-krit login), or install GitHub CLI (gh)".into()))?;
    if !out.status.success() {
        return Err(Error::Auth(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The github.com accounts `gh` is signed in to, then the one from our browser sign-in.
pub fn accounts() -> Result<Vec<Account>> {
    // Either source is enough, so a problem with one only matters when the other has nothing.
    let browser = signin::saved_login(&SystemStore).ok().flatten();
    let mut all = match gh_accounts() {
        Err(e) if browser.is_none() => return Err(e),
        r => r.unwrap_or_default(),
    };
    if let Some(login) = browser {
        all.push(Account { login, active: all.is_empty(), source: Source::Browser });
    }
    Ok(all)
}

fn gh_accounts() -> Result<Vec<Account>> {
    let v: serde_json::Value = serde_json::from_str(&gh(&["auth", "status", "--json", "hosts"])?)?;
    Ok(v["hosts"]["github.com"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Account {
                login: a["login"].as_str()?.to_string(),
                active: a["active"].as_bool().unwrap_or(false),
                source: Source::Gh,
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
        Access { login: None, token: Token::None }
    }

    /// A token from somewhere else. `login` is only shown to the user.
    pub fn from_token(login: Option<String>, token: String) -> Access {
        Access { login, token: Token::Fixed(token) }
    }

    pub(crate) fn from_store(login: String, store: Arc<dyn TokenStore>) -> Access {
        Access { login: Some(login), token: Token::Stored(store) }
    }

    /// The browser sign-in that `store` holds, if there is one.
    pub fn signed_in(store: Arc<dyn TokenStore>) -> Result<Option<Access>> {
        Ok(signin::saved_login(&*store)?.map(|login| Access::from_store(login, store)))
    }

    /// `name` is a login, or an `Account::id`. For a plain login `gh` comes first, because its
    /// token isn't limited to the repositories our GitHub App was installed on.
    pub fn account(name: &str) -> Result<Access> {
        let browser = |login: &str| {
            let a = Access::signed_in(Arc::new(SystemStore))?;
            Ok::<_, Error>(a.filter(|a| a.login.as_deref().is_some_and(|l| l.eq_ignore_ascii_case(login))))
        };
        if let Some(login) = name.strip_suffix(BROWSER) {
            return browser(login)?.ok_or_else(|| Error::Auth(format!("{login} isn't signed in with a browser; run: gh-krit login")));
        }
        match gh(&["auth", "token", "--hostname", "github.com", "--user", name]) {
            Ok(token) => Ok(Access::from_token(Some(name.into()), token)),
            Err(e) => browser(name).ok().flatten().ok_or(e),
        }
    }

    /// Whether this acts through our GitHub App. That only reaches private repositories, and only
    /// writes, where it's installed.
    pub(crate) fn through_app(&self) -> bool {
        match &self.token {
            Token::Stored(_) => true,
            Token::Fixed(t) => t.starts_with("ghu_"),
            Token::None => false,
        }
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
            .or(all.first().filter(|a| all.iter().all(|b| b.login == a.login)))
            .or_else(|| if write { None } else { all.iter().find(|a| a.active) });
        match pick {
            Some(a) => Access::account(&a.id()),
            None if all.is_empty() => Err(Error::Auth("not signed in to GitHub; run: gh-krit login, or gh auth login".into())),
            None => Err(Error::Auth(format!(
                "choose the account to write with: {}",
                all.iter().map(Account::id).collect::<Vec<_>>().join(", ")
            ))),
        }
    }

    pub(crate) fn token(&self) -> Result<String> {
        match (&self.token, &self.login) {
            (Token::Fixed(t), _) => Ok(t.clone()),
            (Token::Stored(store), Some(login)) => signin::token(&**store, login),
            _ => Err(Error::Auth("this needs a GitHub account".into())),
        }
    }
}
