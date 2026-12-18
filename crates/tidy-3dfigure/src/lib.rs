// SPDX-License-Identifier: Apache-2.0
//! tidy-3dfigure: read the part files that 3D figures are built from, with **no dependencies**.
//!
//! It reads, in the LDraw file format, a part file's header ([`PartLabel`]), a list of colours
//! ([`ColourTable`]), and the shape of a part ([`PartShape`]) with all the files it is made of
//! ([`Gathering`]). General-purpose: it knows nothing of any one app, catalogue or kind
//! of figure. Bytes in, values out; it opens no files.
//!
//! Nothing is skipped in silence: what could not be read is in the `diagnostics` of each result,
//! and every code is in `outcomes.toml`.

use std::borrow::Cow;

mod colour;
mod flat;
mod gather;
mod shape;

pub use colour::{Colour, ColourRef, ColourTable, Rgb, SurfaceLook};
pub use flat::{Flat, FlatTriangle, PlacedPart};
pub use gather::{FileDiagnostic, GatheredParts, Gathering, Limits, Stop};
pub use shape::{library_name, CornerOrder, FacingRule, PartShape, Piece, Placing, Point};

/// The text of `outcomes.toml`: every code of this crate and of tidy-3dfigure-fs, with plain words
/// and what to do next. For programs that show or check such lists.
pub const OUTCOMES_TOML: &str = include_str!("../outcomes.toml");

/// What went wrong on a line. Reading went on after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Problem {
    /// The line is not UTF-8 text; the bytes that are not were replaced.
    NotUtf8,
    /// The line is of no kind LDraw has (0 to 5), or a `!COLOUR` line does not follow its rules
    /// or defines a number again. It was left out.
    LineUnparsed,
    /// The colour number is not in the table.
    ColourUnknown,
    /// The file that the line names was not found, so the line was left out.
    FileMissing,
    /// The line would put a file inside itself, straight or through others. It was left out.
    FileInItself,
    /// The line names a file outside the library. It was left out.
    NameRefused,
    /// Another file starts on this line. Its pieces are read as if they were the first file's.
    ManyInOne,
    /// `0 BFC INVERTNEXT` is not followed by a part line, so it changes nothing.
    InvertNextUnused,
    /// A part is placed with a turn that squashes it flat, so its outside can't be known. Its
    /// triangles are kept, as seen from both sides.
    MatrixSingular,
    /// The file does not say which side of its triangles is outside, so they are seen from both
    /// sides. Said once for each file.
    BfcUncertified,
    /// Edges are not drawn. Said once for each file, at its first edge.
    EdgeDropped,
}

impl Problem {
    /// Every code this type can give; `outcomes.toml` lists them.
    pub const ALL_CODES: &'static [&'static str] = &[
        "tidy.3dfigure/header.not_utf8",
        "tidy.3dfigure/line.unparsed",
        "tidy.3dfigure/colour.unknown",
        "tidy.3dfigure/file.missing",
        "tidy.3dfigure/file.in_itself",
        "tidy.3dfigure/file.name_refused",
        "tidy.3dfigure/file.many_in_one",
        "tidy.3dfigure/bfc.invertnext_unused",
        "tidy.3dfigure/matrix.singular",
        "tidy.3dfigure/bfc.uncertified",
        "tidy.3dfigure/line.edge_dropped",
    ];

    pub fn outcome_code(self) -> &'static str {
        match self {
            Self::NotUtf8 => Self::ALL_CODES[0],
            Self::LineUnparsed => Self::ALL_CODES[1],
            Self::ColourUnknown => Self::ALL_CODES[2],
            Self::FileMissing => Self::ALL_CODES[3],
            Self::FileInItself => Self::ALL_CODES[4],
            Self::NameRefused => Self::ALL_CODES[5],
            Self::ManyInOne => Self::ALL_CODES[6],
            Self::InvertNextUnused => Self::ALL_CODES[7],
            Self::MatrixSingular => Self::ALL_CODES[8],
            Self::BfcUncertified => Self::ALL_CODES[9],
            Self::EdgeDropped => Self::ALL_CODES[10],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Diagnostic {
    /// Counted from 1, empty lines included.
    pub line: usize,
    pub problem: Problem,
}

struct NumberedLine<'a> {
    number: usize,
    /// May still have spaces and a CR around it. Bytes that are not UTF-8 were replaced.
    text: Cow<'a, str>,
    not_utf8: bool,
}

fn numbered_lines(bytes: &[u8]) -> impl Iterator<Item = NumberedLine<'_>> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    bytes
        .split(|b| *b == b'\n')
        .enumerate()
        .map(|(i, line)| NumberedLine {
            number: i + 1,
            text: String::from_utf8_lossy(line),
            not_utf8: std::str::from_utf8(line).is_err(),
        })
}

/// What a part file says about itself, before its first line of geometry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartLabel {
    /// The first line, without its leading `0`.
    pub description: String,
    /// Every keyword of every `!KEYWORDS` line, in order.
    pub keywords: Vec<String>,
    /// In line order. A problem is not a failure: the caller decides.
    pub diagnostics: Vec<Diagnostic>,
}

impl PartLabel {
    pub fn read(bytes: &[u8]) -> Self {
        let mut label = Self::default();
        for line in numbered_lines(bytes) {
            let text = line.text.trim();
            let (kind, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
            // A reference to another file, a line, a triangle, a quad, an optional line.
            if ["1", "2", "3", "4", "5"].contains(&kind) {
                break;
            }
            let mut report = |problem| {
                label.diagnostics.push(Diagnostic {
                    line: line.number,
                    problem,
                })
            };
            if line.not_utf8 {
                report(Problem::NotUtf8);
            }
            match kind {
                "0" => {}
                "" => continue,
                _ => {
                    report(Problem::LineUnparsed);
                    continue;
                }
            }
            let rest = rest.trim();
            if line.number == 1 {
                label.description = rest.into();
            } else if let Some(list) = rest
                .strip_prefix("!KEYWORDS")
                // A longer command, such as `!KEYWORDS_EXTRA`, is not this one.
                .filter(|list| list.starts_with(char::is_whitespace))
            {
                let words = list.split(',').map(str::trim).filter(|k| !k.is_empty());
                label.keywords.extend(words.map(String::from));
            }
        }
        label
    }

    /// The numbers another catalogue gives this part, as in `SiteA 123x45`. The catalogue's name
    /// may stand behind other words, as in `Set 9 SiteA 123x46`, in any case.
    pub fn numbers<'a>(&'a self, site: &'a str) -> impl Iterator<Item = &'a str> {
        self.keywords.iter().filter_map(move |keyword| {
            let mut words = keyword.split_whitespace();
            words.find(|w| w.eq_ignore_ascii_case(site))?;
            words.next()
        })
    }
}
