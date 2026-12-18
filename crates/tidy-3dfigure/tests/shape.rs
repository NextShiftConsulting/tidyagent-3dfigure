// SPDX-License-Identifier: Apache-2.0
use tidy_3dfigure::{library_name, ColourRef, Diagnostic, PartShape, Piece, Placing, Problem};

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
                inverted: false,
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

#[test]
fn bfc_lines_are_read_and_certify_only_before_the_first_piece() {
    use tidy_3dfigure::{CornerOrder, FacingRule};
    let read = |text: &str| PartShape::read(text.as_bytes());
    let rules = |text: &str| {
        let shape = read(text);
        let rules: Vec<_> = shape
            .pieces
            .iter()
            .filter_map(|(_, p)| match p {
                Piece::Facing(rule) => Some(*rule),
                _ => None,
            })
            .collect();
        (rules, shape.certified, shape.diagnostics.len())
    };
    let (cw, ccw) = (Some(CornerOrder::Cw), Some(CornerOrder::Ccw));
    let forms = [
        ("CERTIFY", FacingRule::Certify(None)),
        ("CERTIFY CW", FacingRule::Certify(cw)),
        ("CERTIFY  \tCCW", FacingRule::Certify(ccw)),
        ("CW", FacingRule::Order(CornerOrder::Cw)),
        ("CLIP", FacingRule::Clip(None)),
        ("CLIP CW", FacingRule::Clip(cw)),
        ("CCW CLIP", FacingRule::Clip(ccw)),
        ("NOCLIP", FacingRule::NoClip),
    ];
    for (words, rule) in forms {
        assert_eq!(
            rules(&format!("0 BFC {words}\n")),
            (vec![rule], true, 0),
            "{words}"
        );
    }
    assert_eq!(
        rules("0 BFC NOCERTIFY\n"),
        (vec![FacingRule::NoCertify], false, 0)
    );
    assert!(!rules("0 Header only\n3 16 0 0 0 1 0 0 0 1 0\n").1);
    // After the first piece a winding still counts, but no longer certifies.
    let late = rules("3 16 0 0 0 1 0 0 0 1 0\n0 BFC CCW\n");
    assert_eq!(late, (vec![FacingRule::Order(CornerOrder::Ccw)], false, 0));
    for bad in [
        "0 BFC\n",
        "0 BFC certify\n",
        "0 BFC CERTIFY CLIP\n",
        "0 BFC CW CCW\n",
        "0 BFC CERTIFY\n0 BFC NOCERTIFY\n",
        "0 BFC NOCERTIFY\n0 BFC CERTIFY\n",
        "0 BFC CERTIFY\n0 BFC CERTIFY\n",
        "3 16 0 0 0 1 0 0 0 1 0\n0 BFC CERTIFY\n",
    ] {
        let shape = read(bad);
        let last = bad.lines().count();
        assert_eq!(
            shape.diagnostics,
            [Diagnostic {
                line: last,
                problem: Problem::LineUnparsed
            }],
            "{bad}"
        );
    }
    // A refusal that is said twice, or after a certify that was refused, still refuses.
    assert!(!read("0 BFC NOCERTIFY\n0 BFC CERTIFY\n").certified);
    assert!(read("0 BFC CERTIFY\n0 BFC NOCERTIFY\n").certified);
    // After NOCERTIFY, a winding or CLIP line does not certify the file.
    for later in ["CW", "CLIP"] {
        let shape = read(&format!("0 BFC NOCERTIFY\n0 BFC {later}\n"));
        assert!(!shape.certified, "{later}");
        assert_eq!(shape.diagnostics, []);
    }
    // Comments and other meta lines are not BFC lines.
    assert_eq!(
        rules("0 // BFC CERTIFY\n0 !BFC CERTIFY\n"),
        (vec![], false, 0)
    );
}

#[test]
fn invertnext_is_kept_on_the_part_line_after_it() {
    let shape = PartShape::read(
        format!(
            "0 BFC CERTIFY\n0 BFC INVERTNEXT\n\n1 16 0 0 0 {ONE} a.dat\n1 16 0 0 0 {ONE} b.dat\n"
        )
        .as_bytes(),
    );
    assert!(shape.certified);
    let inverted: Vec<_> = shape
        .pieces
        .iter()
        .filter_map(|(line, p)| match p {
            Piece::Smaller { inverted, .. } => Some((*line, *inverted)),
            _ => None,
        })
        .collect();
    assert_eq!(inverted, [(4, true), (5, false)]);
    assert_eq!(shape.diagnostics, []);
    let unused = Problem::InvertNextUnused;
    for (text, line) in [
        ("0 BFC INVERTNEXT\n3 16 0 0 0 1 0 0 0 1 0\n", 1),
        (
            "0 BFC INVERTNEXT\n0 // note\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n",
            1,
        ),
        ("3 16 0 0 0 1 0 0 0 1 0\n0 BFC INVERTNEXT\n", 2),
    ] {
        let shape = PartShape::read(text.as_bytes());
        assert_eq!(
            shape.diagnostics,
            [Diagnostic {
                line,
                problem: unused
            }],
            "{text}"
        );
        let any = shape
            .pieces
            .iter()
            .any(|(_, p)| matches!(p, Piece::Smaller { inverted: true, .. }));
        assert!(!any, "{text}");
    }
}

#[test]
fn invertnext_before_the_first_piece_certifies_too() {
    let text = format!("0 BFC INVERTNEXT\n1 16 0 0 0 {ONE} a.dat\n");
    assert!(PartShape::read(text.as_bytes()).certified);
    let late = format!("3 16 0 0 0 1 0 0 0 1 0\n0 BFC INVERTNEXT\n1 16 0 0 0 {ONE} a.dat\n");
    assert!(!PartShape::read(late.as_bytes()).certified);
    let refused = format!("0 BFC NOCERTIFY\n0 BFC INVERTNEXT\n1 16 0 0 0 {ONE} a.dat\n");
    assert!(!PartShape::read(refused.as_bytes()).certified);
}

#[test]
fn a_part_is_known_by_its_ldraw_org_line() {
    let part = |line: &str| PartShape::read(format!("0 Title\n{line}\n").as_bytes()).part;
    for yes in [
        "0 !LDRAW_ORG Part UPDATE 2010-02",
        "0 !LDRAW_ORG Shortcut UPDATE 2004-01",
        "0 !LDRAW_ORG Unofficial_Part",
        "0 !LDRAW_ORG Part Alias UPDATE 2010-02",
    ] {
        assert!(part(yes), "{yes}");
    }
    for no in [
        "0 !LDRAW_ORG Subpart UPDATE 2010-02",
        "0 !LDRAW_ORG Primitive UPDATE 2010-02",
        "0 !LDRAW_ORG part",
        "0 // !LDRAW_ORG Part",
        "0 Name: part.dat",
    ] {
        assert!(!part(no), "{no}");
    }
}
