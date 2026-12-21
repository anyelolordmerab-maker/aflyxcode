use std::fs;

use aflyx_review::{ReviewOptions, Status, render_text, review_path, review_source};

#[test]
fn review_path_walks_skips_big_files_and_roundtrips_json() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("target")).unwrap();
    fs::write(
        root.join("src/lib.rs"),
        r#"#[total]
fn one(x: u32) -> u32
    ensures { result == x }
{
    x
}
"#,
    )
    .unwrap();
    fs::write(root.join("target/gen.rs"), "fn ignored() { panic!() }\n").unwrap();
    fs::write(root.join("src/notes.txt"), "fn not_code() {}\n").unwrap();
    fs::write(root.join("src/big.rs"), "x".repeat(256)).unwrap();

    let options = ReviewOptions {
        max_file_bytes: 128,
        ..Default::default()
    };
    let report = review_path(root, &options).unwrap();
    assert_eq!(report.version, 1);
    assert_eq!(report.files, 1, "{report:?}");
    assert_eq!(report.functions, 1);
    assert!(report.ok, "{report:?}");
    assert_eq!(report.summary.errors, 0);
    assert_eq!(report.skipped.len(), 1, "{:?}", report.skipped);
    assert!(report.skipped[0].path.ends_with("src/big.rs"));
    assert!(
        report
            .obligations
            .iter()
            .any(|o| o.kind == "total" && o.status == Status::Discharged)
    );
    assert!(
        report
            .obligations
            .iter()
            .any(|o| o.kind == "ensures" && o.status == Status::Discharged)
    );

    let json = serde_json::to_string(&report).unwrap();
    let back: aflyx_review::ReviewReport = serde_json::from_str(&json).unwrap();
    assert_eq!(report, back);

    let text = render_text(&report);
    assert!(text.contains("Rattle-style review"));
    assert!(text.contains("Summary:"));
    assert!(text.contains("OK"));

    let single = review_path(&root.join("src/lib.rs"), &ReviewOptions::default()).unwrap();
    assert!(single.root.ends_with("src/lib.rs"));
    assert_eq!(single.files, 1);
    assert!(single.ok);
}

#[test]
fn report_json_is_camel_case_and_fails_on_open_errors() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.rs");
    fs::write(
        &file,
        r#"pub fn max(x: u8, y: u8) -> u8
    requires { x > 0 }
    ensures { result >= x }
{
    if x < y { y } else { x }
}
"#,
    )
    .unwrap();
    let options = ReviewOptions {
        strict: true,
        ..Default::default()
    };
    let report = review_path(&file, &options).unwrap();
    assert!(!report.ok);
    assert_eq!(report.summary.errors, 1, "{report:?}");
    let value = serde_json::to_value(&report).unwrap();
    assert_eq!(value["summary"]["errors"], 1);
    assert_eq!(value["contracts"]["requires"], 1);
    assert_eq!(value["obligations"][0]["function"], "max");
    let requires = report
        .obligations
        .iter()
        .find(|o| o.kind == "requires")
        .unwrap();
    assert_eq!(requires.status, Status::Assumed);
    let ensures = report
        .obligations
        .iter()
        .find(|o| o.kind == "ensures")
        .unwrap();
    assert_eq!(ensures.status, Status::Open);
    assert!(ensures.facts.iter().any(|f| f == "x: u8"));
    assert!(render_text(&report).contains("FAIL"));
}

#[test]
fn rt_files_require_contracts_for_all_functions_in_strict_mode() {
    let source = "fn helper(x: u32) -> u32 { x }\n";
    let loose = review_source("lib.rt", source, false);
    assert!(
        loose
            .obligations
            .iter()
            .all(|o| o.kind != "missing_contract")
    );
    let strict = review_source("lib.rt", source, true);
    assert!(
        strict
            .obligations
            .iter()
            .any(|o| o.kind == "missing_contract" && o.function == "helper")
    );
    let rust = review_source("lib.rs", source, true);
    assert!(
        rust.obligations
            .iter()
            .all(|o| o.kind != "missing_contract")
    );
}

#[test]
fn empty_source_has_no_functions_and_missing_path_is_an_error() {
    let empty = review_source("empty.rs", "", false);
    assert_eq!(empty.functions, 0);
    assert!(empty.obligations.is_empty());

    let err = review_path(
        std::path::Path::new("/definitely/not/here-aflyx-review"),
        &ReviewOptions::default(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("here-aflyx-review"), "{err}");
}
