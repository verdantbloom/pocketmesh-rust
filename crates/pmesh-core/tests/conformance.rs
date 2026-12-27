//! Every shared fixture. Reads `../fixtures/mesh` next to this repository, or `$POCKETCAD_MESH_FIXTURES`.

use std::fs;
use std::path::{Path, PathBuf};

use pmesh_core::Document;
use pmesh_core::conformance::check;

fn folder() -> PathBuf {
    std::env::var_os("POCKETCAD_MESH_FIXTURES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/mesh"), PathBuf::from)
}

fn files(folder: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(folder).unwrap_or_else(|e| {
        panic!("{}: {e}. Set POCKETCAD_MESH_FIXTURES to the shared fixtures/mesh folder.", folder.display())
    });
    for entry in entries {
        let path = entry.expect("readable folder").path();
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn all_shared_fixtures_pass() {
    let folder = folder();
    let mut all = Vec::new();
    files(&folder, &mut all);
    all.sort();
    let is = |p: &PathBuf, end: &str| p.to_string_lossy().ends_with(end);
    let documents: Vec<_> = all.iter().filter(|p| is(p, ".pmesh")).collect();
    assert!(!documents.is_empty(), "no fixtures in {}", folder.display());
    assert_eq!(documents.len(), all.iter().filter(|p| is(p, ".expected.json")).count(), "files must pair up");

    let mut failed = 0;
    for path in &documents {
        let read = |p: &Path| fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let result = check(&read(path), &read(&path.with_extension("expected.json")));
        let name = path.strip_prefix(&folder).unwrap_or(path).with_extension("");
        failed += usize::from(result.is_err());
        let (word, Ok(line) | Err(line)) = (if result.is_ok() { "pass" } else { "FAIL" }, result);
        println!("{word}  {}: {line}", name.display());
    }
    println!("{} of {} fixtures passed", documents.len() - failed, documents.len());
    assert_eq!(failed, 0, "failed fixtures");
}

/// The checker itself must be able to fail.
#[test]
fn wrong_results_are_caught() {
    let cube = Document::default().to_text();
    let right = r#"{"level":1,"vertices":8,"closed":true,"volume":8000,"bbox":[[-10,-10,-10],[10,10,10]]}"#;
    assert!(check(&cube, right).is_ok(), "{:?}", check(&cube, right));
    for (from, to) in [("8,", "9,"), ("true", "false"), ("8000", "8009"), ("10]]", "10.1]]"), ("volume", "x")]
    {
        assert!(check(&cube, &right.replace(from, to)).is_err(), "{to}");
    }
    assert!(check(&cube, r#"{"error":"E_INVALID"}"#).is_err());
}
