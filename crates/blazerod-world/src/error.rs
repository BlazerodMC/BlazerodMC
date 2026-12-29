//! Errors of the crate.

use std::fmt;
use std::io;
use std::path::PathBuf;

/// World read error. Only invalid content ([`Error::Corrupt`]) and a missing file ([`Error::Io`] of
/// kind `NotFound`) allow the fallback (backup copy, regeneration); any other error propagates
/// without modifying anything.
///
/// There is deliberately no conversion to `io::Error`: the caller must distinguish the cases.
#[derive(Debug)]
pub enum Error {
    /// What is on disk, or received from the network, is unreadable. Vanilla logs and treats such a
    /// chunk as absent; the caller can do the same.
    Corrupt(String),
    /// The system refused the operation: do not regenerate or overwrite anything.
    Io(io::Error),
    /// File from another version, or file or chunk too large to be read. It is left intact: only an
    /// explicit write call from the caller can replace it.
    Unsupported(String),
    /// `session.lock` is held: the world is already open.
    Locked(PathBuf),
    /// Dimension or data identifier that is not one.
    InvalidId(String),
}

impl Error {
    /// The file does not exist.
    pub(crate) fn is_absent(&self) -> bool {
        matches!(self, Self::Io(error) if error.kind() == io::ErrorKind::NotFound)
    }

    /// `Ok` if the fallback is allowed, otherwise the error to propagate.
    pub(crate) fn recoverable(self) -> Result<Self, Self> {
        if matches!(self, Self::Corrupt(_)) || self.is_absent() {
            Ok(self)
        } else {
            Err(self)
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Corrupt(message) => write!(f, "corrupt data: {message}"),
            Self::Io(error) => write!(f, "I/O error: {error}"),
            Self::Unsupported(message) => f.write_str(message),
            Self::Locked(path) => write!(f, "{}: world already open", path.display()),
            Self::InvalidId(id) => write!(f, "invalid identifier: {id}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
