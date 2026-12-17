// SPDX-License-Identifier: Apache-2.0
//! Opens files for tidy-3dfigure, which opens none itself: a folder with an unpacked parts library
//! (`parts/`, `p/`, `models/`), and the loop that gives a model every file it wants.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use tidy_3dfigure::{library_name, GatheredModel, Gathering, Limits, Stop};

/// The folders a name is looked for in, in this order.
const FOLDERS: [&str; 3] = ["parts", "p", "models"];

#[derive(Debug)]
#[non_exhaustive]
pub enum LibraryError {
    /// The name leads out of the library, or is empty.
    NameRefused {
        name: String,
    },
    /// No such file. For the smaller parts of a model this is not an error but a diagnostic.
    NotFound {
        name: String,
    },
    /// The file is there and cannot be read.
    Unreadable {
        path: PathBuf,
        reason: io::Error,
    },
    Stopped(Stop),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameRefused { name } => write!(f, "{name:?} is not a name in a parts library"),
            Self::NotFound { name } => write!(f, "{name} is not in the parts library"),
            Self::Unreadable { path, reason } => write!(f, "read {}: {reason}", path.display()),
            Self::Stopped(stop) => stop.fmt(f),
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<Stop> for LibraryError {
    fn from(stop: Stop) -> Self {
        Self::Stopped(stop)
    }
}

/// An unpacked parts library. Nothing is read before it is asked for.
#[derive(Debug, Clone)]
pub struct PartsFolder {
    root: PathBuf,
    limits: Limits,
}

impl PartsFolder {
    /// `root` is the folder that holds `parts/` and `p/`.
    pub fn new(root: impl Into<PathBuf>, limits: Limits) -> Self {
        Self {
            root: root.into(),
            limits,
        }
    }

    /// The bytes of a file by its library name, in any spelling. `None`: there is no such file.
    pub fn bytes_of(&self, name: &str) -> Result<Option<Vec<u8>>, LibraryError> {
        let name =
            library_name(name).map_err(|_| LibraryError::NameRefused { name: name.into() })?;
        for folder in FOLDERS {
            let path = self.root.join(folder).join(&name);
            match self.read(&path) {
                Ok(bytes) => return Ok(Some(bytes)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(reason) => return Err(LibraryError::Unreadable { path, reason }),
            }
        }
        Ok(None)
    }

    /// One byte over the limit is enough for the engine to refuse it.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let most = self.limits.bytes_per_file as u64 + 1;
        File::open(path)?.take(most).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// A model that is itself in the library, such as `3001.dat`.
    pub fn model(&self, name: &str) -> Result<GatheredModel, LibraryError> {
        let bytes = self.bytes_of(name)?;
        let bytes = bytes.ok_or_else(|| LibraryError::NotFound { name: name.into() })?;
        let name =
            library_name(name).map_err(|_| LibraryError::NameRefused { name: name.into() })?;
        self.model_from(&name, &bytes)
    }

    /// A model from anywhere; its smaller parts come from the library.
    pub fn model_from(&self, name: &str, bytes: &[u8]) -> Result<GatheredModel, LibraryError> {
        let mut gathering = Gathering::start(name, bytes, self.limits)?;
        while let Some(wanted) = gathering.wanted() {
            let found = self.bytes_of(&wanted)?;
            gathering.give(&wanted, found.as_deref())?;
        }
        Ok(gathering.finish()?)
    }
}
