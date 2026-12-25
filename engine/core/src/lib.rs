//! The gh-krit engine. Every client, the CLI and the MCP server call this crate and only draw
//! what it returns; rules, scoring and wording live here and in `knowledge/`.

#[cfg(feature = "bindings")]
uniffi::setup_scaffolding!();

mod apply;
mod auth;
#[cfg(feature = "bindings")]
mod bindings;
mod checks;
mod error;
mod fixes;
mod github;
pub mod knowledge;
mod local;
mod markdown;
mod model;
mod score;
mod signin;
mod snapshot;
mod workflow;

pub use apply::{Applied, apply_files, apply_setting};
pub use auth::{Access, Account, Source, accounts};
pub use error::{Error, Result};
pub use fixes::{Change, DiffLine, FileEdit, FileFix, Fix, FixKind, SettingFix, SettingKey, combine, plan};
pub use model::*;
pub use score::critique;
pub use signin::{INSTALL_URL, REVOKE_URL, SignIn, SystemStore, TokenStore, sign_out};
pub use snapshot::{Snapshot, Target};

/// Reads the target. Blocking: call it off the UI thread.
pub fn read(target: &Target, access: &Access) -> Result<Snapshot> {
    match target {
        Target::GitHub { owner, name } => github::read(owner, name, access),
        Target::Local { path } => local::read(path),
    }
}
