use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{context}: {source}")]
    Io {
        context: String,
        source: std::io::Error,
    },
    #[error("{0} is not an AppImage")]
    NotAnAppImage(PathBuf),
    #[error("{0} is a type-1 AppImage; only type 2 is supported")]
    UnsupportedAppImageType(PathBuf),
    #[error("{0} could not be read as an ELF file: {1}")]
    InvalidElf(PathBuf, &'static str),
    #[error("extracting from {path} failed: {message}")]
    Extraction { path: PathBuf, message: String },
    #[error("{0}")]
    InvalidDesktopFile(String),
    #[error("{0} is already installed")]
    AlreadyInstalled(String),
    #[error("{0} already exists and was not created by AIM")]
    PathTaken(PathBuf),
    #[error("no app with id {0} is installed")]
    UnknownApp(String),
    #[error("{0} has no update source")]
    NoUpdateSource(String),
    #[error("{0} is not a configuration folder of this app")]
    NotAConfigFolder(PathBuf),
    #[error("invalid update source: {0}")]
    InvalidUpdateSource(String),
    #[error("request to {url} failed: {message}")]
    Http { url: String, message: String },
    #[error("{0}")]
    NoMatchingAsset(String),
    #[error("checksum mismatch for {name}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        name: String,
        expected: String,
        actual: String,
    },
    #[error("{what} is not valid JSON: {source}")]
    InvalidJson {
        what: String,
        source: serde_json::Error,
    },
    #[error("the HOME environment variable is not set")]
    NoHome,
    #[error("unknown command {0}")]
    UnknownCommand(String),
    #[error("invalid arguments for {command}: {source}")]
    InvalidArguments {
        command: String,
        source: serde_json::Error,
    },
    #[error("could not serialize the response: {0}")]
    Serialize(serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// For `map_err`: wraps an I/O error with what was being done.
    pub(crate) fn io(context: impl Into<String>) -> impl FnOnce(std::io::Error) -> Error {
        let context = context.into();
        move |source| Error::Io { context, source }
    }
}
