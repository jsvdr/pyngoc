// CLI tests: the JSON form is the contract that `pyngo run` depends on.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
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

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pyngo"))
        .args(arguments)
        .output()
        .expect("run pyngo")
}

fn run_with_stdin(arguments: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pyngo"))
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn pyngo");

    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input.as_bytes())
        .expect("write stdin");

    child.wait_with_output().expect("wait for pyngo")
}

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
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

// ---------- run: the object-code executor ----------

#[test]
fn run_executes_the_golden_programs() {
    for (name, expected) in [("loop.json", "03"), ("if.json", "42")] {
        let output = run(&["run", &fixture(name)]);

        assert!(output.status.success(), "{name}: {:?}", output.stderr);
        assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
    }
}

#[test]
fn run_prints_the_final_variables_to_stderr() {
    let output = run(&["run", "--vars", &fixture("if.json")]);

    assert!(output.status.success());

    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();

    assert_eq!(stdout, "42");
    // The program prints no trailing newline, so the variables start cleanly.
    assert!(stderr.starts_with('\n'), "{stderr:?}");
    assert!(stderr.contains("a = 42"), "{stderr:?}");
    assert!(stderr.contains("TENS = 4"), "{stderr:?}");
    assert!(stderr.contains("ONES = 2"), "{stderr:?}");
}

#[test]
fn run_quiet_discards_the_program_output() {
    let output = run(&["run", "--quiet", &fixture("loop.json")]);

    assert!(output.status.success());
    assert!(output.stdout.is_empty());
}

#[test]
fn run_reads_stdin_when_no_file_is_given() {
    let input = std::fs::read_to_string(fixture("loop.json")).expect("fixture");

    let output = run_with_stdin(&["run"], &input);

    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "03");
}

#[test]
fn run_reads_the_dash_as_stdin() {
    let input = std::fs::read_to_string(fixture("if.json")).expect("fixture");

    let output = run_with_stdin(&["run", "-"], &input);

    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "42");
}

#[test]
fn run_rejects_a_missing_file() {
    let output = run(&["run", "nope.json"]);

    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn run_rejects_zero_steps() {
    let output = run(&["run", "--steps", "0", &fixture("loop.json")]);

    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn run_stops_an_endless_program() {
    let program = temporary_program(
        "endless.json",
        r#"{"ok":true,"data":[],"code":[{"hex":"E9 FD FF"}]}"#,
    );

    let output = run(&["run", "--steps", "10", program.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Step limit")
    );
}

#[test]
fn run_rejects_a_compiler_error() {
    let program = temporary_program(
        "error.json",
        r#"{"ok":false,"errors":["Line 1: TYPE ERROR: boom"]}"#,
    );

    let output = run(&["run", program.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Line 1: TYPE ERROR: boom")
    );
}

#[test]
fn run_rejects_invalid_hex() {
    let program = temporary_program(
        "badhex.json",
        r#"{"ok":true,"data":[],"code":[{"hex":"ZZ"}]}"#,
    );

    let output = run(&["run", program.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn run_rejects_an_empty_code_panel() {
    let program = temporary_program("empty.json", r#"{"ok":true,"data":[],"code":[]}"#);

    let output = run(&["run", program.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("CODE panel is empty")
    );
}

#[test]
fn run_accepts_compact_hex() {
    let program = temporary_program(
        "compact.json",
        r#"{"ok":true,"data":[],"code":[{"hex":"B80700F4"}]}"#,
    );

    let output = run(&["run", program.to_str().unwrap()]);

    assert!(output.status.success(), "{:?}", output.stderr);
}

#[test]
fn run_reports_a_runtime_error() {
    let program = temporary_program(
        "runtime.json",
        r#"{"ok":true,"data":[],"code":[{"hex":"CC"}]}"#,
    );

    let output = run(&["run", program.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("runtime error")
    );
}

#[test]
fn run_rejects_unknown_options() {
    let output = run(&["run", "--nope", &fixture("loop.json")]);

    assert_eq!(output.status.code(), Some(2));
}
