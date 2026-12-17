// SPDX-License-Identifier: Apache-2.0
use std::path::PathBuf;

use tidy_3dfigure::{Limits, Piece, Problem};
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
fn a_model_is_gathered_from_the_three_folders() {
    let f = Folder::new("three");
    f.file(
        "parts/cup.dat",
        &format!("0 Cup\n{AT} s\\Handle.DAT\n{AT} ring.dat\n{AT} gone.dat\n"),
    );
    f.file("parts/s/handle.dat", &format!("{AT} ring.dat\n"));
    f.file("p/ring.dat", "3 16 0 0 0 1 0 0 0 1 0\n");
    f.file("models/table.ldr", &format!("{AT} CUP.dat\n"));
    let model = f.library().model("Table.ldr").unwrap();
    let names: Vec<_> = model.files.keys().map(String::as_str).collect();
    assert_eq!(names, ["cup.dat", "ring.dat", "s/handle.dat", "table.ldr"]);
    assert_eq!(model.top, "table.ldr");
    let d = &model.diagnostics[..];
    assert_eq!(d.len(), 1);
    assert_eq!((d[0].file.as_str(), d[0].diagnostic.line), ("cup.dat", 4));
    assert_eq!(d[0].diagnostic.problem, Problem::FileMissing);
    // The same, from bytes that are in no library.
    let same = f
        .library()
        .model_from("mine", format!("{AT} cup.dat").as_bytes());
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

#[test]
fn what_cannot_be_opened_is_said() {
    let f = Folder::new("errors");
    f.file("secret.dat", "not in the library");
    f.file("parts/folder.dat/x", "");
    let library = f.library();
    for name in ["../secret.dat", "/etc/hosts", ""] {
        let e = library.bytes_of(name).unwrap_err();
        assert!(matches!(e, LibraryError::NameRefused { .. }), "{e}");
    }
    assert_eq!(library.bytes_of("gone.dat").unwrap(), None);
    let e = library.model("gone.dat").unwrap_err();
    assert!(matches!(e, LibraryError::NotFound { .. }) && e.to_string().contains("gone.dat"));
    let e = library.bytes_of("folder.dat").unwrap_err();
    assert!(
        e.to_string().contains("not a file inside the library"),
        "{e}"
    );
    assert!(matches!(e, LibraryError::Unreadable { .. }) && e.to_string().contains("folder.dat"));
}

#[test]
fn a_folder_that_is_not_there_is_said() {
    let library = PartsFolder::new("/no/such/library", Limits::default());
    let e = library.model_from("mine", AT.replace("16", "1 x").as_bytes());
    assert!(e.is_ok(), "nothing was wanted from it");
    let e = library.model_from("mine", format!("{AT} cup.dat").as_bytes());
    let e = e.unwrap_err();
    assert!(matches!(e, LibraryError::Unreadable { .. }) && e.to_string().contains("/no/such"));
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
    assert!(matches!(e, LibraryError::Unreadable { .. }), "{e}");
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
    let e = library.model("large.dat").unwrap_err();
    assert!(
        e.to_string().contains("tidy.3dfigure/file.too_large"),
        "{e}"
    );
}

/// On a real library, which is not in this repository:
/// `LDRAW=<folder> cargo test --release -p tidy-3dfigure-fs -- --ignored --nocapture`
#[test]
#[ignore = "needs an unpacked LDraw library"]
fn every_part_of_the_official_library_is_gathered() {
    let root = PathBuf::from(std::env::var("LDRAW").unwrap());
    let library = PartsFolder::new(&root, Limits::default());
    let mut seen = [0u64; 5];
    let (mut models, mut read) = (0u64, std::collections::BTreeSet::new());
    for entry in std::fs::read_dir(root.join("parts")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if !name.ends_with(".dat") {
            continue;
        }
        let model = library
            .model(&name)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(model.diagnostics, [], "{name}");
        models += 1;
        for (file, pieces) in &model.files {
            if !read.insert(file.clone()) {
                continue;
            }
            for (_, piece) in pieces {
                let kind = match piece {
                    Piece::Smaller { .. } => 0,
                    Piece::Edge { .. } => 1,
                    Piece::Triangle { .. } => 2,
                    Piece::Quad { .. } => 3,
                    Piece::SometimesEdge { .. } => 4,
                    _ => panic!("a new kind of piece"),
                };
                seen[kind] += 1;
            }
        }
    }
    println!(
        "{models} models, {} files, lines of type 1 to 5: {seen:?}",
        read.len()
    );
    assert!(models > 0);
}
