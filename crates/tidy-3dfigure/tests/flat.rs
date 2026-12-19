// SPDX-License-Identifier: Apache-2.0
//! The figure as triangles, on small files written for these tests from the BFC specification.

use std::collections::BTreeMap;

use tidy_3dfigure::{
    ColourRef, ColourTable, Flat, FlatTriangle, Gathering, Limits, Point, Problem, Rgb, Stop,
};

const SAME: &str = "1 0 0 0 1 0 0 0 1";
/// Mirrored in x: a negative determinant.
const MIRROR: &str = "-1 0 0 0 1 0 0 0 1";
const CERTIFIED: &str = "0 BFC CERTIFY CCW\n";
/// One triangle, counter-clockwise seen from +z.
const TRIANGLE: &str = "3 16 0 0 0 1 0 0 0 1 0\n";

fn colours() -> ColourTable {
    ColourTable::read(
        b"0 !COLOUR Red CODE 4 VALUE #C91A09 EDGE #333333\n\
          0 !COLOUR Blue CODE 1 VALUE #0055BF EDGE #1E1E1E\n",
    )
}

fn flat_with(files: &[(&str, &str)], main: ColourRef, limits: Limits) -> Result<Flat, Stop> {
    let library: BTreeMap<_, _> = files.iter().copied().collect();
    let mut g = Gathering::start(files[0].0, files[0].1.as_bytes(), limits)?;
    while let Some(name) = g.wanted() {
        g.give(&name, library.get(name.as_str()).map(|t| t.as_bytes()))?;
    }
    Flat::read(&g.finish()?, &colours(), main, &limits)
}

fn figure(files: &[(&str, &str)]) -> Flat {
    flat_with(files, ColourRef::InUse, Limits::default()).unwrap()
}

fn part(name: &str) -> String {
    format!("1 16 0 0 0 {SAME} {name}\n")
}

fn corners(flat: &Flat) -> Vec<[Point; 3]> {
    flat.triangles.iter().map(|t| t.corners).collect()
}

fn problems(flat: &Flat) -> Vec<(&str, usize, Problem)> {
    let all = flat.diagnostics.iter();
    all.map(|d| (d.file.as_str(), d.diagnostic.line, d.diagnostic.problem))
        .collect()
}

/// Which way a triangle faces: the sign of the z of its normal.
fn facing(t: &FlatTriangle) -> f64 {
    let [a, b, c] = t.corners;
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    (u[0] * v[1] - u[1] * v[0]).signum()
}

#[test]
fn a_part_is_turned_then_moved_at_every_level() {
    // b is moved by (10, 0, 0); a turns it a quarter round z, then moves it by (0, 0, 5).
    let files = [
        (
            "top",
            format!("{CERTIFIED}1 16 0 0 5 0 -1 0 1 0 0 0 0 1 a\n"),
        ),
        ("a", format!("{CERTIFIED}1 16 10 0 0 {SAME} b\n")),
        ("b", format!("{CERTIFIED}{TRIANGLE}")),
    ];
    let files: Vec<_> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let flat = figure(&files);
    let expected = [[0.0, 10.0, 5.0], [0.0, 11.0, 5.0], [-1.0, 10.0, 5.0]];
    assert_eq!(corners(&flat), [expected]);
}

#[test]
fn colours_come_down_from_the_part_line_above() {
    let top = format!("{CERTIFIED}1 4 0 0 0 {SAME} a\n1 0x2FF8000 0 0 0 {SAME} a\n{TRIANGLE}");
    let a = format!("{CERTIFIED}{TRIANGLE}3 24 0 0 0 1 0 0 0 1 0\n3 1 0 0 0 1 0 0 0 1 0\n");
    let flat = figure(&[("top", &top), ("a", &a)]);
    let got: Vec<_> = flat.triangles.iter().map(|t| t.colour).collect();
    let orange = ColourRef::Given(Rgb([255, 128, 0]));
    let expected = [
        ColourRef::Listed(4),
        ColourRef::Given(Rgb([0x33; 3])),
        ColourRef::Listed(1),
        orange,
        orange,
        ColourRef::Listed(1),
        ColourRef::InUse,
    ];
    assert_eq!(got, expected);
    // The colour chosen for the whole figure, and 24 with no colour above.
    let in_red = flat_with(&[("top", &a)], ColourRef::Listed(4), Limits::default());
    let first = in_red.unwrap().triangles[0].colour;
    assert_eq!(first, ColourRef::Listed(4));
    let alone = figure(&[("top", &a)]);
    assert_eq!(alone.triangles[1].colour, ColourRef::InUseEdge);
}

#[test]
fn an_edge_colour_of_an_unknown_colour_leaves_its_triangle_out() {
    let top = format!("{CERTIFIED}1 99 0 0 0 {SAME} a\n");
    let a = format!("{CERTIFIED}3 24 0 0 0 1 0 0 0 1 0\n{TRIANGLE}");
    let flat = figure(&[("top", &top), ("a", &a)]);
    assert_eq!(flat.triangles.len(), 1);
    assert_eq!(flat.triangles[0].colour, ColourRef::Listed(99));
    assert_eq!(problems(&flat), [("a", 2, Problem::ColourUnknown)]);
}

#[test]
fn corners_come_out_counter_clockwise_seen_from_outside() {
    // Each case: the top file, and whether the triangle should face +z.
    let cases = [
        (format!("{CERTIFIED}{TRIANGLE}"), 1.0),
        (format!("0 BFC CERTIFY CW\n{TRIANGLE}"), -1.0),
        (format!("{CERTIFIED}0 BFC CW\n{TRIANGLE}"), -1.0),
        (format!("{CERTIFIED}0 BFC CW\n0 BFC CCW\n{TRIANGLE}"), 1.0),
        (format!("{CERTIFIED}1 16 0 0 0 {MIRROR} cw\n"), 1.0),
        (format!("{CERTIFIED}1 16 0 0 0 {MIRROR} ccw\n"), 1.0),
        (
            format!("{CERTIFIED}0 BFC INVERTNEXT\n{}", part("ccw")),
            -1.0,
        ),
        (
            format!("{CERTIFIED}0 BFC INVERTNEXT\n1 16 0 0 0 {MIRROR} ccw\n"),
            -1.0,
        ),
        // A mirrored part inside a mirrored part: the two cancel.
        (format!("{CERTIFIED}1 16 0 0 0 {MIRROR} mirrors\n"), 1.0),
    ];
    let ccw = format!("{CERTIFIED}{TRIANGLE}");
    let cw = "0 BFC CERTIFY CW\n3 16 0 0 0 0 1 0 1 0 0\n".to_string();
    let mirrors = format!("{CERTIFIED}1 16 0 0 0 {MIRROR} ccw\n");
    for (n, (top, want)) in cases.iter().enumerate() {
        let files = [
            ("top", top.as_str()),
            ("ccw", &ccw),
            ("cw", &cw),
            ("mirrors", &mirrors),
        ];
        let flat = figure(&files);
        assert!(!flat.triangles.is_empty(), "case {n}");
        for t in &flat.triangles {
            assert!(t.one_sided, "case {n}");
            // Mirroring in x keeps the outside on the same side of z.
            assert_eq!(facing(t), *want, "case {n}: {:?}", t.corners);
        }
    }
}

#[test]
fn a_quad_becomes_two_triangles_that_face_its_way() {
    let quad = "4 16 0 0 0 1 0 0 1 1 0 0 1 0\n";
    for (header, want) in [(CERTIFIED, 1.0), ("0 BFC CERTIFY CW\n", -1.0)] {
        let flat = figure(&[("top", &format!("{header}{quad}"))]);
        assert_eq!(flat.triangles.len(), 2);
        assert!(flat.triangles.iter().all(|t| facing(t) == want));
        let mut all: Vec<_> = corners(&flat).concat();
        all.sort_by(|a, b| a.partial_cmp(b).unwrap());
        all.dedup();
        assert_eq!(all.len(), 4, "the two share a side");
    }
}

#[test]
fn where_the_outside_is_not_known_both_sides_are_seen() {
    let uncertified = format!("0 Old part\n{TRIANGLE}0 BFC CW\n{TRIANGLE}");
    let certified = format!("{CERTIFIED}{TRIANGLE}");
    let files = [
        ("top", format!("{CERTIFIED}{}{}", part("old"), part("old"))),
        ("old", format!("{uncertified}{}", part("new"))),
        ("new", certified.clone()),
    ];
    let files: Vec<_> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let flat = figure(&files);
    assert_eq!(flat.triangles.len(), 6);
    assert!(flat.triangles.iter().all(|t| !t.one_sided));
    // A file that is not certified ignores its winding lines.
    assert!(flat.triangles.iter().all(|t| facing(t) == 1.0));
    // Once for the file, at its first piece, however often it is used.
    assert_eq!(problems(&flat), [("old", 2, Problem::BfcUncertified)]);

    let noclip = format!(
        "{CERTIFIED}0 BFC NOCLIP\n{TRIANGLE}{}0 BFC CLIP\n{TRIANGLE}",
        part("new")
    );
    let flat = figure(&[("top", &noclip), ("new", &certified)]);
    let sides: Vec<_> = flat.triangles.iter().map(|t| t.one_sided).collect();
    assert_eq!(sides, [false, false, true]);
    assert_eq!(flat.diagnostics, []);

    let flattened = format!("{CERTIFIED}1 16 0 0 0 1 0 0 0 0 0 0 0 1 new\n{TRIANGLE}");
    let flat = figure(&[("top", &flattened), ("new", &certified)]);
    let sides: Vec<_> = flat.triangles.iter().map(|t| t.one_sided).collect();
    assert_eq!(sides, [false, true]);
    assert_eq!(problems(&flat), [("top", 2, Problem::MatrixSingular)]);
}

#[test]
fn edges_are_left_out_and_counted_once_for_each_file() {
    let a = format!("{CERTIFIED}2 24 0 0 0 1 0 0\n{TRIANGLE}5 24 0 0 0 1 0 0 0 1 0 1 1 0\n");
    let top = format!("{CERTIFIED}{}{}2 24 0 0 0 1 0 0\n", part("a"), part("a"));
    let flat = figure(&[("top", &top), ("a", &a)]);
    assert_eq!(flat.triangles.len(), 2);
    let counted: Vec<_> = flat
        .edges_left_out
        .iter()
        .map(|(f, n)| (f.as_str(), *n))
        .collect();
    assert_eq!(counted, [("a", 4), ("top", 1)]);
    let edge = Problem::EdgeDropped;
    assert_eq!(problems(&flat), [("a", 2, edge), ("top", 4, edge)]);
}

#[test]
fn each_triangle_knows_its_part_of_the_top_file() {
    let top = format!("{CERTIFIED}{TRIANGLE}{}{}", part("a"), part("b"));
    let a = format!("{CERTIFIED}{}", part("b"));
    let b = format!("{CERTIFIED}{TRIANGLE}");
    let flat = figure(&[("top", &top), ("a", &a), ("b", &b)]);
    let parts: Vec<_> = flat
        .parts
        .iter()
        .map(|p| (p.line, p.name.as_str()))
        .collect();
    assert_eq!(parts, [(3, "a"), (4, "b")]);
    let tagged: Vec<_> = flat.triangles.iter().map(|t| t.part).collect();
    assert_eq!(tagged, [None, Some(0), Some(1)]);
}

#[test]
fn too_many_pieces_in_place_stop_it() {
    // Every level uses the one below twice: 2 + 4 + 8 pieces of type 1, and 8 triangles.
    let files = [
        ("top", format!("{CERTIFIED}{}{}", part("a"), part("a"))),
        ("a", format!("{CERTIFIED}{}{}", part("b"), part("b"))),
        ("b", format!("{CERTIFIED}{}{}", part("c"), part("c"))),
        ("c", format!("{CERTIFIED}{TRIANGLE}")),
    ];
    let files: Vec<_> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    // Each file's CERTIFY line is a piece too: 1 + 2 + 4 + 8.
    let at = |pieces_placed| {
        let limits = Limits {
            pieces_placed,
            ..Limits::default()
        };
        flat_with(&files, ColourRef::InUse, limits)
    };
    assert_eq!(at(37).unwrap().triangles.len(), 8);
    let stop = at(36).unwrap_err();
    assert_eq!(stop.outcome_code(), "tidy.3dfigure/figure.too_many_pieces");
    assert!(stop.to_string().contains("36"));
}

#[test]
fn what_gathering_found_is_said_too() {
    let top = format!("{CERTIFIED}{}{}", part("a"), part("gone"));
    let a = format!("{CERTIFIED}{TRIANGLE}");
    let flat = figure(&[("top", &top), ("a", &a)]);
    assert_eq!(flat.triangles.len(), 1);
    assert_eq!(problems(&flat), [("top", 3, Problem::FileMissing)]);
}

#[test]
fn a_certified_part_keeps_its_outside_in_a_model_that_is_not() {
    let brick = format!("0 Brick\n0 !LDRAW_ORG Part UPDATE 2026-01\n{CERTIFIED}{TRIANGLE}");
    let sides = |top: &str| {
        let flat = figure(&[
            ("top", top),
            ("brick", &brick),
            ("plain", &format!("{CERTIFIED}{TRIANGLE}")),
        ]);
        let sides: Vec<_> = flat
            .triangles
            .iter()
            .map(|t| (t.one_sided, facing(t)))
            .collect();
        sides
    };
    // A model with no BFC lines: the part still knows its outside; a file that is not a part
    // does not.
    let model = format!("0 Model\n{TRIANGLE}{}{}", part("brick"), part("plain"));
    assert_eq!(sides(&model), [(false, 1.0), (true, 1.0), (false, 1.0)]);
    // Such a model's own INVERTNEXT is ignored, but a mirroring turn still counts.
    let inverted = format!("0 Model\n{TRIANGLE}0 BFC INVERTNEXT\n{}", part("brick"));
    assert_eq!(sides(&inverted)[1], (true, 1.0));
    let mirrored = format!("0 Model\n{TRIANGLE}1 16 0 0 0 {MIRROR} brick\n");
    assert_eq!(sides(&mirrored)[1], (true, 1.0));
    // NOCLIP above it, or a flat turn, still makes it two-sided.
    let noclip = format!("{CERTIFIED}0 BFC NOCLIP\n{}", part("brick"));
    assert_eq!(sides(&noclip), [(false, 1.0)]);
    let flat = "0 Model\n1 16 0 0 0 1 0 0 0 0 0 0 0 1 brick\n";
    assert_eq!(sides(flat), [(false, 1.0)]);
}

#[test]
fn a_file_that_is_not_certified_counts_for_every_level_below_it() {
    let certified = format!("{CERTIFIED}{TRIANGLE}");
    let files = [
        ("top", format!("0 Model\n{}", part("mid"))),
        ("mid", format!("{CERTIFIED}{}", part("leaf"))),
        ("leaf", certified),
    ];
    let files: Vec<_> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let flat = figure(&files);
    assert_eq!(flat.triangles.len(), 1);
    assert!(!flat.triangles[0].one_sided);
}

#[test]
fn a_nocertify_file_inside_a_certified_part_is_seen_from_both_sides() {
    // A certified part holds a file that refuses certification, and that file holds a
    // certified file. The refused file's own BFC lines (CW, INVERTNEXT) are ignored.
    let brick = format!(
        "0 Brick\n0 !LDRAW_ORG Part UPDATE 2026-01\n{CERTIFIED}{TRIANGLE}{}",
        part("inner")
    );
    let inner = |first: &str| {
        format!(
            "{first}{TRIANGLE}0 BFC CW\n{TRIANGLE}0 BFC INVERTNEXT\n{}",
            part("leaf")
        )
    };
    let leaf = format!("{CERTIFIED}{TRIANGLE}");
    let flat_for = |first: &str| {
        let inner = inner(first);
        figure(&[
            ("top", &format!("{CERTIFIED}{}", part("brick"))),
            ("brick", &brick),
            ("inner", &inner),
            ("leaf", &leaf),
        ])
    };
    let sides = |flat: &Flat| -> Vec<(bool, f64)> {
        flat.triangles
            .iter()
            .map(|t| (t.one_sided, facing(t)))
            .collect()
    };

    let refused = flat_for("0 BFC NOCERTIFY\n");
    assert_eq!(
        sides(&refused),
        [(true, 1.0), (false, 1.0), (false, 1.0), (false, 1.0)]
    );
    // Once for the refused file, at its first piece: the NOCERTIFY line itself.
    assert_eq!(problems(&refused), [("inner", 1, Problem::BfcUncertified)]);
    // Every triangle still belongs to the part line of the top file.
    assert!(refused.triangles.iter().all(|t| t.part == Some(0)));

    // The same file certified: its CW and INVERTNEXT now count, and nothing is said.
    let certified = flat_for(CERTIFIED);
    assert_eq!(
        sides(&certified),
        [(true, 1.0), (true, 1.0), (true, -1.0), (true, -1.0)]
    );
    assert_eq!(certified.diagnostics, []);
}
