//! What Kotlin and Swift see, on top of the plain types in the rest of the crate.
//!
//! Every call that reaches GitHub, a folder or `gh` blocks: call it off the UI thread.

use crate::{Account, Applied, Archetype, Capability, Check, Critique, Effort, Error, FileEdit, Fix, Pattern, Pillar, Scope, SettingFix, Snapshot, Target, Weights};
use std::collections::HashMap;
use std::sync::Arc;

uniffi::custom_type!(Weights, HashMap<String, f64>, {
    lower: |w| w.0.into_iter().collect(),
    try_lift: |m| Ok(Weights(m.into_iter().collect())),
});

/// The message is written for the user.
#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum KritError {
    #[error("{0}")]
    SignIn(String),
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    Other(String),
}

impl From<Error> for KritError {
    fn from(e: Error) -> KritError {
        let message = e.to_string();
        match e {
            Error::Auth(_) | Error::GitHub { status: 401, .. } => KritError::SignIn(message),
            Error::Network(_) => KritError::Network(message),
            _ => KritError::Other(message),
        }
    }
}

type Result<T> = std::result::Result<T, KritError>;

/// Who reads and writes. Holds the token, and never gives it back.
#[derive(uniffi::Object)]
pub struct GitHubAccess(crate::Access);

#[uniffi::export]
impl GitHubAccess {
    #[uniffi::constructor]
    pub fn from_token(login: Option<String>, token: String) -> Self {
        GitHubAccess(crate::Access::from_token(login, token))
    }

    /// An account `gh` is signed in to. Desktop only.
    #[uniffi::constructor]
    pub fn from_gh(login: String) -> Result<Self> {
        Ok(GitHubAccess(crate::Access::account(&login)?))
    }

    /// Enough for a local folder.
    #[uniffi::constructor]
    pub fn none() -> Self {
        GitHubAccess(crate::Access::none())
    }

    pub fn login(&self) -> Option<String> {
        self.0.login.clone()
    }
}

/// A repository or folder as it was when opened. Open it again to see changes.
#[derive(uniffi::Object)]
pub struct Repository {
    snap: Snapshot,
    access: Arc<GitHubAccess>,
}

#[uniffi::export]
impl Repository {
    /// `target` is owner/repo, a GitHub URL or a folder path.
    #[uniffi::constructor]
    pub fn open(target: String, access: Arc<GitHubAccess>) -> Result<Self> {
        let snap = crate::read(&Target::parse(&target)?, &access.0)?;
        Ok(Repository { snap, access })
    }

    /// Without an archetype id, the kind of repository is detected. Fast enough for the UI thread.
    #[uniffi::method(default(archetype = None))]
    pub fn critique(&self, archetype: Option<String>) -> Result<Critique> {
        Ok(crate::critique(&self.snap, archetype.as_deref())?)
    }

    pub fn fixes(&self, critique: &Critique) -> Vec<Fix> {
        crate::plan(&self.snap, critique)
    }

    /// The files as they would be after these fixes. Changes nothing.
    pub fn preview(&self, fixes: Vec<Fix>) -> Result<Vec<FileEdit>> {
        Ok(crate::combine(&self.snap, &fixes.iter().collect::<Vec<_>>())?)
    }

    pub fn is_folder(&self) -> bool {
        matches!(self.snap.target, Target::Local { .. })
    }

    pub fn can_send_files(&self) -> bool {
        self.snap.can_send_files()
    }

    /// Opens one pull request, or writes to the folder. Show the preview and ask first.
    pub fn apply_files(&self, fixes: Vec<Fix>) -> Result<Applied> {
        Ok(crate::apply_files(&self.snap, &self.access.0, &fixes.iter().collect::<Vec<_>>())?)
    }

    /// Changes one setting on GitHub. Show the current and new value and ask first.
    pub fn apply_setting(&self, setting: SettingFix, value: String) -> Result<()> {
        Ok(crate::apply_setting(&self.snap, &self.access.0, &setting, &value)?)
    }
}

/// The accounts `gh` is signed in to. Desktop only.
#[uniffi::export]
pub fn gh_accounts() -> Result<Vec<Account>> {
    Ok(crate::accounts()?)
}

#[uniffi::export]
pub fn pillars() -> Vec<Pillar> {
    crate::knowledge::pillars().to_vec()
}

#[uniffi::export]
pub fn archetypes() -> Vec<Archetype> {
    crate::knowledge::archetypes().to_vec()
}

#[uniffi::export]
pub fn checks() -> Vec<Check> {
    crate::knowledge::checks().to_vec()
}

#[uniffi::export]
pub fn free_tier() -> Vec<Capability> {
    crate::knowledge::matrix().to_vec()
}

#[uniffi::export]
pub fn patterns() -> Vec<Pattern> {
    crate::knowledge::patterns().to_vec()
}

#[uniffi::export]
pub fn effort_label(effort: Effort) -> String {
    effort.label().into()
}

#[uniffi::export]
pub fn scope_label(scope: Scope) -> String {
    scope.label().into()
}
