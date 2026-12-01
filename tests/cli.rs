// CLI tests: the JSON form is the contract that pyngo-run depends on.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temporary_program(name: &str, contents: &str) -> PathBuf {
    let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
    let directory =
        std::env::temp_dir().join(format!("pyngo-test-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("temp directory");

    let path = directory.join(name);
    std::fs::write(&path, contents).expect("write program");
    path
}

fn run(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_pyngo"))
        .args(arguments)
        .output()
        .expect("run pyngo")
}

#[test]
fn build_json_is_one_object() {
    let program = temporary_program("ok.pyn", "{ int a = 1; print ( a ); }");

    let output = run(&["build", program.to_str().unwrap(), "--json"]);
    assert!(output.status.success());

    let payload: Value = serde_json::from_slice(&output.stdout).expect("JSON");

    assert_eq!(payload["ok"], true);
    assert_eq!(payload["errors"], serde_json::json!([]));
    assert_eq!(payload["data"][0]["text"], "a : int");
    assert!(
        payload["code"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["text"] == "HLT")
    );
}

#[test]
fn build_json_reports_errors() {
    let program = temporary_program("bad.pyn", "{ int a = true; }");

    let output = run(&["build", program.to_str().unwrap(), "--json"]);
    assert_eq!(output.status.code(), Some(1));

    let payload: Value = serde_json::from_slice(&output.stdout).expect("JSON");

    assert_eq!(payload["ok"], false);
    assert_eq!(payload["data"], serde_json::json!([]));
    assert_eq!(
        payload["errors"],
        serde_json::json!(["Line 1: TYPE ERROR: Variable 'a' is int, but got bool."])
    );
}

#[test]
fn build_prints_the_readable_report() {
    let program = temporary_program("readable.pyn", "{ int a = 1; }");

    let output = run(&["build", program.to_str().unwrap()]);
    assert!(output.status.success());

    let text = String::from_utf8(output.stdout).expect("utf-8");

    assert!(text.starts_with("Syntax OK\nSemantic OK\nIR\n"));
    assert!(text.contains("OBJECT CODE"));
    assert!(text.contains("MOV AX, 1"));
}

#[test]
fn check_accepts_a_valid_program() {
    let program = temporary_program("valid.pyn", "{ int a = 1; }");

    let output = run(&["check", program.to_str().unwrap()]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Syntax OK\nSemantic OK\n"
    );
}

#[test]
fn version_is_printed() {
    let output = run(&["--version"]);
    assert!(output.status.success());

    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("pyngo "));
}
