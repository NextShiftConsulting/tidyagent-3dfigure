// SPDX-License-Identifier: Apache-2.0
use tidy_3dfigure::{Colour, ColourRef, ColourTable, Diagnostic, Finish, Problem, Rgb};

fn rgb(hex: &str) -> Rgb {
    let n = u32::from_str_radix(hex, 16).unwrap().to_be_bytes();
    Rgb([n[1], n[2], n[3]])
}

const CONFIG: &[u8] = b"0 A made-up colour list\r\n\
    0                    // A comment\r\n\
    0 !COLOUR Ink  CODE   0   VALUE #102030   EDGE #A0B0C0\r\n\
    \r\n\
    0 !COLOUR Wine_Glass CODE 36 VALUE #B01020 EDGE #501010 ALPHA 100 \r\n\
    0 !COLOUR Lamp CODE 300 VALUE #C0D0E0 EDGE #708090 ALPHA 250 LUMINANCE 20\r\n\
    0 !colour Mirror code 400 edge 0x505050 value 0xc0c0c0 chrome\r\n\
    0 !COLOUR Sand CODE 132 VALUE #000000 EDGE 0 MATERIAL SPECKLE VALUE #909090 FRACTION 0.3\r\n\
    0 !COLOUR In_Use CODE 16 VALUE #E0E0E0 EDGE #404040\r\n\
    1 16 0 0 0 1 0 0 0 1 0 0 0 1 test01.dat\r\n";

#[test]
fn the_parts_of_a_definition_are_read() {
    let t = ColourTable::read(CONFIG);
    assert_eq!(t.diagnostics, []);
    let codes: Vec<u32> = t.iter().map(|(code, _)| code).collect();
    assert_eq!(codes, [0, 16, 36, 132, 300, 400]);
    let ink = Colour {
        name: "Ink".into(),
        value: rgb("102030"),
        edge: rgb("A0B0C0"),
        alpha: 255,
        luminance: 0,
        finish: Finish::Plain,
    };
    assert_eq!(t.get(0), Some(&ink));
    assert_eq!(t.get(36).unwrap().alpha, 100);
    let lamp = t.get(300).unwrap();
    assert_eq!((lamp.alpha, lamp.luminance), (250, 20));
    // Small letters, another order, and the other way to write RGB.
    let mirror = t.get(400).unwrap();
    assert_eq!((mirror.value, mirror.edge), (rgb("C0C0C0"), rgb("505050")));
    assert_eq!(mirror.finish, Finish::Chrome);
    // A material has a VALUE of its own, and an edge can be the number of another colour.
    let sand = t.get(132).unwrap();
    assert_eq!((sand.value, sand.edge), (rgb("000000"), rgb("102030")));
    let words = "SPECKLE VALUE #909090 FRACTION 0.3".to_string();
    assert_eq!(sand.finish, Finish::Material(words));
}

#[test]
fn every_finish_has_its_own_word() {
    let finish = |word: &str| {
        let line = format!("0 !COLOUR A CODE 1 VALUE #000000 EDGE #000000 {word}");
        let t = ColourTable::read(line.as_bytes());
        t.get(1).map(|c| c.finish.clone())
    };
    assert_eq!(finish("CHROME"), Some(Finish::Chrome));
    assert_eq!(finish("PEARLESCENT"), Some(Finish::Pearlescent));
    assert_eq!(finish("RUBBER"), Some(Finish::Rubber));
    assert_eq!(finish("MATTE_METALLIC"), Some(Finish::MatteMetallic));
    assert_eq!(finish("METAL"), Some(Finish::Metal));
    assert_eq!(finish("SHINY"), None);
}

#[test]
fn a_definition_that_cannot_be_read_gives_no_colour_and_is_named() {
    for bad in [
        "",
        "A",
        "A VALUE #000000 EDGE #000000",
        "A CODE 1 EDGE #000000",
        "A CODE 1 VALUE #000000",
        "A CODE +1 VALUE #000000 EDGE #000000",
        "A CODE 1 VALUE 000000 EDGE #000000",
        "A CODE 1 VALUE #00000 EDGE #000000",
        "A CODE 1 VALUE #+00000 EDGE #000000",
        "A CODE 1 VALUE #000000 EDGE x",
        "A CODE 1 VALUE #000000 EDGE #000000 ALPHA 256",
        "A CODE 1 VALUE #000000 EDGE #000000 ALPHA",
        "A CODE 1 CODE 2 VALUE #000000 EDGE #000000",
        "A CODE 1 VALUE #000000 EDGE #000000 CHROME METAL",
        "A CODE 1 VALUE #000000 EDGE #000000 MATERIAL",
    ] {
        let t = ColourTable::read(format!("0 x\n0 !COLOUR {bad}\n").as_bytes());
        assert_eq!(t.iter().count(), 0, "{bad}");
        let problem = Problem::LineUnparsed;
        assert_eq!(t.diagnostics, [Diagnostic { line: 2, problem }], "{bad}");
    }
}

#[test]
fn other_bad_lines_are_named_too() {
    let t = ColourTable::read(
        b"nonsense\n0 // Caf\xe9\n\
          0 !COLOUR A CODE 1 VALUE #000000 EDGE 7\n\
          0 !COLOUR B CODE 2 VALUE #000000 EDGE 24\n\
          0 !COLOUR C CODE 3 VALUE #000000 EDGE 0x1\n\
          0 !COLOUR D CODE 4 VALUE 0X000000 EDGE #000000\n",
    );
    assert_eq!(t.iter().count(), 0);
    let found: Vec<_> = t.diagnostics.iter().map(|d| (d.line, d.problem)).collect();
    let expected = [
        (1, Problem::LineUnparsed),
        (2, Problem::NotUtf8),
        (3, Problem::ColourUnknown),
        (4, Problem::ColourUnknown),
        (5, Problem::LineUnparsed),
        (6, Problem::LineUnparsed),
    ];
    assert_eq!(found, expected);
}

#[test]
fn a_second_definition_is_left_out_and_named() {
    let t = ColourTable::read(
        b"0 !COLOUR A CODE 1 VALUE #000001 EDGE #000000\n0 !COLOUR B CODE 1 VALUE #000002 EDGE #000000\n",
    );
    assert_eq!(t.get(1).unwrap().name, "A");
    let problem = Problem::LineUnparsed;
    assert_eq!(t.diagnostics, [Diagnostic { line: 2, problem }]);
}

#[test]
fn a_colour_number_is_read_and_written_back() {
    for (text, colour, again) in [
        ("16", ColourRef::Main, "16"),
        ("24", ColourRef::Edge, "24"),
        ("0", ColourRef::Code(0), "0"),
        ("10047", ColourRef::Code(10047), "10047"),
        ("0x2008000", ColourRef::Direct(rgb("008000")), "0x2008000"),
        ("0x2ffa0b1", ColourRef::Direct(rgb("FFA0B1")), "0x2FFA0B1"),
        ("33554432", ColourRef::Code(33554432), "33554432"),
    ] {
        assert_eq!(ColourRef::parse(text), Some(colour), "{text}");
        assert_eq!(colour.to_string(), again);
        assert_eq!(ColourRef::parse(again), Some(colour));
    }
    for bad in [
        "",
        "-1",
        "+1",
        "1.0",
        "red",
        "0x",
        "0x10",
        "0x1B",
        "0x3000000",
        "0x2",
        "0x2+00000",
        "0x200000",
        "0x20000000",
        "0X2000000",
        "#FFFFFF",
        "99999999999",
    ] {
        assert_eq!(ColourRef::parse(bad), None, "{bad}");
    }
}

#[test]
fn a_line_takes_the_colour_in_use_its_edge_or_its_own() {
    let t = ColourTable::read(CONFIG);
    let wine = t.get(36).unwrap();
    let in_wine = |text| t.resolve(ColourRef::parse(text).unwrap(), wine);
    // 16 takes everything, the transparency too, and not the table's own entry for 16.
    assert_eq!(in_wine("16").as_ref(), Ok(wine));
    assert_eq!(in_wine("0").as_ref(), Ok(t.get(0).unwrap()));
    for (text, value) in [("24", "501010"), ("0x2008000", "008000")] {
        let c = in_wine(text).unwrap();
        assert_eq!((c.value, c.alpha), (rgb(value), 255), "{text}");
        assert_eq!((c.name.as_str(), c.edge), ("", rgb(value)));
    }
    assert_eq!(in_wine("7"), Err(Problem::ColourUnknown));
    assert_eq!(
        Problem::ColourUnknown.outcome_code(),
        "tidy.3dfigure/colour.unknown"
    );
}

/// On the real file, which is not in this repository:
/// `LDCONFIG=<LDConfig.ldr> cargo test -p tidy-3dfigure -- --ignored`
#[test]
#[ignore = "needs LDConfig.ldr"]
fn every_colour_of_the_official_file_is_read() {
    let bytes = std::fs::read(std::env::var("LDCONFIG").unwrap()).unwrap();
    let t = ColourTable::read(&bytes);
    assert_eq!(t.diagnostics, []);
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(t.iter().count(), text.matches("0 !COLOUR ").count());
}
