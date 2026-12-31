#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    Io(std::io::Error),
    Doc(charted_doc::DocError),
    NotFound(String),
    /// A file name that could escape the scan folder or is otherwise unsafe.
    BadName(String),
    /// The database was written by a newer Charted.
    FutureSchema(i64),
    Random(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Db(e) => write!(f, "library database error: {e}"),
            Error::Io(e) => write!(f, "file error: {e}"),
            Error::Doc(e) => write!(f, "{e}"),
            Error::NotFound(id) => write!(f, "no scan with id {id}"),
            Error::BadName(n) => write!(f, "unsafe file name: {n:?}"),
            Error::FutureSchema(v) => {
                write!(f, "library database version {v} is newer than this app")
            }
            Error::Random(e) => write!(f, "could not get random bytes: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
impl From<charted_doc::DocError> for Error {
    fn from(e: charted_doc::DocError) -> Self {
        Error::Doc(e)
    }
}
