use std::fmt;

/// Anything that can go wrong in the core.
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Index(rusqlite::Error),
    /// The free text of a regex-mode query is not a valid pattern.
    InvalidRegex(String),
    /// A semantic-mode query, while no Semantic model is installed.
    SemanticOff,
    /// The Semantic model can't be installed, loaded or run.
    Semantic(String),
}

/// What a semantic search says while no Semantic model is installed (the enable hint).
pub const SEMANTIC_OFF: &str = "semantic search is off · enable with aigrep index --semantic";

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Index(e) => write!(f, "index: {e}"),
            Error::InvalidRegex(e) => write!(f, "invalid regex: {e}"),
            Error::SemanticOff => f.write_str(SEMANTIC_OFF),
            Error::Semantic(e) => write!(f, "semantic model: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Index(e)
    }
}
