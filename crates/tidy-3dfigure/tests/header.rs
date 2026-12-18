// SPDX-License-Identifier: Apache-2.0
use tidy_3dfigure::{Diagnostic, PartLabel, Problem, Stop};

#[test]
fn keywords_are_read_from_every_line_up_to_the_geometry() {
    let h = PartLabel::read(
        b"\xef\xbb\xbf0 Test Head with Smile Print\r\n0 Name: test01.dat\r\n\r\n\
          0 !KEYWORDS Set 1, Space,\r\n0 !KEYWORDS SiteB 123x45b, SiteA 123x45a\r\n\
          1 16 0 0 0\r\n0 !KEYWORDS SiteA late\r\n",
    );
    assert_eq!(h.description, "Test Head with Smile Print");
    let words = ["Set 1", "Space", "SiteB 123x45b", "SiteA 123x45a"];
    assert_eq!(h.keywords, words);
    assert_eq!(h.numbers("SiteA").collect::<Vec<_>>(), ["123x45a"]);
    assert_eq!(h.numbers("siteb").collect::<Vec<_>>(), ["123x45b"]);
    assert_eq!(h.diagnostics, []);
}

#[test]
fn only_the_keywords_command_itself_gives_keywords() {
    let h = PartLabel::read(
        b"0 x\n0 !KEYWORDS_EXTRA SiteA 1\n0 !KEYWORDSX SiteA 2\n0 !KEYWORDS\n0 !KEYWORDS\tSiteA 3\n",
    );
    assert_eq!(h.keywords, ["SiteA 3"]);
    assert_eq!(h.diagnostics, []);
}

#[test]
fn a_number_is_found_behind_other_words_and_in_capitals() {
    let h = PartLabel::read(b"0 x\n0 !KEYWORDS Set 9 SITEA 123X46, SiteA, sitea 2 3");
    assert_eq!(h.numbers("SiteA").collect::<Vec<_>>(), ["123X46", "2"]);
}

#[test]
fn bad_files_are_read_as_far_as_they_go() {
    let empty = PartLabel::read(b"");
    assert_eq!((empty.description.as_str(), empty.keywords.len()), ("", 0));
    // Bytes that are not text, and a line of no known kind, do not stop the reading.
    let h = PartLabel::read(b"0 Caf\xe9\r\n\r\nnonsense\r\n0 !KEYWORDS SiteA 2\n");
    let problem = |line, problem| Diagnostic { line, problem };
    let both = [
        problem(1, Problem::NotUtf8),
        problem(3, Problem::LineUnparsed),
    ];
    assert_eq!(h.diagnostics, both);
    assert_eq!(h.description, "Caf\u{fffd}");
    assert_eq!(h.numbers("SiteA").collect::<Vec<_>>(), ["2"]);
    // Geometry first: there is no header.
    assert_eq!(
        PartLabel::read(b"1 16 0 0 0\n0 !KEYWORDS SiteA 2")
            .keywords
            .len(),
        0
    );
}

#[test]
fn problems_after_the_header_are_not_the_headers() {
    let h = PartLabel::read(b"0 x\n  1 16 0 0 0\nnonsense \xe9\n");
    assert_eq!(h.diagnostics, []);
    // One line can have both problems.
    let problems = PartLabel::read(b"\xe9").diagnostics;
    let problems: Vec<_> = problems.iter().map(|d| (d.line, d.problem)).collect();
    assert_eq!(
        problems,
        [(1, Problem::NotUtf8), (1, Problem::LineUnparsed)]
    );
}

/// `outcomes.toml` lists every code this crate gives. That it lists no others is checked in
/// tidy-3dfigure-fs, whose codes it has too. Checked here with no dependency; the full outcome-list
/// check runs where that crate is available.
#[test]
fn the_outcome_list_covers_every_code() {
    let text = tidy_3dfigure::OUTCOMES_TOML;
    let listed: Vec<&str> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("code = \""))
        .filter_map(|l| l.strip_suffix('"'))
        .collect();
    for code in [Problem::ALL_CODES, Stop::ALL_CODES].concat() {
        assert!(listed.contains(&code), "{code}");
    }
    assert!(text
        .lines()
        .any(|l| l.trim() == "program = \"tidy.3dfigure\""));
    let all = [
        Problem::NotUtf8,
        Problem::LineUnparsed,
        Problem::ColourUnknown,
        Problem::FileMissing,
        Problem::FileInItself,
        Problem::NameRefused,
        Problem::ManyInOne,
        Problem::InvertNextUnused,
        Problem::MatrixSingular,
        Problem::BfcUncertified,
        Problem::EdgeDropped,
    ];
    let codes = all.map(Problem::outcome_code);
    assert_eq!(codes, Problem::ALL_CODES);
}
