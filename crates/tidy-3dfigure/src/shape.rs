// SPDX-License-Identifier: Apache-2.0
//! The shape in one part file: its triangles, quads and edges, and the smaller parts it is made
//! of. Written from the LDraw file format specification (library.ldraw.org). Where it is silent:
//!
//! - A number may be whole, decimal or with an exponent, as in the official library. It must be
//!   finite.
//! - A line with a field too few or too many is a problem, and gives nothing.
//! - A part's file name is the rest of its line, so it may hold spaces. The case of the letters
//!   a to z does not count, and `\` is `/`: `S\x.DAT` is `s/x.dat`.
//! - A name that could lead out of the library (`..`, a full path, a drive) is a problem.
//!
//! A file that holds several files (`0 FILE`) is not split up yet. It is a problem, not a guess.

use crate::{numbered_lines, ColourRef, Diagnostic, Problem};

pub type Point = [f64; 3];

/// Where a smaller part goes: each point is turned (and maybe stretched or mirrored), then moved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placing {
    /// Three rows, as the format writes them: `a b c`, `d e f`, `g h i`.
    pub turn: [[f64; 3]; 3],
    pub shift: Point,
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Piece {
    /// Line type 1.
    Smaller {
        colour: ColourRef,
        placing: Placing,
        /// In small letters, with `/`.
        name: String,
    },
    /// Line type 2.
    Edge { colour: ColourRef, ends: [Point; 2] },
    /// Line type 3.
    Triangle {
        colour: ColourRef,
        corners: [Point; 3],
    },
    /// Line type 4.
    Quad {
        colour: ColourRef,
        corners: [Point; 4],
    },
    /// Line type 5: an edge that shows only from where both guides are on one side of it.
    SometimesEdge {
        colour: ColourRef,
        ends: [Point; 2],
        guides: [Point; 2],
    },
}

/// One file, read by itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartShape {
    /// Each with its line number, in the order of the file.
    pub pieces: Vec<(usize, Piece)>,
    /// In line order. A line with a problem gives no piece.
    pub diagnostics: Vec<Diagnostic>,
}

impl PartShape {
    pub fn read(bytes: &[u8]) -> Self {
        let mut shape = Self::default();
        for line in numbered_lines(bytes) {
            let mut report = |problem| {
                shape.diagnostics.push(Diagnostic {
                    line: line.number,
                    problem,
                })
            };
            if line.not_utf8 {
                report(Problem::NotUtf8);
            }
            let (kind, rest) = next_word(&line.text);
            match kind {
                "" => {}
                "0" => {
                    if next_word(rest).0 == "FILE" {
                        report(Problem::ManyInOne);
                    }
                }
                _ => match piece(kind, rest) {
                    Ok(piece) => shape.pieces.push((line.number, piece)),
                    Err(problem) => report(problem),
                },
            }
        }
        shape
    }
}

/// The first word, and what follows it.
fn next_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    text.split_once(char::is_whitespace).unwrap_or((text, ""))
}

fn piece(kind: &str, rest: &str) -> Result<Piece, Problem> {
    use Problem::LineUnparsed as Bad;
    let (colour, mut rest) = next_word(rest);
    let mut point = || -> Result<Point, Problem> {
        let mut at = [0.0; 3];
        for number in &mut at {
            let word;
            (word, rest) = next_word(rest);
            *number = decimal(word).ok_or(Bad)?;
        }
        Ok(at)
    };
    if !["1", "2", "3", "4", "5"].contains(&kind) {
        return Err(Bad);
    }
    let colour = ColourRef::parse(colour).ok_or(Bad)?;
    let piece = match kind {
        "1" => {
            let shift = point()?;
            let turn = [point()?, point()?, point()?];
            return Ok(Piece::Smaller {
                colour,
                placing: Placing { turn, shift },
                name: library_name(rest)?,
            });
        }
        "2" => Piece::Edge {
            colour,
            ends: [point()?, point()?],
        },
        "3" => Piece::Triangle {
            colour,
            corners: [point()?, point()?, point()?],
        },
        "4" => Piece::Quad {
            colour,
            corners: [point()?, point()?, point()?, point()?],
        },
        _ => Piece::SometimesEdge {
            colour,
            ends: [point()?, point()?],
            guides: [point()?, point()?],
        },
    };
    rest.trim().is_empty().then_some(piece).ok_or(Bad)
}

/// Rust's own reading also takes `inf` and `NaN`.
fn decimal(word: &str) -> Option<f64> {
    word.parse().ok().filter(|number: &f64| number.is_finite())
}

/// A file name as the library knows it. Two spellings of one file give one name.
pub fn library_name(text: &str) -> Result<String, Problem> {
    let name = text.trim_ascii().to_ascii_lowercase().replace('\\', "/");
    if name.is_empty() {
        return Err(Problem::LineUnparsed);
    }
    let leads_out = |step: &str| ["", ".", ".."].contains(&step);
    if name.contains([':', '\0']) || name.split('/').any(leads_out) {
        return Err(Problem::NameRefused);
    }
    Ok(name)
}
