//! What Kotlin and Swift see, on top of the plain types in the rest of the crate.
//!
//! Every call that reaches GitHub, a folder or `gh` blocks: call it off the UI thread.

use crate::{Account, Applied, Archetype, Capability, Check, Critique, DiffLine, Effort, Error, FileEdit, Fix, Pattern, Pillar, Scope, SettingFix, Snapshot, Target, Weights};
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

    /// An account from `accounts`. Desktop only.
    #[uniffi::constructor]
    pub fn from_account(account: &Account) -> Result<Self> {
        Ok(GitHubAccess(crate::Access::account(&account.id())?))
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

    /// The same for GitHub only, for phones: a folder path is refused before anything is read.
    #[uniffi::constructor]
    pub fn open_on_github(target: String, access: Arc<GitHubAccess>) -> Result<Self> {
        match Target::parse(&target)? {
            Target::GitHub { .. } => Repository::open(target, access),
            Target::Local { .. } => Err(KritError::Other("Type owner/repo or paste a GitHub URL.".into())),
        }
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

/// The accounts `gh` is signed in to, and the browser sign-in in the system keyring. Desktop only.
#[uniffi::export]
pub fn accounts() -> Result<Vec<Account>> {
    Ok(crate::accounts()?)
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum StoreError {
    #[error("{reason}")]
    Failed { reason: String },
}

impl From<uniffi::UnexpectedUniFFICallbackError> for StoreError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        StoreError::Failed { reason: e.reason }
    }
}

/// Keeps one secret text for the browser sign-in. The app implements it with what the system
/// protects: the Android Keystore or the Apple Keychain, never a plain file.
#[uniffi::export(foreign)]
pub trait SecretStore: Send + Sync {
    fn load(&self) -> std::result::Result<Option<String>, StoreError>;
    fn save(&self, secret: String) -> std::result::Result<(), StoreError>;
    fn clear(&self) -> std::result::Result<(), StoreError>;
}

struct Theirs(Arc<dyn SecretStore>);

impl crate::TokenStore for Theirs {
    fn load(&self) -> crate::Result<Option<String>> {
        self.0.load().map_err(|e| Error::Auth(e.to_string()))
    }
    fn save(&self, secret: &str) -> crate::Result<()> {
        self.0.save(secret.into()).map_err(|e| Error::Auth(e.to_string()))
    }
    fn clear(&self) -> crate::Result<()> {
        self.0.clear().map_err(|e| Error::Auth(e.to_string()))
    }
}

/// A sign-in under way: show the code, open the URL, and call `wait` off the UI thread.
#[derive(uniffi::Object)]
pub struct BrowserSignIn(crate::SignIn);

#[uniffi::export]
impl BrowserSignIn {
    #[uniffi::constructor]
    pub fn start() -> Result<Self> {
        Ok(BrowserSignIn(crate::SignIn::start()?))
    }

    pub fn code(&self) -> String {
        self.0.code.clone()
    }

    pub fn url(&self) -> String {
        self.0.url.clone()
    }

    /// Returns once the user is done on GitHub, up to 15 minutes later.
    pub fn wait(&self, store: Arc<dyn SecretStore>) -> Result<GitHubAccess> {
        Ok(GitHubAccess(self.0.wait(Arc::new(Theirs(store)))?))
    }

    /// Makes `wait` stop with an error.
    pub fn cancel(&self) {
        self.0.cancel()
    }
}

/// The sign-in from an earlier run, if there is one. Tokens renew themselves.
#[uniffi::export]
pub fn signed_in(store: Arc<dyn SecretStore>) -> Result<Option<Arc<GitHubAccess>>> {
    Ok(crate::Access::signed_in(Arc::new(Theirs(store)))?.map(|a| Arc::new(GitHubAccess(a))))
}

/// Forgets the sign-in on this device. `revoke_url` is where the user ends it on GitHub.
#[uniffi::export]
pub fn sign_out(store: Arc<dyn SecretStore>) -> Result<()> {
    Ok(crate::sign_out(&Theirs(store))?)
}

/// Where the user picks the repositories a browser sign-in may reach.
#[uniffi::export]
pub fn install_url() -> String {
    crate::INSTALL_URL.into()
}

#[uniffi::export]
pub fn revoke_url() -> String {
    crate::REVOKE_URL.into()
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

/// For showing a preview: the file after the edit, with its new lines marked.
#[uniffi::export]
pub fn diff_lines(edit: &FileEdit) -> Vec<DiffLine> {
    edit.lines()
}

#[uniffi::export]
pub fn effort_label(effort: Effort) -> String {
    effort.label().into()
}

#[uniffi::export]
pub fn scope_label(scope: Scope) -> String {
    scope.label().into()
}
