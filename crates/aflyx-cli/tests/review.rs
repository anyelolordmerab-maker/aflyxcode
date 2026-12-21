//! Functional tests for `aflyx review` (Rattle-style contract review).

mod common;

use common::{Env, text};
use serde_json::Value;

fn write(dir: &std::path::Path, name: &str, source: &str) {
    std::fs::write(dir.join(name), source).unwrap();
}

#[test]
fn review_reports_discharged_goals_json_shape_strict_and_extensions() {
    let env = Env::new();
    let work = env.path("work");
    std::fs::create_dir_all(work.join("src")).unwrap();
    write(
        &work.join("src"),
        "lib.rs",
        r#"pub fn add(x: u32, _y: u32) -> u32
    ensures { result == x }
{
    x
}
"#,
    );

    let out = env.run(&["review", "src"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("Rattle-style review"), "{stdout}");
    assert!(stdout.contains("DISCHARGED"), "{stdout}");
    assert!(stdout.contains("Summary:"), "{stdout}");
    assert!(stdout.contains("OK"), "{stdout}");

    let out = env.run(&["review", "src", "--json"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    let report: Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert_eq!(report["version"], 1);
    assert_eq!(report["files"], 1);
    assert_eq!(report["contracts"]["ensures"], 1);
    assert_eq!(report["ok"], true);
    assert!(
        report["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["kind"] == "ensures" && o["status"] == "discharged")
    );

    write(
        &work.join("src"),
        "plain.rs",
        "pub fn plain() -> u32 { 1 }\n",
    );
    let out = env.run(&["review", "src", "--strict", "--json"]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", text(&out.stderr));
    let report: Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert_eq!(report["ok"], false);
    assert!(
        report["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["kind"] == "missing_contract" && o["function"] == "plain")
    );

    write(&work.join("src"), "script.rattle", "fn helper() {}\n");
    let out = env.run(&["review", "src", "--extensions", "rs,rattle", "--json"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    let report: Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert!(report["functions"].as_u64().unwrap() >= 2, "{report}");
}
