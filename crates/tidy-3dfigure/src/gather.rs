// SPDX-License-Identifier: Apache-2.0
//! All the files that one model is made of.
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
//! let model = g.finish()?;
//! assert_eq!(model.files.len(), 2);
//! # Ok::<(), tidy_3dfigure::Stop>(())
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::{Diagnostic, PartShape, Piece, Problem};

/// The most that one model may hold. The official library has at most 12 levels, and its largest
/// file has 1.9 million bytes and 28,499 lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub bytes_per_file: usize,
    pub lines_per_file: usize,
    /// Different names, found or not: a list of made-up names must end too.
    pub files: usize,
    /// A model that uses no smaller part has one level.
    pub levels: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            bytes_per_file: 8 << 20,
            lines_per_file: 200_000,
            files: 20_000,
            levels: 32,
        }
    }
}

/// Over a limit. There is no model then: half of one would look like a whole one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Stop {
    FileTooLarge { name: String },
    FileTooLong { name: String },
    TooManyFiles { limit: usize },
    TooManyLevels { name: String, limit: usize },
}

impl Stop {
    /// Every code this type can give; `outcomes.toml` lists them beside [`Problem::ALL_CODES`].
    pub const ALL_CODES: &'static [&'static str] = &[
        "tidy.3dfigure/file.too_large",
        "tidy.3dfigure/file.too_long",
        "tidy.3dfigure/model.too_many_files",
        "tidy.3dfigure/model.too_many_levels",
    ];

    pub fn outcome_code(&self) -> &'static str {
        match self {
            Self::FileTooLarge { .. } => Self::ALL_CODES[0],
            Self::FileTooLong { .. } => Self::ALL_CODES[1],
            Self::TooManyFiles { .. } => Self::ALL_CODES[2],
            Self::TooManyLevels { .. } => Self::ALL_CODES[3],
        }
    }
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FileTooLarge { name } => write!(f, "{name} has too many bytes")?,
            Self::FileTooLong { name } => write!(f, "{name} has too many lines")?,
            Self::TooManyFiles { limit } => write!(f, "the model has more than {limit} files")?,
            Self::TooManyLevels { name, limit } => {
                write!(f, "{name} is more than {limit} levels down")?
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

/// A model with everything it is made of. Every smaller part that a piece names is in `files`, and
/// no file is made of itself, so following the names always ends.
#[derive(Debug, Clone, PartialEq)]
pub struct GatheredModel {
    /// The file it starts from.
    pub top: String,
    /// The pieces of each file, with their line numbers.
    pub files: BTreeMap<String, Vec<(usize, Piece)>>,
    /// By file, then by line. A piece with a problem was left out.
    pub diagnostics: Vec<FileDiagnostic>,
}

#[derive(Debug, Clone)]
pub struct Gathering {
    top: String,
    limits: Limits,
    /// `None`: the caller has no such file.
    files: BTreeMap<String, Option<PartShape>>,
    wanted: BTreeSet<String>,
}

impl Gathering {
    /// `top` is only a name for the file the model starts from; its bytes are given here.
    pub fn start(top: &str, bytes: &[u8], limits: Limits) -> Result<Self, Stop> {
        let mut gathering = Self {
            top: top.to_string(),
            limits,
            files: BTreeMap::new(),
            wanted: BTreeSet::new(),
        };
        gathering.give(top, Some(bytes))?;
        Ok(gathering)
    }

    /// The next file to give, in the order of the alphabet. None: it has them all.
    pub fn wanted(&self) -> Option<String> {
        self.wanted.first().cloned()
    }

    /// The bytes of a wanted file, or `None` when there is no such file. The first answer for a
    /// name counts.
    pub fn give(&mut self, name: &str, bytes: Option<&[u8]>) -> Result<(), Stop> {
        self.wanted.remove(name);
        if self.files.contains_key(name) {
            return Ok(());
        }
        if self.files.len() == self.limits.files {
            let limit = self.limits.files;
            return Err(Stop::TooManyFiles { limit });
        }
        let shape = bytes.map(|b| self.read(name, b)).transpose()?;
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

    fn read(&self, name: &str, bytes: &[u8]) -> Result<PartShape, Stop> {
        let name = || name.to_string();
        if bytes.len() > self.limits.bytes_per_file {
            return Err(Stop::FileTooLarge { name: name() });
        }
        if bytes.split_inclusive(|b| *b == b'\n').count() > self.limits.lines_per_file {
            return Err(Stop::FileTooLong { name: name() });
        }
        Ok(PartShape::read(bytes))
    }

    /// The model. A file that is still wanted counts as one the caller does not have.
    pub fn finish(mut self) -> Result<GatheredModel, Stop> {
        let mut walk = Walk {
            limit: self.limits.levels,
            files: &self.files,
            open: Vec::new(),
            levels: BTreeMap::new(),
            left_out: BTreeMap::new(),
        };
        walk.levels_of(&self.top)?;
        let left_out = walk.left_out;
        let mut model = GatheredModel {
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
            model
                .diagnostics
                .extend(shape.diagnostics.into_iter().map(named));
            model.files.insert(file, shape.pieces);
        }
        Ok(model)
    }
}

/// Goes through the files from the top, each once.
struct Walk<'a> {
    limit: usize,
    files: &'a BTreeMap<String, Option<PartShape>>,
    /// From the top to the file being walked. Never longer than `limit`.
    open: Vec<&'a str>,
    /// How many levels each finished file has.
    levels: BTreeMap<&'a str, usize>,
    /// The pieces to leave out, by file and line.
    left_out: BTreeMap<(String, usize), Problem>,
}

impl<'a> Walk<'a> {
    fn levels_of(&mut self, name: &'a str) -> Result<usize, Stop> {
        let above = self.open.len();
        let too_many = || Stop::TooManyLevels {
            name: name.to_string(),
            limit: self.limit,
        };
        if let Some(&known) = self.levels.get(name) {
            return if above + known > self.limit {
                Err(too_many())
            } else {
                Ok(known)
            };
        }
        if above == self.limit {
            return Err(too_many());
        }
        self.open.push(name);
        let mut below = 0;
        let files = self.files;
        let shape = files.get(name).and_then(Option::as_ref);
        for (line, piece) in shape.iter().flat_map(|s| &s.pieces) {
            let Piece::Smaller { name: part, .. } = piece else {
                continue;
            };
            let problem = if self.open.contains(&part.as_str()) {
                Problem::FileInItself
            } else if files.get(part).is_none_or(Option::is_none) {
                Problem::FileMissing
            } else {
                below = below.max(self.levels_of(part)?);
                continue;
            };
            self.left_out.insert((name.to_string(), *line), problem);
        }
        self.open.pop();
        self.levels.insert(name, 1 + below);
        Ok(1 + below)
    }
}
