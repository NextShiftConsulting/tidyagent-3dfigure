// SPDX-License-Identifier: Apache-2.0
use std::collections::BTreeMap;

use tidy_3dfigure::{GatheredParts, Gathering, Limits, Problem, Stop};

/// A file made of the named ones, one on each line, and one triangle.
fn made_of(names: &str) -> String {
    let line = |n: &str| format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {n}\n");
    let smaller: String = names.split_whitespace().map(line).collect();
    smaller + "3 16 0 0 0 1 0 0 0 1 0\n"
}

/// What the first file is made of, and the names it asked for.
fn gather(files: &[(&str, &str)], limits: Limits) -> Result<(GatheredParts, Vec<String>), Stop> {
    let library: BTreeMap<_, _> = files.iter().map(|(n, of)| (*n, made_of(of))).collect();
    let mut asked = Vec::new();
    let mut g = Gathering::start(files[0].0, library[files[0].0].as_bytes(), limits)?;
    while let Some(name) = g.wanted() {
        g.give(&name, library.get(name.as_str()).map(String::as_bytes))?;
        asked.push(name);
    }
    Ok((g.finish()?, asked))
}

fn problems(gathered: &GatheredParts) -> Vec<(&str, usize, Problem)> {
    let all = gathered.diagnostics.iter();
    all.map(|d| (d.file.as_str(), d.diagnostic.line, d.diagnostic.problem))
        .collect()
}

#[test]
fn each_file_is_asked_for_once_in_any_spelling() {
    let files = [
        ("top", "B.dat s\\C.dat b.DAT"),
        ("b.dat", "S/c.dat"),
        ("s/c.dat", ""),
    ];
    let (gathered, asked) = gather(&files, Limits::default()).unwrap();
    assert_eq!(asked, ["b.dat", "s/c.dat"]);
    assert_eq!(gathered.top, "top");
    let sizes: Vec<_> = gathered
        .files
        .iter()
        .map(|(n, p)| (n.as_str(), p.pieces.len()))
        .collect();
    assert_eq!(sizes, [("b.dat", 2), ("s/c.dat", 1), ("top", 4)]);
    assert_eq!(gathered.diagnostics, []);
}

#[test]
fn a_missing_file_is_named_where_it_is_used_and_the_rest_stays() {
    let files = [("top", "b gone"), ("b", "gone")];
    let (gathered, _) = gather(&files, Limits::default()).unwrap();
    let missing = Problem::FileMissing;
    assert_eq!(
        problems(&gathered),
        [("b", 1, missing), ("top", 2, missing)]
    );
    let lines: Vec<_> = gathered.files["top"]
        .pieces
        .iter()
        .map(|(line, _)| *line)
        .collect();
    assert_eq!(lines, [1, 3]);
    assert!(!gathered.files.contains_key("gone"));
    // Not answered at all is the same as not there.
    let g = Gathering::start("top", made_of("b").as_bytes(), Limits::default()).unwrap();
    assert_eq!(problems(&g.finish().unwrap()), [("top", 1, missing)]);
}

#[test]
fn a_file_cannot_be_made_of_itself() {
    let inside = Problem::FileInItself;
    let (gathered, asked) = gather(&[("top", "top")], Limits::default()).unwrap();
    assert_eq!(
        (problems(&gathered), asked.len()),
        (vec![("top", 1, inside)], 0)
    );
    // Through two others. The way in stays, and only the step back is left out.
    let files = [("top", "a"), ("a", "b"), ("b", "c a"), ("c", "")];
    let (gathered, _) = gather(&files, Limits::default()).unwrap();
    assert_eq!(problems(&gathered), [("b", 2, inside)]);
    assert_eq!(gathered.files["a"].pieces.len(), 2);
    // Used twice, side by side, is not inside itself.
    let files = [("top", "a b"), ("a", "c"), ("b", "c"), ("c", "")];
    assert_eq!(gather(&files, Limits::default()).unwrap().0.diagnostics, []);
}

#[test]
fn over_a_limit_there_is_no_result() {
    let files = [("top", "a b"), ("a", ""), ("b", "c"), ("c", "")];
    let code = |change: fn(&mut Limits)| {
        let mut limits = Limits {
            files: 4,
            levels: 3,
            bytes_per_file: 85,
            bytes_in_all: 85 + 23 + 54 + 23,
            lines_per_file: 3,
            pieces_placed: 0,
        };
        change(&mut limits);
        gather(&files, limits).map_err(|stop| (stop.outcome_code(), stop.to_string()))
    };
    assert!(code(|_| {}).is_ok());
    let stopped = |change, end: &str, words: &str| {
        let (found, text) = code(change).unwrap_err();
        assert_eq!(found, format!("tidy.3dfigure/{end}"));
        assert!(text.contains(words) && text.contains(end), "{text}");
    };
    stopped(|l| l.files = 3, "file.too_many", "3");
    // A missing file counts too.
    let limits = Limits {
        files: 2,
        ..Limits::default()
    };
    assert!(gather(&[("top", "gone")], limits).is_ok());
    assert!(gather(&[("top", "gone lost")], limits).is_err());
    stopped(|l| l.levels = 2, "file.too_deep", "c");
    stopped(|l| l.bytes_per_file = 84, "file.too_large", "top");
    stopped(|l| l.bytes_in_all -= 1, "file.too_many_bytes", "c");
    stopped(|l| l.lines_per_file = 2, "file.too_long", "top");
}

#[test]
fn the_longest_way_down_counts_and_not_the_first() {
    // d is reached straight from the top first, and then through a and b.
    let files = [
        ("top", "d a"),
        ("d", "e"),
        ("e", ""),
        ("a", "b"),
        ("b", "d"),
    ];
    let with = |levels| Limits {
        levels,
        ..Limits::default()
    };
    assert!(gather(&files, with(5)).is_ok());
    let stop = gather(&files, with(4)).unwrap_err();
    assert!(matches!(stop, Stop::TooManyLevels { limit: 4, .. }));
    // x is met first near the top and then lower down, and has three levels: by its first part and
    // not its last, or through a part that was met before.
    for (top, x) in [("x a", "y w"), ("y x a", "y")] {
        let files = [
            ("top", top),
            ("x", x),
            ("y", "z"),
            ("z", ""),
            ("w", ""),
            ("a", "b"),
            ("b", "x"),
        ];
        assert!(gather(&files, with(6)).is_ok(), "{x}");
        assert!(gather(&files, with(5)).is_err(), "{x}");
    }
}

#[test]
fn problems_are_in_the_order_of_the_lines() {
    let at = "1 16 0 0 0 1 0 0 0 1 0 0 0 1";
    let text = format!("{at} gone\nnonsense\n{at} gone too\n");
    let gathered = Gathering::start("top", text.as_bytes(), Limits::default());
    let gathered = gathered.unwrap().finish().unwrap();
    let (missing, bad) = (Problem::FileMissing, Problem::LineUnparsed);
    let expected = [("top", 1, missing), ("top", 2, bad), ("top", 3, missing)];
    assert_eq!(problems(&gathered), expected);
}

#[test]
fn the_limits_by_default() {
    let limits = Limits {
        bytes_per_file: 8_388_608,
        bytes_in_all: 67_108_864,
        lines_per_file: 200_000,
        files: 20_000,
        levels: 32,
        pieces_placed: 10_000_000,
    };
    assert_eq!(Limits::default(), limits);
    let large = vec![b' '; 9 << 20];
    let stop = Gathering::start("top", &large, Limits::default()).unwrap_err();
    assert!(matches!(stop, Stop::FileTooLarge { .. }));
}

#[test]
fn a_file_that_is_not_wanted_is_refused() {
    let mut g = Gathering::start("top", made_of("B.dat").as_bytes(), Limits::default()).unwrap();
    // Another spelling, or a name nobody uses, would never be walked.
    for name in ["B.dat", "other"] {
        let stop = g.give(name, Some(b"")).unwrap_err();
        assert_eq!(stop.outcome_code(), "tidy.3dfigure/file.not_wanted");
        assert!(stop.to_string().contains(name));
    }
    g.give("b.dat", None).unwrap();
    let again = g.give("b.dat", Some(b"")).unwrap_err();
    assert!(matches!(again, Stop::NotWanted { .. }));
    let gathered = g.finish().unwrap();
    assert_eq!(gathered.files.len(), 1);
    assert_eq!(problems(&gathered), [("top", 1, Problem::FileMissing)]);
}

#[test]
fn the_top_is_known_by_any_spelling_of_its_name() {
    let text = made_of("cup.ldr");
    let g = Gathering::start("Cup.LDR", text.as_bytes(), Limits::default()).unwrap();
    assert_eq!(g.wanted(), None);
    let gathered = g.finish().unwrap();
    assert_eq!(gathered.top, "cup.ldr");
    assert_eq!(problems(&gathered), [("cup.ldr", 1, Problem::FileInItself)]);
    // A name that no library has stays as it is.
    let g = Gathering::start("/Desk/Cup.ldr", b"", Limits::default()).unwrap();
    assert_eq!(g.finish().unwrap().top, "/Desk/Cup.ldr");
}

#[test]
fn a_high_limit_on_levels_does_not_use_up_the_stack() {
    let limits = Limits {
        files: usize::MAX,
        levels: usize::MAX,
        ..Limits::default()
    };
    let mut g = Gathering::start("0", made_of("1").as_bytes(), limits).unwrap();
    for n in 1..50_000 {
        let next = made_of(&(n + 1).to_string());
        g.give(&n.to_string(), Some(next.as_bytes())).unwrap();
    }
    let gathered = g.finish().unwrap();
    let last = [("49999", 1, Problem::FileMissing)];
    assert_eq!(problems(&gathered), last);
}
