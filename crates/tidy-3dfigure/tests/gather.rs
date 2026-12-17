// SPDX-License-Identifier: Apache-2.0
use std::collections::BTreeMap;

use tidy_3dfigure::{GatheredModel, Gathering, Limits, Problem, Stop};

/// A file made of the named ones, one on each line, and one triangle.
fn made_of(names: &str) -> String {
    let line = |n: &str| format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {n}\n");
    let smaller: String = names.split_whitespace().map(line).collect();
    smaller + "3 16 0 0 0 1 0 0 0 1 0\n"
}

/// The model of the first file, and the names it asked for.
fn gather(files: &[(&str, &str)], limits: Limits) -> Result<(GatheredModel, Vec<String>), Stop> {
    let library: BTreeMap<_, _> = files.iter().map(|(n, of)| (*n, made_of(of))).collect();
    let mut asked = Vec::new();
    let mut g = Gathering::start(files[0].0, library[files[0].0].as_bytes(), limits)?;
    while let Some(name) = g.wanted() {
        g.give(&name, library.get(name.as_str()).map(String::as_bytes))?;
        asked.push(name);
    }
    Ok((g.finish()?, asked))
}

fn problems(model: &GatheredModel) -> Vec<(&str, usize, Problem)> {
    let all = model.diagnostics.iter();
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
    let (model, asked) = gather(&files, Limits::default()).unwrap();
    assert_eq!(asked, ["b.dat", "s/c.dat"]);
    assert_eq!(model.top, "top");
    let sizes: Vec<_> = model
        .files
        .iter()
        .map(|(n, p)| (n.as_str(), p.len()))
        .collect();
    assert_eq!(sizes, [("b.dat", 2), ("s/c.dat", 1), ("top", 4)]);
    assert_eq!(model.diagnostics, []);
}

#[test]
fn a_missing_file_is_named_where_it_is_used_and_the_rest_stays() {
    let files = [("top", "b gone"), ("b", "gone")];
    let (model, _) = gather(&files, Limits::default()).unwrap();
    let missing = Problem::FileMissing;
    assert_eq!(problems(&model), [("b", 1, missing), ("top", 2, missing)]);
    let lines: Vec<_> = model.files["top"].iter().map(|(line, _)| *line).collect();
    assert_eq!(lines, [1, 3]);
    assert!(!model.files.contains_key("gone"));
    // Not answered at all is the same as not there.
    let g = Gathering::start("top", made_of("b").as_bytes(), Limits::default()).unwrap();
    assert_eq!(problems(&g.finish().unwrap()), [("top", 1, missing)]);
}

#[test]
fn a_file_cannot_be_made_of_itself() {
    let inside = Problem::FileInItself;
    let (model, asked) = gather(&[("top", "top")], Limits::default()).unwrap();
    assert_eq!(
        (problems(&model), asked.len()),
        (vec![("top", 1, inside)], 0)
    );
    // Through two others. The way in stays, and only the step back is left out.
    let files = [("top", "a"), ("a", "b"), ("b", "c a"), ("c", "")];
    let (model, _) = gather(&files, Limits::default()).unwrap();
    assert_eq!(problems(&model), [("b", 2, inside)]);
    assert_eq!(model.files["a"].len(), 2);
    // Used twice, side by side, is not inside itself.
    let files = [("top", "a b"), ("a", "c"), ("b", "c"), ("c", "")];
    assert_eq!(gather(&files, Limits::default()).unwrap().0.diagnostics, []);
}

#[test]
fn over_a_limit_there_is_no_model() {
    let files = [("top", "a b"), ("a", ""), ("b", "c"), ("c", "")];
    let code = |change: fn(&mut Limits)| {
        let mut limits = Limits {
            files: 4,
            levels: 3,
            bytes_per_file: 85,
            lines_per_file: 3,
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
    stopped(|l| l.files = 3, "model.too_many_files", "3");
    // A missing file counts too.
    let limits = Limits {
        files: 2,
        ..Limits::default()
    };
    assert!(gather(&[("top", "gone")], limits).is_ok());
    assert!(gather(&[("top", "gone lost")], limits).is_err());
    stopped(|l| l.levels = 2, "model.too_many_levels", "c");
    stopped(|l| l.bytes_per_file = 84, "file.too_large", "top");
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
    // What is under x counts by its deepest part, not its last, when x comes back lower down.
    let files = [
        ("top", "x a"),
        ("x", "y z"),
        ("y", "z"),
        ("z", ""),
        ("a", "b"),
        ("b", "x"),
    ];
    assert!(gather(&files, with(6)).is_ok());
    assert!(gather(&files, with(5)).is_err());
}

#[test]
fn problems_are_in_the_order_of_the_lines() {
    let at = "1 16 0 0 0 1 0 0 0 1 0 0 0 1";
    let text = format!("{at} gone\nnonsense\n{at} gone too\n");
    let model = Gathering::start("top", text.as_bytes(), Limits::default());
    let model = model.unwrap().finish().unwrap();
    let (missing, bad) = (Problem::FileMissing, Problem::LineUnparsed);
    let expected = [("top", 1, missing), ("top", 2, bad), ("top", 3, missing)];
    assert_eq!(problems(&model), expected);
}
