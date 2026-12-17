// SPDX-License-Identifier: Apache-2.0
use tidy_3dfigure::{library_name, ColourRef, PartShape, Piece, Placing, Problem};

const ONE: &str = "1 0 0 0 1 0 0 0 1";

#[test]
fn each_kind_of_line_gives_its_piece() {
    let shape = PartShape::read(
        b"\xef\xbb\xbf0 A made-up part\r\n\
          1 16 1 2 3 11 12 13 21 22 23 31 32 33 S\\My Part.DAT \r\n\
          2 24 0 0 0 1 1 1\r\n\
          \r\n\
          \t3  4\t0 0 0  1.5 0 0  0 -.5 2E-3\r\n\
          4 0x2123456 0 0 0 1 0 0 1 1 0 0 1 0\r\n\
          5 24 0 0 0 1 0 0 2 0 0 3 0 0",
    );
    assert_eq!(shape.diagnostics, []);
    let expected = [
        (
            2,
            Piece::Smaller {
                colour: ColourRef::InUse,
                placing: Placing {
                    turn: [[11.0, 12.0, 13.0], [21.0, 22.0, 23.0], [31.0, 32.0, 33.0]],
                    shift: [1.0, 2.0, 3.0],
                },
                name: "s/my part.dat".into(),
            },
        ),
        (
            3,
            Piece::Edge {
                colour: ColourRef::InUseEdge,
                ends: [[0.0; 3], [1.0; 3]],
            },
        ),
        (
            5,
            Piece::Triangle {
                colour: ColourRef::Listed(4),
                corners: [[0.0; 3], [1.5, 0.0, 0.0], [0.0, -0.5, 0.002]],
            },
        ),
        (
            6,
            Piece::Quad {
                colour: ColourRef::parse("0x2123456").unwrap(),
                corners: [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            },
        ),
        (
            7,
            Piece::SometimesEdge {
                colour: ColourRef::InUseEdge,
                ends: [[0.0; 3], [1.0, 0.0, 0.0]],
                guides: [[2.0, 0.0, 0.0], [3.0, 0.0, 0.0]],
            },
        ),
    ];
    assert_eq!(shape.pieces, expected);
}

#[test]
fn a_bad_line_gives_nothing_and_is_named() {
    for bad in [
        "6 16 0 0 0",
        "word",
        "3",
        "3 red 0 0 0 1 0 0 0 1 0",
        "3 16 0 0 0 1 0 0 0 1",
        "3 16 0 0 0 1 0 0 0 1 0 9",
        "2 16 0 0 0 1 0 x",
        "2 16 0 0 0 1 0 inf",
        "2 16 0 0 0 1 0 NaN",
        "2 16 0 0 0 1 0 1e999",
        "4 16 0 0 0 1 0 0 1 1 0",
        "5 16 0 0 0 1 0 0 1 1 0",
        &format!("1 16 0 0 0 {ONE}"),
        "1 16 0 0 0 1 0 0 0 1 0 0 0 a.dat",
    ] {
        let shape = PartShape::read(format!("0 x\n{bad}\n").as_bytes());
        assert_eq!(shape.pieces, [], "{bad}");
        let found: Vec<_> = shape
            .diagnostics
            .iter()
            .map(|d| (d.line, d.problem))
            .collect();
        assert_eq!(found, [(2, Problem::LineUnparsed)], "{bad}");
    }
}

#[test]
fn what_is_no_shape_is_passed_over_and_the_rest_is_named() {
    let shape = PartShape::read(b"0 FILE a.ldr\n0 FILED away\n0 // Caf\xe9\n0\n   \n0 FILE b.ldr");
    assert_eq!(shape.pieces, []);
    let found: Vec<_> = shape
        .diagnostics
        .iter()
        .map(|d| (d.line, d.problem))
        .collect();
    let expected = [
        (1, Problem::ManyInOne),
        (3, Problem::NotUtf8),
        (6, Problem::ManyInOne),
    ];
    assert_eq!(found, expected);
}

#[test]
fn a_name_has_one_spelling_and_stays_in_the_library() {
    for (text, name) in [
        (" S\\X.DAT ", "s/x.dat"),
        ("48/ring 2.dat", "48/ring 2.dat"),
        ("a..b.dat", "a..b.dat"),
    ] {
        assert_eq!(library_name(text).as_deref(), Ok(name));
    }
    assert_eq!(library_name("  "), Err(Problem::LineUnparsed));
    for bad in [
        "..\\x.dat",
        "s/../x.dat",
        "/x.dat",
        "\\x.dat",
        "c:\\x.dat",
        "c:x.dat",
        "s//x.dat",
        "./x.dat",
        "..",
        "s/",
        "x\0.dat",
    ] {
        assert_eq!(library_name(bad), Err(Problem::NameRefused), "{bad:?}");
        let line = format!("1 16 0 0 0 {ONE} {bad}");
        let shape = PartShape::read(line.as_bytes());
        assert_eq!(shape.pieces, []);
        assert_eq!(
            shape.diagnostics[0].problem,
            Problem::NameRefused,
            "{bad:?}"
        );
    }
}
