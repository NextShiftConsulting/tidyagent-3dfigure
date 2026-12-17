// SPDX-License-Identifier: Apache-2.0
use tidy_3dfigure::{Colour, ColourRef, ColourTable, Diagnostic, Problem, Rgb, SurfaceLook};

fn rgb(hex: &str) -> Rgb {
    let n = u32::from_str_radix(hex, 16).unwrap().to_be_bytes();
    Rgb([n[1], n[2], n[3]])
}

/// Made up: no number or RGB here is in LDraw's own list, except 16, which the format defines.
const CONFIG: &[u8] = b"0 A made-up colour list\r\n\
    0                    // A comment\r\n\
    0 !COLOUR Ink  CODE   601   VALUE #102030   EDGE #A0B0C0\r\n\
    \r\n\
    0 !COLOUR Jade_Glass CODE 602 VALUE #20A070 EDGE #105038 ALPHA 100 \r\n\
    0 !COLOUR Lamp CODE 603 VALUE #C0D0E0 EDGE #708090 ALPHA 250 LUMINANCE 20\r\n\
    0 !colour Mirror code 604 edge 0x505050 value 0xc0c0c0 chrome\r\n\
    0 !COLOUR Grit CODE 605 VALUE #304050 EDGE 601 MATERIAL SPECKLE VALUE #909090 FRACTION 0.3\r\n\
    0 !COLOUR In_Use CODE 16 VALUE #E0E0E0 EDGE #404040\r\n\
    1 16 0 0 0 1 0 0 0 1 0 0 0 1 test01.dat\r\n";

#[test]
fn the_parts_of_a_definition_are_read() {
    let t = ColourTable::read(CONFIG);
    assert_eq!(t.diagnostics, []);
    let codes: Vec<u32> = t.iter().map(|(code, _)| code).collect();
    assert_eq!(codes, [16, 601, 602, 603, 604, 605]);
    let ink = Colour {
        name: "Ink".into(),
        value: rgb("102030"),
        edge: rgb("A0B0C0"),
        alpha: 255,
        luminance: 0,
        surface: SurfaceLook::Plain,
    };
    assert_eq!(t.get(601), Some(&ink));
    assert_eq!(t.get(602).unwrap().alpha, 100);
    let lamp = t.get(603).unwrap();
    assert_eq!((lamp.alpha, lamp.luminance), (250, 20));
    // Small letters, another order, and the other way to write RGB.
    let mirror = t.get(604).unwrap();
    assert_eq!((mirror.value, mirror.edge), (rgb("C0C0C0"), rgb("505050")));
    assert_eq!(mirror.surface, SurfaceLook::Chrome);
    // A material has a VALUE of its own, and an edge can be the number of another colour.
    let grit = t.get(605).unwrap();
    assert_eq!((grit.value, grit.edge), (rgb("304050"), rgb("102030")));
    let words = "SPECKLE VALUE #909090 FRACTION 0.3".to_string();
    assert_eq!(grit.surface, SurfaceLook::Material(words));
}

#[test]
fn every_surface_has_its_own_word() {
    let surface = |word: &str| {
        let line = format!("0 !COLOUR A CODE 701 VALUE #010203 EDGE #010203 {word}");
        let t = ColourTable::read(line.as_bytes());
        t.get(701).map(|c| c.surface.clone())
    };
    assert_eq!(surface("CHROME"), Some(SurfaceLook::Chrome));
    assert_eq!(surface("PEARLESCENT"), Some(SurfaceLook::Pearlescent));
    assert_eq!(surface("RUBBER"), Some(SurfaceLook::Rubber));
    assert_eq!(surface("MATTE_METALLIC"), Some(SurfaceLook::MatteMetallic));
    assert_eq!(surface("METAL"), Some(SurfaceLook::Metal));
    assert_eq!(surface("SHINY"), None);
}

#[test]
fn a_definition_that_cannot_be_read_gives_no_colour_and_is_named() {
    for bad in [
        "",
        "A",
        "A VALUE #010203 EDGE #010203",
        "A CODE 701 EDGE #010203",
        "A CODE 701 VALUE #010203",
        "A CODE +701 VALUE #010203 EDGE #010203",
        "A CODE 701 VALUE 010203 EDGE #010203",
        "A CODE 701 VALUE #01020 EDGE #010203",
        "A CODE 701 VALUE #+01020 EDGE #010203",
        "A CODE 701 VALUE #010203 EDGE x",
        "A CODE 701 VALUE #010203 EDGE #010203 ALPHA 256",
        "A CODE 701 VALUE #010203 EDGE #010203 ALPHA",
        "A CODE 701 CODE 702 VALUE #010203 EDGE #010203",
        "A CODE 701 VALUE #010203 EDGE #010203 CHROME METAL",
        "A CODE 701 VALUE #010203 EDGE #010203 MATERIAL",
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
          0 !COLOUR A CODE 701 VALUE #010203 EDGE 0x1\n\
          0 !COLOUR B CODE 702 VALUE 0X010203 EDGE #010203\n",
    );
    assert_eq!(t.iter().count(), 0);
    let found: Vec<_> = t.diagnostics.iter().map(|d| (d.line, d.problem)).collect();
    let expected = [
        (1, Problem::LineUnparsed),
        (2, Problem::NotUtf8),
        (3, Problem::LineUnparsed),
        (4, Problem::LineUnparsed),
    ];
    assert_eq!(found, expected);
}

/// Not even when 16 and 24 are defined, and no other colour takes the place of a missing one.
#[test]
fn an_edge_that_names_no_colour_of_the_list_is_an_unknown_colour() {
    for edge in ["799", "16", "24"] {
        let text = format!(
            "0 !COLOUR In_Use CODE 16 VALUE #E0E0E0 EDGE #404040\n\
             0 !COLOUR Its_Edge CODE 24 VALUE #E1E1E1 EDGE #404040\n\
             0 !COLOUR A CODE 701 VALUE #010203 EDGE {edge}\n"
        );
        let t = ColourTable::read(text.as_bytes());
        assert_eq!(t.get(701), None, "{edge}");
        let problem = Problem::ColourUnknown;
        assert_eq!(t.diagnostics, [Diagnostic { line: 3, problem }], "{edge}");
    }
}

#[test]
fn a_second_definition_is_left_out_and_named() {
    let t = ColourTable::read(
        b"0 !COLOUR A CODE 701 VALUE #010204 EDGE #010203\n0 !COLOUR B CODE 701 VALUE #010205 EDGE #010203\n",
    );
    assert_eq!(t.get(701).unwrap().name, "A");
    let problem = Problem::LineUnparsed;
    assert_eq!(t.diagnostics, [Diagnostic { line: 2, problem }]);
}

#[test]
fn a_colour_number_is_read_and_written_back() {
    for (text, colour, again) in [
        ("16", ColourRef::InUse, "16"),
        ("24", ColourRef::InUseEdge, "24"),
        ("0", ColourRef::Listed(0), "0"),
        ("12345", ColourRef::Listed(12345), "12345"),
        ("0x2008000", ColourRef::Given(rgb("008000")), "0x2008000"),
        ("0x2ffa0b1", ColourRef::Given(rgb("FFA0B1")), "0x2FFA0B1"),
        ("33554432", ColourRef::Listed(33554432), "33554432"),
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
        "#A1B2C3",
        "99999999999",
    ] {
        assert_eq!(ColourRef::parse(bad), None, "{bad}");
    }
}

#[test]
fn a_line_takes_the_colour_in_use_its_edge_or_its_own() {
    let t = ColourTable::read(CONFIG);
    let jade = t.get(602).unwrap();
    let in_jade = |text| t.colour_for(ColourRef::parse(text).unwrap(), jade);
    // 16 takes everything, the transparency too, and not the table's own entry for 16.
    assert_eq!(in_jade("16").as_ref(), Ok(jade));
    assert_eq!(in_jade("601").as_ref(), Ok(t.get(601).unwrap()));
    for (text, value) in [("24", "105038"), ("0x2123456", "123456")] {
        let c = in_jade(text).unwrap();
        assert_eq!((c.value, c.alpha), (rgb(value), 255), "{text}");
        assert_eq!((c.name.as_str(), c.edge), ("", rgb(value)));
    }
    assert_eq!(in_jade("799"), Err(Problem::ColourUnknown));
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
