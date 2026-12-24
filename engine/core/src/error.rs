#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("GitHub: {message} (HTTP {status})")]
    GitHub { status: u16, message: String },
    #[error("can't reach GitHub: {0}")]
    Network(String),
    #[error("{0}")]
    Auth(String),
    #[error("{path}: {source}")]
    Io { path: String, source: std::io::Error },
    #[error("unexpected answer from GitHub: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn io(path: &std::path::Path) -> impl FnOnce(std::io::Error) -> Error {
        let path = path.display().to_string();
        move |source| Error::Io { path, source }
    }
}
