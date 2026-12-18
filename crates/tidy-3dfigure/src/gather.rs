// SPDX-License-Identifier: Apache-2.0
//! All the files that one figure, or one part of it, is made of.
//!
//! The smaller parts a file needs are known only once it is read. This opens nothing itself: it
//! says which files it wants, the caller gives their bytes, and so on until it wants no more.
//!
//! ```
//! use tidy_3dfigure::{Gathering, Limits};
//! let cup = b"1 16 0 0 0 1 0 0 0 1 0 0 0 1 Handle.dat";
//! let mut g = Gathering::start("cup.ldr", cup, Limits::default())?;
//! while let Some(name) = g.wanted() {
//!     assert_eq!(name, "handle.dat");
//!     g.give(&name, Some(b"3 16 0 0 0 1 0 0 0 1 0"))?;
//! }
//! let cup = g.finish()?;
//! assert_eq!(cup.files.len(), 2);
//! # Ok::<(), tidy_3dfigure::Stop>(())
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::{library_name, Diagnostic, PartShape, Piece, Problem};

/// The most that one [`Gathering`] may hold. In the official library a part has at most 12 levels
/// and 1.9 million bytes in all, and the longest file has 28,499 lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub bytes_per_file: usize,
    /// Of all files together. What is kept in memory can be several times as much.
    pub bytes_in_all: usize,
    pub lines_per_file: usize,
    /// Different names, found or not: a list of made-up names must end too.
    pub files: usize,
    /// A part that uses no smaller part has one level.
    pub levels: usize,
    /// Pieces put in place by [`crate::Flat::read`], counted each time their file is used.
    pub pieces_placed: usize,
}

/// The official library's largest part (`t1031.dat`) places 321,957 pieces.
const PIECES_PLACED: usize = 10_000_000;

impl Default for Limits {
    fn default() -> Self {
        Self {
            bytes_per_file: 8 << 20,
            bytes_in_all: 64 << 20,
            lines_per_file: 200_000,
            files: 20_000,
            levels: 32,
            pieces_placed: PIECES_PLACED,
        }
    }
}

/// Why the gathering stopped. There is no result then: half a figure would look like a whole one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Stop {
    FileTooLarge {
        name: String,
    },
    FileTooLong {
        name: String,
    },
    /// All files together, up to and with this one.
    TooManyBytes {
        name: String,
        limit: usize,
    },
    TooManyFiles {
        limit: usize,
    },
    TooManyLevels {
        name: String,
        limit: usize,
    },
    /// A mistake in the calling program: it gave a file that [`Gathering::wanted`] did not name.
    NotWanted {
        name: String,
    },
    /// [`crate::Flat::read`] put more pieces in place than [`Limits::pieces_placed`].
    TooManyPieces {
        limit: usize,
    },
}

impl Stop {
    /// Every code this type can give; `outcomes.toml` lists them beside [`Problem::ALL_CODES`].
    pub const ALL_CODES: &'static [&'static str] = &[
        "tidy.3dfigure/file.too_large",
        "tidy.3dfigure/file.too_long",
        "tidy.3dfigure/file.too_many_bytes",
        "tidy.3dfigure/file.too_many",
        "tidy.3dfigure/file.too_deep",
        "tidy.3dfigure/file.not_wanted",
        "tidy.3dfigure/figure.too_many_pieces",
    ];

    pub fn outcome_code(&self) -> &'static str {
        match self {
            Self::FileTooLarge { .. } => Self::ALL_CODES[0],
            Self::FileTooLong { .. } => Self::ALL_CODES[1],
            Self::TooManyBytes { .. } => Self::ALL_CODES[2],
            Self::TooManyFiles { .. } => Self::ALL_CODES[3],
            Self::TooManyLevels { .. } => Self::ALL_CODES[4],
            Self::NotWanted { .. } => Self::ALL_CODES[5],
            Self::TooManyPieces { .. } => Self::ALL_CODES[6],
        }
    }
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FileTooLarge { name } => write!(f, "{name} has too many bytes")?,
            Self::FileTooLong { name } => write!(f, "{name} has too many lines")?,
            Self::TooManyBytes { name, limit } => {
                write!(f, "with {name} the files have more than {limit} bytes")?
            }
            Self::TooManyFiles { limit } => write!(f, "there are more than {limit} files")?,
            Self::TooManyLevels { name, limit } => {
                write!(f, "{name} is more than {limit} levels down")?
            }
            Self::NotWanted { name } => write!(f, "{name} was given but is not wanted")?,
            Self::TooManyPieces { limit } => {
                write!(f, "the figure has more than {limit} pieces in place")?
            }
        }
        write!(f, " ({})", self.outcome_code())
    }
}

impl std::error::Error for Stop {}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileDiagnostic {
    pub file: String,
    pub diagnostic: Diagnostic,
}

/// A figure or part with everything it is made of. Every smaller part that a piece names is in `files`, and
/// no file is made of itself, so following the names always ends.
#[derive(Debug, Clone, PartialEq)]
pub struct GatheredParts {
    /// The file it starts from.
    pub top: String,
    /// Each file, with its pieces and their line numbers. Its diagnostics are in `diagnostics`.
    pub files: BTreeMap<String, PartShape>,
    /// By file, then by line. A piece with a problem was left out.
    pub diagnostics: Vec<FileDiagnostic>,
}

#[derive(Debug, Clone)]
pub struct Gathering {
    top: String,
    limits: Limits,
    /// `None`: the caller has no such file.
    files: BTreeMap<String, Option<PartShape>>,
    bytes: usize,
    wanted: BTreeSet<String>,
}

impl Gathering {
    /// `top` names the file to start from; its bytes are given here. The name need not be one from
    /// a library, but if it could be, it is kept in the library's spelling.
    pub fn start(top: &str, bytes: &[u8], limits: Limits) -> Result<Self, Stop> {
        let top = library_name(top).unwrap_or_else(|_| top.to_string());
        let mut gathering = Self {
            top: top.clone(),
            limits,
            files: BTreeMap::new(),
            bytes: 0,
            wanted: BTreeSet::new(),
        };
        gathering.add(&top, Some(bytes))?;
        Ok(gathering)
    }

    /// The next file to give, in the order of the alphabet. None: it has them all.
    pub fn wanted(&self) -> Option<String> {
        self.wanted.first().cloned()
    }

    /// The bytes of a wanted file, or `None` when there is no such file. The name must be one that
    /// [`Self::wanted`] gave, in that spelling.
    pub fn give(&mut self, name: &str, bytes: Option<&[u8]>) -> Result<(), Stop> {
        if !self.wanted.contains(name) {
            let name = name.to_string();
            return Err(Stop::NotWanted { name });
        }
        self.add(name, bytes)
    }

    fn add(&mut self, name: &str, bytes: Option<&[u8]>) -> Result<(), Stop> {
        if self.files.len() == self.limits.files {
            let limit = self.limits.files;
            return Err(Stop::TooManyFiles { limit });
        }
        let shape = bytes.map(|b| self.read(name, b)).transpose()?;
        self.wanted.remove(name);
        for (_, piece) in shape.iter().flat_map(|s| &s.pieces) {
            if let Piece::Smaller { name: part, .. } = piece {
                if part != name && !self.files.contains_key(part) {
                    self.wanted.insert(part.clone());
                }
            }
        }
        self.files.insert(name.to_string(), shape);
        Ok(())
    }

    fn read(&mut self, name: &str, bytes: &[u8]) -> Result<PartShape, Stop> {
        let name = || name.to_string();
        if bytes.len() > self.limits.bytes_per_file {
            return Err(Stop::FileTooLarge { name: name() });
        }
        if bytes.split_inclusive(|b| *b == b'\n').count() > self.limits.lines_per_file {
            return Err(Stop::FileTooLong { name: name() });
        }
        let limit = self.limits.bytes_in_all;
        if bytes.len() > limit - self.bytes {
            return Err(Stop::TooManyBytes {
                name: name(),
                limit,
            });
        }
        self.bytes += bytes.len();
        Ok(PartShape::read(bytes))
    }

    /// The result. A file that is still wanted counts as one the caller does not have.
    pub fn finish(mut self) -> Result<GatheredParts, Stop> {
        let mut walk = Walk {
            limit: self.limits.levels,
            files: &self.files,
            open: Vec::new(),
            levels: BTreeMap::new(),
            left_out: BTreeMap::new(),
        };
        walk.all_from(&self.top)?;
        let left_out = walk.left_out;
        let mut gathered = GatheredParts {
            top: std::mem::take(&mut self.top),
            files: BTreeMap::new(),
            diagnostics: Vec::new(),
        };
        for (file, shape) in self.files {
            let Some(mut shape) = shape else { continue };
            shape.pieces.retain(|(line, _)| {
                let problem = left_out.get(&(file.clone(), *line)).copied();
                shape.diagnostics.extend(problem.map(|problem| Diagnostic {
                    line: *line,
                    problem,
                }));
                problem.is_none()
            });
            shape.diagnostics.sort();
            let named = |diagnostic| FileDiagnostic {
                file: file.clone(),
                diagnostic,
            };
            let named = std::mem::take(&mut shape.diagnostics)
                .into_iter()
                .map(named);
            gathered.diagnostics.extend(named);
            gathered.files.insert(file, shape);
        }
        Ok(gathered)
    }
}

/// A file being walked.
struct OpenFile<'a> {
    name: &'a str,
    /// The pieces not looked at yet.
    rest: std::slice::Iter<'a, (usize, Piece)>,
    /// The most levels found under it so far.
    below: usize,
}

/// Goes through the files from the top, each once. It keeps its own list of open files, so that a
/// high limit on levels cannot use up the program's stack.
struct Walk<'a> {
    limit: usize,
    files: &'a BTreeMap<String, Option<PartShape>>,
    /// From the top to the file being walked. Never longer than `limit`.
    open: Vec<OpenFile<'a>>,
    /// How many levels each finished file has. `None`: it is still open.
    levels: BTreeMap<&'a str, Option<usize>>,
    /// The pieces to leave out, by file and line.
    left_out: BTreeMap<(String, usize), Problem>,
}

impl<'a> Walk<'a> {
    fn all_from(&mut self, top: &'a str) -> Result<(), Stop> {
        let files = self.files;
        let shape_of = |name: &str| files.get(name).and_then(Option::as_ref);
        if let Some(shape) = shape_of(top) {
            self.go_into(top, shape)?;
        }
        while let Some(step) = self.open.last_mut() {
            let Some((line, piece)) = step.rest.next() else {
                let (name, levels) = (step.name, 1 + step.below);
                self.levels.insert(name, Some(levels));
                self.open.pop();
                if let Some(above) = self.open.last_mut() {
                    above.below = above.below.max(levels);
                }
                continue;
            };
            let Piece::Smaller { name: part, .. } = piece else {
                continue;
            };
            let problem = match (self.levels.get(part.as_str()), shape_of(part)) {
                (Some(None), _) => Problem::FileInItself,
                (Some(Some(levels)), _) => {
                    step.below = step.below.max(*levels);
                    if self.open.len() + levels > self.limit {
                        return Err(self.too_many_levels(part));
                    }
                    continue;
                }
                (None, Some(shape)) => {
                    self.go_into(part, shape)?;
                    continue;
                }
                (None, None) => Problem::FileMissing,
            };
            self.left_out
                .insert((step.name.to_string(), *line), problem);
        }
        Ok(())
    }

    fn go_into(&mut self, name: &'a str, shape: &'a PartShape) -> Result<(), Stop> {
        if self.open.len() == self.limit {
            return Err(self.too_many_levels(name));
        }
        self.levels.insert(name, None);
        self.open.push(OpenFile {
            name,
            rest: shape.pieces.iter(),
            below: 0,
        });
        Ok(())
    }

    fn too_many_levels(&self, name: &str) -> Stop {
        Stop::TooManyLevels {
            name: name.to_string(),
            limit: self.limit,
        }
    }
}
