// SPDX-License-Identifier: Apache-2.0
//! One figure as a list of triangles: every smaller part put in its place, in its colour, with
//! the outside of each triangle known where the files say it. Written from the LDraw file format
//! and its BFC specification.
//!
//! - A part line's 3×3 turn and its shift place every point of the smaller file. Turns are
//!   multiplied down the levels.
//! - Colour 16 is the colour of the part line above; 24 is that colour's edge colour.
//! - Corners come out counter-clockwise as seen from outside. A file that says `CW` is turned
//!   round, and so is a part placed with a mirroring turn (a negative determinant) or after
//!   `INVERTNEXT`; two of these cancel.
//! - Where the outside can't be known, a triangle is marked to be seen from both sides: a file
//!   that is not certified and everything under it, a part squashed flat, and lines after
//!   `NOCLIP`. A file that is not certified ignores its own BFC lines, `INVERTNEXT` included.
//! - Except for parts. The specification's text says a part is treated by itself, whatever the
//!   files above it say, because parts are never turned inside out; its pseudocode leaves this
//!   out. We follow the text, so a certified part in a model that is not certified (as most
//!   models of figures are) still has a known outside. A mirroring turn above it still counts.
//! - A turn is squashed flat when its determinant is exactly 0, as in the official library.
//! - Quads become two triangles. Edges (types 2 and 5) are left out, and counted.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    ColourRef, ColourTable, CornerOrder, Diagnostic, FacingRule, FileDiagnostic, GatheredParts,
    Limits, PartShape, Piece, Placing, Point, Problem, Stop,
};

#[derive(Debug, Clone, PartialEq)]
pub struct FlatTriangle {
    /// Counter-clockwise as seen from outside, when `one_sided`.
    pub corners: [Point; 3],
    /// 16 and 24 are left as they are only where nothing above gives a colour.
    pub colour: ColourRef,
    /// Which part line of the top file it comes from, as an index into [`Flat::parts`]. `None`:
    /// a triangle of the top file itself.
    pub part: Option<usize>,
    /// Its outside is known, so its back need not be drawn.
    pub one_sided: bool,
}

/// A part line of the top file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedPart {
    pub line: usize,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Flat {
    pub triangles: Vec<FlatTriangle>,
    pub parts: Vec<PlacedPart>,
    /// By file, then by line; each once, however often its file is used. Those of gathering are
    /// here too, such as a part that was not found and so is not in the figure.
    pub diagnostics: Vec<FileDiagnostic>,
    /// How many edge lines each file has that were left out.
    pub edges_left_out: BTreeMap<String, usize>,
    /// Every piece put in place, counted each time its file is used.
    pub pieces_placed: usize,
}

/// What the files above say about knowing the outside.
#[derive(Clone, Copy)]
struct Above {
    /// Each had culling on where it used the next, and placed it with a turn that is not flat.
    culling: bool,
    /// Each is certified, or there is a part since the last one that is not.
    certified: bool,
}

/// One file being placed, with what comes down to it from above.
struct PlacedFile<'a> {
    file: &'a str,
    rest: std::slice::Iter<'a, (usize, Piece)>,
    placing: Placing,
    /// Turned inside out an odd number of times.
    inverted: bool,
    above: Above,
    certified: bool,
    winding: CornerOrder,
    clip: bool,
    colour: ColourRef,
    part: Option<usize>,
}

impl Flat {
    /// The figure that starts at `gathered.top`, in the colour `main` (16 when none is chosen).
    pub fn read(
        gathered: &GatheredParts,
        colours: &ColourTable,
        main: ColourRef,
        limits: &Limits,
    ) -> Result<Self, Stop> {
        let mut flat = Self::default();
        let mut said: BTreeSet<FileDiagnostic> = gathered.diagnostics.iter().cloned().collect();
        let mut open = Vec::new();
        if let Some(shape) = gathered.files.get(&gathered.top) {
            uncertified(&mut said, &gathered.top, shape);
            open.push(begin(
                &gathered.top,
                shape,
                Placing::SAME,
                false,
                Above {
                    culling: true,
                    certified: true,
                },
                main,
                None,
            ));
        }
        while let Some(at) = open.last_mut() {
            let Some((line, piece)) = at.rest.next() else {
                open.pop();
                continue;
            };
            flat.pieces_placed += 1;
            if flat.pieces_placed > limits.pieces_placed {
                let limit = limits.pieces_placed;
                return Err(Stop::TooManyPieces { limit });
            }
            let mut say = |file: &str, line: usize, problem| {
                said.insert(FileDiagnostic {
                    file: file.to_string(),
                    diagnostic: Diagnostic { line, problem },
                });
            };
            let one_sided = at.above.culling && at.above.certified && at.certified && at.clip;
            match piece {
                Piece::Facing(rule) if at.certified => match *rule {
                    FacingRule::Certify(Some(w)) | FacingRule::Order(w) => at.winding = w,
                    FacingRule::Clip(w) => {
                        at.clip = true;
                        at.winding = w.unwrap_or(at.winding);
                    }
                    FacingRule::NoClip => at.clip = false,
                    FacingRule::Certify(None) | FacingRule::NoCertify => {}
                },
                Piece::Facing(_) => {}
                Piece::Edge { .. } | Piece::SometimesEdge { .. } => {
                    let count = flat.edges_left_out.entry(at.file.to_string()).or_default();
                    *count += 1;
                    if *count == 1 {
                        say(at.file, *line, Problem::EdgeDropped);
                    }
                }
                Piece::Triangle { colour, corners } => {
                    let added = faces(
                        &mut flat.triangles,
                        at,
                        *colour,
                        corners,
                        one_sided,
                        colours,
                    );
                    if let Err(problem) = added {
                        say(at.file, *line, problem);
                    }
                }
                Piece::Quad { colour, corners } => {
                    let added = faces(
                        &mut flat.triangles,
                        at,
                        *colour,
                        corners,
                        one_sided,
                        colours,
                    );
                    if let Err(problem) = added {
                        say(at.file, *line, problem);
                    }
                }
                Piece::Smaller {
                    colour,
                    placing,
                    name,
                    inverted,
                } => {
                    let colour = match painted(*colour, at.colour, colours) {
                        Ok(colour) => colour,
                        Err(problem) => {
                            say(at.file, *line, problem);
                            continue;
                        }
                    };
                    let Some(shape) = gathered.files.get(name) else {
                        continue;
                    };
                    let turn = determinant(&placing.turn);
                    if turn == 0.0 {
                        say(at.file, *line, Problem::MatrixSingular);
                    }
                    let part = at.part.or_else(|| {
                        flat.parts.push(PlacedPart {
                            line: *line,
                            name: name.clone(),
                        });
                        Some(flat.parts.len() - 1)
                    });
                    uncertified(&mut said, name, shape);
                    let child = begin(
                        name,
                        shape,
                        at.placing.then(placing),
                        at.inverted ^ (turn < 0.0) ^ (*inverted && at.certified),
                        Above {
                            culling: at.above.culling && at.clip && turn != 0.0,
                            certified: at.above.certified && at.certified || shape.part,
                        },
                        colour,
                        part,
                    );
                    open.push(child);
                }
            }
        }
        flat.diagnostics = said.into_iter().collect();
        Ok(flat)
    }
}

/// A triangle, or a quad as two triangles from its first corner, in its place.
fn faces(
    out: &mut Vec<FlatTriangle>,
    at: &PlacedFile,
    colour: ColourRef,
    corners: &[Point],
    one_sided: bool,
    colours: &ColourTable,
) -> Result<(), Problem> {
    let colour = painted(colour, at.colour, colours)?;
    let flip = (at.winding == CornerOrder::Cw) != at.inverted;
    let placed: Vec<Point> = corners.iter().map(|p| at.placing.apply(*p)).collect();
    for next in placed[1..].windows(2) {
        let (a, b, c) = (placed[0], next[0], next[1]);
        out.push(FlatTriangle {
            corners: if flip { [a, c, b] } else { [a, b, c] },
            colour,
            part: at.part,
            one_sided,
        });
    }
    Ok(())
}

/// Said once for each file, at its first piece.
fn uncertified(said: &mut BTreeSet<FileDiagnostic>, file: &str, shape: &PartShape) {
    if !shape.certified {
        let line = shape.pieces.first().map_or(1, |(line, _)| *line);
        said.insert(FileDiagnostic {
            file: file.to_string(),
            diagnostic: Diagnostic {
                line,
                problem: Problem::BfcUncertified,
            },
        });
    }
}

fn begin<'a>(
    file: &'a str,
    shape: &'a PartShape,
    placing: Placing,
    inverted: bool,
    above: Above,
    colour: ColourRef,
    part: Option<usize>,
) -> PlacedFile<'a> {
    PlacedFile {
        file,
        rest: shape.pieces.iter(),
        placing,
        inverted,
        above,
        certified: shape.certified,
        winding: CornerOrder::Ccw,
        clip: true,
        colour,
        part,
    }
}

/// The colour a line is drawn in, inside a part that is used in the colour `above`.
fn painted(
    colour: ColourRef,
    above: ColourRef,
    colours: &ColourTable,
) -> Result<ColourRef, Problem> {
    Ok(match (colour, above) {
        (ColourRef::InUse, _) => above,
        (ColourRef::InUseEdge, ColourRef::Listed(n)) => {
            let listed = colours.get(n).ok_or(Problem::ColourUnknown)?;
            ColourRef::Given(listed.edge)
        }
        // A colour given by its value is its own edge colour.
        (ColourRef::InUseEdge, ColourRef::Given(rgb)) => ColourRef::Given(rgb),
        (ColourRef::InUseEdge, _) => ColourRef::InUseEdge,
        (own, _) => own,
    })
}

/// The first row against the cross product of the other two: the volume the three rows span.
fn determinant(turn: &[[f64; 3]; 3]) -> f64 {
    let [x, y, z] = turn;
    let across = [
        y[1] * z[2] - y[2] * z[1],
        y[2] * z[0] - y[0] * z[2],
        y[0] * z[1] - y[1] * z[0],
    ];
    (0..3).map(|k| x[k] * across[k]).sum()
}
