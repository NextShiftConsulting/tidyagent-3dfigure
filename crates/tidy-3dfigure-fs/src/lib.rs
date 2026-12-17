// SPDX-License-Identifier: Apache-2.0
//! Opens files for tidy-3dfigure, which opens none itself: a folder with an unpacked parts library
//! (`parts/`, `p/`, `models/`), and the loop that gives the engine every file it wants.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use tidy_3dfigure::{library_name, GatheredParts, Gathering, Limits, Problem, Stop};

/// The folders a name is looked for in, in this order.
const FOLDERS: [&str; 3] = ["parts", "p", "models"];

#[derive(Debug)]
#[non_exhaustive]
pub enum LibraryError {
    /// The name leads out of the library, or is empty.
    NameRefused {
        name: String,
    },
    /// No such file. For the smaller parts of a file this is not an error but a diagnostic.
    NotFound {
        name: String,
    },
    /// The library folder is not there, or a file in it cannot be read.
    Unreadable {
        path: PathBuf,
        reason: io::Error,
    },
    /// A link at this path leads out of the library. It was not opened.
    OutsideLibrary {
        path: PathBuf,
    },
    Stopped(Stop),
}

impl LibraryError {
    /// The codes that only this crate gives. They are in the engine's outcome list too.
    pub const OWN_CODES: &'static [&'static str] = &[
        "tidy.3dfigure/file.unreadable",
        "tidy.3dfigure/file.outside_library",
    ];

    pub fn outcome_code(&self) -> &'static str {
        match self {
            Self::NameRefused { .. } => Problem::NameRefused.outcome_code(),
            Self::NotFound { .. } => Problem::FileMissing.outcome_code(),
            Self::Unreadable { .. } => Self::OWN_CODES[0],
            Self::OutsideLibrary { .. } => Self::OWN_CODES[1],
            Self::Stopped(stop) => stop.outcome_code(),
        }
    }
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameRefused { name } => write!(f, "{name:?} is not a name in a parts library")?,
            Self::NotFound { name } => write!(f, "{name} is not in the parts library")?,
            Self::Unreadable { path, reason } => write!(f, "read {}: {reason}", path.display())?,
            Self::OutsideLibrary { path } => {
                write!(f, "{} is a link out of the library", path.display())?
            }
            // It says its own code.
            Self::Stopped(stop) => return stop.fmt(f),
        }
        write!(f, " ({})", self.outcome_code())
    }
}

impl std::error::Error for LibraryError {}

impl From<Stop> for LibraryError {
    fn from(stop: Stop) -> Self {
        Self::Stopped(stop)
    }
}

/// An unpacked parts library. Nothing is read before it is asked for.
///
/// The folder must not change while it is read. A file is checked and then opened, so someone who
/// can swap it for a link in between could lead the reading out of the library.
///
/// File names in the folder must be in small letters, as in the official library. On Linux another
/// spelling is not found, and so is reported as missing.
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
    /// A folder, or anything else that is not a plain file, is not one.
    pub fn bytes_of(&self, name: &str) -> Result<Option<Vec<u8>>, LibraryError> {
        let name = known_name(name)?;
        let unreadable = |path: &Path, reason| LibraryError::Unreadable {
            path: path.into(),
            reason,
        };
        let root = self.root.canonicalize();
        let root = root.map_err(|e| unreadable(&self.root, e))?;
        for folder in FOLDERS {
            let path = root.join(folder).join(&name);
            // Links are followed first: whoever made the library must not choose what else is
            // read on this computer. (A hard link can't be told from a file.)
            let real = match path.canonicalize() {
                Ok(real) => real,
                Err(e) if not_there(&e) => continue,
                Err(e) => return Err(unreadable(&path, e)),
            };
            if !real.starts_with(&root) {
                return Err(LibraryError::OutsideLibrary { path });
            }
            if real.metadata().map_err(|e| unreadable(&path, e))?.is_file() {
                let bytes = self.read(&real).map_err(|e| unreadable(&path, e))?;
                return Ok(Some(bytes));
            }
        }
        Ok(None)
    }

    /// One byte over the limit is enough for the engine to refuse it.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let most = (self.limits.bytes_per_file as u64).saturating_add(1);
        File::open(path)?.take(most).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Every file that a file of the library, such as `cup.dat`, is made of.
    pub fn gather(&self, name: &str) -> Result<GatheredParts, LibraryError> {
        let name = known_name(name)?;
        match self.bytes_of(&name)? {
            Some(bytes) => self.gather_from(&name, &bytes),
            None => Err(LibraryError::NotFound { name }),
        }
    }

    /// The same for a file from anywhere; its smaller parts come from the library.
    pub fn gather_from(&self, name: &str, bytes: &[u8]) -> Result<GatheredParts, LibraryError> {
        let mut gathering = Gathering::start(name, bytes, self.limits)?;
        while let Some(wanted) = gathering.wanted() {
            let found = self.bytes_of(&wanted)?;
            gathering.give(&wanted, found.as_deref())?;
        }
        Ok(gathering.finish()?)
    }
}

fn known_name(name: &str) -> Result<String, LibraryError> {
    library_name(name).map_err(|_| LibraryError::NameRefused { name: name.into() })
}

/// Also when a step on the way is a file and not a folder, or the name is longer than the system
/// allows: no file has such a name.
fn not_there(e: &io::Error) -> bool {
    use io::ErrorKind::{InvalidFilename, NotADirectory, NotFound};
    matches!(e.kind(), NotFound | NotADirectory | InvalidFilename)
}
