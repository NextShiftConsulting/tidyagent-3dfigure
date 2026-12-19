// SPDX-License-Identifier: Apache-2.0
use std::path::PathBuf;

use tidy_3dfigure::{Limits, Piece, Problem, Stop};
use tidy_3dfigure_fs::{LibraryError, PartsFolder};

/// A folder that is removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tidy-3dfigure-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn library(&self) -> PartsFolder {
        PartsFolder::new(&self.0, Limits::default())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const AT: &str = "1 16 0 0 0 1 0 0 0 1 0 0 0 1";

#[test]
fn parts_are_gathered_from_the_three_folders() {
    let f = Folder::new("three");
    f.file(
        "parts/cup.dat",
        &format!("0 Cup\n{AT} s\\Handle.DAT\n{AT} ring.dat\n{AT} gone.dat\n"),
    );
    f.file("parts/s/handle.dat", &format!("{AT} ring.dat\n"));
    f.file("p/ring.dat", "3 16 0 0 0 1 0 0 0 1 0\n");
    f.file("models/table.ldr", &format!("{AT} CUP.dat\n"));
    let table = f.library().gather("Table.ldr").unwrap();
    let names: Vec<_> = table.files.keys().map(String::as_str).collect();
    assert_eq!(names, ["cup.dat", "ring.dat", "s/handle.dat", "table.ldr"]);
    assert_eq!(table.top, "table.ldr");
    let d = &table.diagnostics[..];
    assert_eq!(d.len(), 1);
    assert_eq!((d[0].file.as_str(), d[0].diagnostic.line), ("cup.dat", 4));
    assert_eq!(d[0].diagnostic.problem, Problem::FileMissing);
    // The same, from bytes that are in no library.
    let same = f
        .library()
        .gather_from("mine", format!("{AT} cup.dat").as_bytes());
    assert_eq!(same.unwrap().files.len(), 4);
}

#[test]
fn parts_come_before_primitives_and_models() {
    let f = Folder::new("order");
    for (n, folder) in ["models", "p", "parts"].iter().enumerate() {
        f.file(&format!("{folder}/x.dat"), &n.to_string());
        let bytes = f.library().bytes_of("X.dat").unwrap();
        assert_eq!(bytes, Some(n.to_string().into_bytes()), "{folder}");
    }
}

fn code(e: &LibraryError) -> &'static str {
    assert!(e.to_string().contains(e.outcome_code()), "{e}");
    e.outcome_code().strip_prefix("tidy.3dfigure/").unwrap()
}

#[test]
fn a_name_that_leads_out_or_is_not_there_is_said() {
    let f = Folder::new("errors");
    f.file("secret.dat", "not in the library");
    let library = f.library();
    for name in ["../secret.dat", "/etc/hosts", ""] {
        let e = library.bytes_of(name).unwrap_err();
        assert!(matches!(e, LibraryError::NameRefused { .. }), "{e}");
        assert_eq!(code(&e), "file.name_refused");
    }
    assert!(library.gather("../secret.dat").is_err());
    assert_eq!(library.bytes_of("gone.dat").unwrap(), None);
    let e = library.gather("gone.dat").unwrap_err();
    assert!(matches!(e, LibraryError::NotFound { .. }) && e.to_string().contains("gone.dat"));
    assert_eq!(code(&e), "file.missing");
}

#[test]
fn what_is_not_a_file_is_not_there_and_the_next_folder_is_tried() {
    let f = Folder::new("not-files");
    f.file("parts/s/cup.dat", "0 Cup");
    f.file("parts/ring.dat/x", "");
    f.file("p/ring.dat", "0 Ring");
    let library = f.library();
    let long = "x".repeat(5000);
    // A folder, a file taken for a folder, and a name longer than any file's.
    for name in ["s", "s/cup.dat/x.dat", &long] {
        assert_eq!(library.bytes_of(name).unwrap(), None, "{name}");
        let used = format!("{AT} {name}\n3 16 0 0 0 1 0 0 0 1 0\n");
        let gathered = library.gather_from("mine", used.as_bytes()).unwrap();
        assert_eq!(
            gathered.diagnostics[0].diagnostic.problem,
            Problem::FileMissing
        );
        assert_eq!(gathered.files["mine"].pieces.len(), 1);
    }
    let ring = library.bytes_of("ring.dat").unwrap();
    assert_eq!(ring, Some(b"0 Ring".to_vec()));
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_not_called_missing() {
    use std::os::unix::fs::symlink;
    let f = Folder::new("loop");
    f.file("p/cup.dat", "0 Cup");
    f.file("parts/x.dat", "");
    // A link to itself: the file system can't say what it is.
    symlink("cup.dat", f.0.join("parts/cup.dat")).unwrap();
    let e = f.library().gather("cup.dat").unwrap_err();
    assert!(matches!(e, LibraryError::Unreadable { .. }), "{e}");
    assert!(e.to_string().contains("cup.dat"), "{e}");
    assert_eq!(code(&e), "file.unreadable");
}

/// With the engine's own test, this shows that the list has every code and no others.
#[test]
fn the_outcome_list_has_no_other_codes() {
    let listed = tidy_3dfigure::OUTCOMES_TOML.lines();
    let listed = listed.filter_map(|l| l.trim().strip_prefix("code = \"")?.strip_suffix('"'));
    let mut listed: Vec<&str> = listed.collect();
    listed.sort_unstable();
    let mut ours = [Problem::ALL_CODES, Stop::ALL_CODES, LibraryError::OWN_CODES].concat();
    ours.sort_unstable();
    assert_eq!(listed, ours);
}

#[test]
fn a_folder_that_is_not_there_is_said() {
    let library = PartsFolder::new("/no/such/library", Limits::default());
    let e = library.gather_from("mine", AT.replace("16", "1 x").as_bytes());
    assert!(e.is_ok(), "nothing was wanted from it");
    let e = library.gather_from("mine", format!("{AT} cup.dat").as_bytes());
    let e = e.unwrap_err();
    assert!(matches!(e, LibraryError::Unreadable { .. }) && e.to_string().contains("/no/such"));
    assert_eq!(code(&e), "file.unreadable");
}

#[cfg(unix)]
#[test]
fn a_link_may_not_lead_out_of_the_library() {
    use std::os::unix::fs::symlink;
    let (f, outside) = (Folder::new("links"), Folder::new("outside"));
    outside.file("secret.txt", "secret");
    f.file("parts/cup.dat", "0 Cup");
    symlink("cup.dat", f.0.join("parts/mug.dat")).unwrap();
    symlink(outside.0.join("secret.txt"), f.0.join("parts/out.dat")).unwrap();
    assert_eq!(
        f.library().bytes_of("mug.dat").unwrap(),
        Some(b"0 Cup".to_vec())
    );
    let e = f.library().bytes_of("out.dat").unwrap_err();
    assert!(matches!(e, LibraryError::OutsideLibrary { .. }), "{e}");
    assert!(e.to_string().contains("out.dat"), "{e}");
    assert_eq!(code(&e), "file.outside_library");
    // The library folder itself may be a link.
    symlink(&f.0, outside.0.join("library")).unwrap();
    let library = PartsFolder::new(outside.0.join("library"), Limits::default());
    assert!(library.bytes_of("cup.dat").unwrap().is_some());
}

#[test]
fn a_file_over_the_limit_is_not_read_to_its_end() {
    let f = Folder::new("large");
    f.file("parts/large.dat", &"0 x\n".repeat(100));
    let limits = Limits {
        bytes_per_file: 10,
        ..Limits::default()
    };
    let library = PartsFolder::new(&f.0, limits);
    assert_eq!(library.bytes_of("large.dat").unwrap().unwrap().len(), 11);
    let e = library.gather("large.dat").unwrap_err();
    assert_eq!(code(&e), "file.too_large");
}

#[test]
fn no_limit_on_bytes_reads_the_whole_file() {
    let f = Folder::new("no-limit");
    f.file("parts/cup.dat", "0 Cup");
    let limits = Limits {
        bytes_per_file: usize::MAX,
        bytes_in_all: usize::MAX,
        ..Limits::default()
    };
    let library = PartsFolder::new(&f.0, limits);
    let bytes = library.bytes_of("cup.dat").unwrap();
    assert_eq!(bytes, Some(b"0 Cup".to_vec()));
}

/// On a real library, which is not in this repository:
/// `LDRAW=<folder> cargo test --release -p tidy-3dfigure-fs -- --ignored --nocapture`
#[test]
#[ignore = "needs an unpacked LDraw library"]
fn every_part_of_the_official_library_is_gathered() {
    let root = PathBuf::from(std::env::var("LDRAW").unwrap());
    let library = PartsFolder::new(&root, Limits::default());
    let mut seen = [0u64; 5];
    let (mut parts, mut read) = (0u64, std::collections::BTreeSet::new());
    let mut problems = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(root.join("parts")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if !name.ends_with(".dat") {
            continue;
        }
        let part = library
            .gather(&name)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let found = part.diagnostics.iter();
        problems.extend(found.map(|d| (d.file.clone(), d.diagnostic.line, d.diagnostic.problem)));
        parts += 1;
        for (file, shape) in &part.files {
            if !read.insert(file.clone()) {
                continue;
            }
            for (_, piece) in &shape.pieces {
                let kind = match piece {
                    Piece::Smaller { .. } => 0,
                    Piece::Edge { .. } => 1,
                    Piece::Triangle { .. } => 2,
                    Piece::Quad { .. } => 3,
                    Piece::SometimesEdge { .. } => 4,
                    Piece::Facing(_) => continue,
                    _ => panic!("a new kind of piece"),
                };
                seen[kind] += 1;
            }
        }
    }
    println!(
        "{parts} parts, {} files, lines of type 1 to 5: {seen:?}",
        read.len()
    );
    assert!(parts > 0);
    // The one file of the library that breaks a rule: its `0 BFC CERTIFY CCW` comes after its
    // first part line, so it is not certified.
    let known = ("3069bp1d.dat".to_string(), 15, Problem::LineUnparsed);
    assert_eq!(problems.into_iter().collect::<Vec<_>>(), [known]);
}

/// Every part of the official library as one figure of triangles, and the checks of the BFC rules
/// on real parts. Run as the test above.
#[test]
#[ignore = "needs an unpacked LDraw library"]
fn every_part_of_the_official_library_is_put_together() {
    use tidy_3dfigure::{ColourRef, ColourTable, Flat, FlatTriangle};
    let root = PathBuf::from(std::env::var("LDRAW").unwrap());
    let library = PartsFolder::new(&root, Limits::default());
    let colours = ColourTable::read(&std::fs::read(root.join("LDConfig.ldr")).unwrap());
    let flat = |name: &str| {
        let part = library.gather(name).unwrap();
        Flat::read(&part, &colours, ColourRef::InUse, &Limits::default())
            .unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    // Twice the volume under the one-sided triangles, seen from the origin: positive when they
    // face out.
    let volume = |triangles: &[FlatTriangle]| -> f64 {
        let one_sided = triangles.iter().filter(|t| t.one_sided);
        one_sided
            .map(|t| {
                let [a, b, c] = t.corners;
                a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0])
            })
            .sum()
    };
    // (a) The right arm is the left arm mirrored in x, with each triangle turned round.
    let key = |t: &FlatTriangle| {
        let round = |p: [f64; 3]| p.map(|v| (v * 1e6).round() as i64);
        (t.corners.map(round), t.colour, t.one_sided)
    };
    let mut right: Vec<_> = flat("3819.dat").triangles.iter().map(key).collect();
    let mut left: Vec<_> = flat("3818.dat")
        .triangles
        .iter()
        .map(|t| {
            let m = |p: [f64; 3]| [-p[0], p[1], p[2]];
            let [a, b, c] = t.corners;
            key(&FlatTriangle {
                corners: [m(a), m(c), m(b)],
                ..t.clone()
            })
        })
        .collect();
    right.sort();
    left.sort();
    assert!(!right.is_empty());
    assert_eq!(right, left);
    // (b) The arm's part that is turned inside out and mirrored (lines 39 and 40) faces out.
    let s01 = flat("s/3818s01.dat");
    assert!(volume(&s01.triangles) > 0.0, "{}", volume(&s01.triangles));
    // (c) The same part gives the same figure twice.
    assert_eq!(flat("3818.dat"), flat("3818.dat"));

    let (mut parts, mut triangles, mut most) = (0, 0, (0, String::new()));
    let (mut outward, mut inward, mut both_sides) = (0, Vec::new(), 0u64);
    let mut problems = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(root.join("parts")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if !name.ends_with(".dat") {
            continue;
        }
        let part = flat(&name);
        parts += 1;
        triangles += part.triangles.len();
        if part.pieces_placed > most.0 {
            most = (part.pieces_placed, name.clone());
        }
        both_sides += part.triangles.iter().filter(|t| !t.one_sided).count() as u64;
        let v = volume(&part.triangles);
        if v > 0.0 {
            outward += 1;
        } else if v < 0.0 {
            inward.push(name.clone());
        }
        for d in &part.diagnostics {
            *problems
                .entry(d.diagnostic.problem.outcome_code())
                .or_insert(0) += 1;
        }
    }
    println!(
        "{parts} parts, {triangles} triangles, {both_sides} seen from both sides; \
         volume outward {outward}, inward {}; most pieces placed {most:?}; {problems:?}\n\
         inward: {inward:?}",
        inward.len()
    );
    assert!(outward > 50 * inward.len());
}

/// The trial torso of NEX-324, item 3, on the pinned library tree `73a767c0…` (checksum recipe in
/// minifig-vision `data/ldraw-001/README.md`). Run as the tests above. Gathering and flattening
/// twice in colour 4 gives the same figure, and its debug bytes match a hash written here, so a
/// run in another process or on another machine can be compared too.
#[test]
#[ignore = "needs an unpacked LDraw library"]
fn the_trial_torso_gives_the_same_bytes_every_time() {
    use tidy_3dfigure::{ColourRef, ColourTable, Flat};
    let root = PathBuf::from(std::env::var("LDRAW").unwrap());
    let library = PartsFolder::new(&root, Limits::default());
    let colours = ColourTable::read(&std::fs::read(root.join("LDConfig.ldr")).unwrap());
    let flat = || {
        let part = library.gather("76382p00.dat").unwrap();
        Flat::read(&part, &colours, ColourRef::Listed(4), &Limits::default()).unwrap()
    };
    let (first, second) = (flat(), flat());
    assert_eq!(first, second);
    let bytes = format!("{first:?}").into_bytes();
    assert_eq!(bytes, format!("{second:?}").into_bytes());
    // FNV-1a, 64 bits: enough to compare runs, with no dependency.
    let fnv = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    });
    println!(
        "76382p00 in colour 4: {} triangles, {} debug bytes, fnv1a64 {fnv:016x}",
        first.triangles.len(),
        bytes.len()
    );
    assert_eq!(first.triangles.len(), 1824);
    assert!(first.triangles.iter().all(|t| t.one_sided));
    assert_eq!(bytes.len(), 361_818);
    assert_eq!(fnv, FNV_76382P00);
}

const FNV_76382P00: u64 = 0x799e_b980_698d_a92f;
