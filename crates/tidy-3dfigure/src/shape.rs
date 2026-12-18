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
//!
//! Which side of a triangle is outside comes from the BFC lines (`0 BFC ...`), written from the
//! LDraw BFC specification. `INVERTNEXT` is kept on the part line it comes before. A file is
//! certified when a BFC line other than `NOCERTIFY`, `INVERTNEXT` included, comes before its first
//! line of type 1 to 5. `CERTIFY` and `NOCERTIFY` must come before every other BFC line: one that
//! comes later is a problem and is left out, winding and all.
//!
//! A file is a part when its `!LDRAW_ORG` line says `Part` or `Shortcut` (also as `Unofficial_`),
//! as every file in the official library's `parts/` folder does.

use crate::{numbered_lines, ColourRef, Diagnostic, Problem};

pub type Point = [f64; 3];

/// Where a smaller part goes: each point is turned (and maybe stretched or mirrored), then moved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placing {
    /// Three rows, as the format writes them: `a b c`, `d e f`, `g h i`.
    pub turn: [[f64; 3]; 3],
    pub shift: Point,
}

impl Placing {
    /// Leaves every point where it is.
    pub const SAME: Self = Self {
        turn: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        shift: [0.0; 3],
    };

    /// Where this placing puts the point `p`.
    pub fn apply(&self, p: Point) -> Point {
        let row = |r: [f64; 3], s: f64| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + s;
        let [x, y, z] = self.turn;
        [
            row(x, self.shift[0]),
            row(y, self.shift[1]),
            row(z, self.shift[2]),
        ]
    }

    /// First `inner`, then this one: for a part inside a part.
    pub fn then(&self, inner: &Self) -> Self {
        let mut turn = [[0.0; 3]; 3];
        for (r, row) in turn.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| self.turn[r][k] * inner.turn[k][c]).sum();
            }
        }
        let moved = self.apply(inner.shift);
        Self { turn, shift: moved }
    }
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
        /// After `0 BFC INVERTNEXT`: its inside is its outside.
        inverted: bool,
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
    /// A BFC line, which changes how the lines after it face.
    Facing(FacingRule),
}

/// The order in which a triangle's corners go round when it is seen from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerOrder {
    /// Counter-clockwise, the default.
    Ccw,
    Cw,
}

/// A BFC line, other than `INVERTNEXT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacingRule {
    Certify(Option<CornerOrder>),
    NoCertify,
    Order(CornerOrder),
    Clip(Option<CornerOrder>),
    NoClip,
}

/// One file, read by itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartShape {
    /// Each with its line number, in the order of the file.
    pub pieces: Vec<(usize, Piece)>,
    /// In line order. A line with a problem gives no piece.
    pub diagnostics: Vec<Diagnostic>,
    /// Whether which side is outside can be known.
    pub certified: bool,
    /// A part, by its `!LDRAW_ORG` line.
    pub part: bool,
}

impl PartShape {
    pub fn read(bytes: &[u8]) -> Self {
        let mut shape = Self::default();
        // Before the first line of type 1 to 5: whether a BFC line certifies the file, and
        // whether one refuses it.
        let (mut started, mut certify, mut refused) = (false, false, false);
        let mut invert_at: Option<usize> = None;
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
            if kind.is_empty() {
                continue;
            }
            // `INVERTNEXT` is for the line just after it, if that is a part line.
            let inverted = invert_at.take();
            if let (Some(at), false) = (inverted, kind == "1") {
                shape.diagnostics.push(Diagnostic {
                    line: at,
                    problem: Problem::InvertNextUnused,
                });
            }
            let mut report = |problem| {
                shape.diagnostics.push(Diagnostic {
                    line: line.number,
                    problem,
                })
            };
            if kind != "0" {
                started = true;
                match piece(kind, rest, inverted.is_some() && kind == "1") {
                    Ok(piece) => shape.pieces.push((line.number, piece)),
                    Err(problem) => report(problem),
                }
                continue;
            }
            let (command, rest) = next_word(rest);
            match command {
                "FILE" => report(Problem::ManyInOne),
                "!LDRAW_ORG" => {
                    let kind = next_word(rest).0;
                    let kind = kind.strip_prefix("Unofficial_").unwrap_or(kind);
                    shape.part = ["Part", "Shortcut"].contains(&kind);
                }
                "BFC" => match bfc(rest) {
                    None => report(Problem::LineUnparsed),
                    Some(None) => {
                        invert_at = Some(line.number);
                        certify |= !started;
                    }
                    Some(Some(rule)) => {
                        let first = matches!(rule, FacingRule::Certify(_) | FacingRule::NoCertify);
                        // Certified or not is said once, before the first piece.
                        if first && (started || certify || refused) {
                            report(Problem::LineUnparsed);
                            continue;
                        }
                        if !started {
                            refused |= rule == FacingRule::NoCertify;
                            certify |= rule != FacingRule::NoCertify;
                        }
                        shape.pieces.push((line.number, Piece::Facing(rule)));
                    }
                },
                _ => {}
            }
        }
        if let Some(at) = invert_at {
            shape.diagnostics.push(Diagnostic {
                line: at,
                problem: Problem::InvertNextUnused,
            });
        }
        shape.certified = certify && !refused;
        shape
    }
}

/// The words after `0 BFC`. `None`: not a BFC line; `Some(None)`: `INVERTNEXT`.
fn bfc(rest: &str) -> Option<Option<FacingRule>> {
    let winding = |word| match word {
        "CCW" => Some(CornerOrder::Ccw),
        "CW" => Some(CornerOrder::Cw),
        _ => None,
    };
    let words: Vec<&str> = rest.split_whitespace().collect();
    let rule = match words[..] {
        ["INVERTNEXT"] => return Some(None),
        ["CERTIFY"] => FacingRule::Certify(None),
        ["CERTIFY", w] => FacingRule::Certify(Some(winding(w)?)),
        ["NOCERTIFY"] => FacingRule::NoCertify,
        ["CLIP"] => FacingRule::Clip(None),
        ["CLIP", w] | [w, "CLIP"] => FacingRule::Clip(Some(winding(w)?)),
        ["NOCLIP"] => FacingRule::NoClip,
        [w] => FacingRule::Order(winding(w)?),
        _ => return None,
    };
    Some(Some(rule))
}

/// The first word, and what follows it.
fn next_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    text.split_once(char::is_whitespace).unwrap_or((text, ""))
}

fn piece(kind: &str, rest: &str, inverted: bool) -> Result<Piece, Problem> {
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
                inverted,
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
