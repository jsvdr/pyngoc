// Golden object files: the emulator must decode exactly the same bytes the
// compiler emitted, including the instruction count.

use pyngo::codegen::PanelRow;
use pyngo::emulator::Emulator;
use serde_json::Value;

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("read fixture");

    serde_json::from_str(&text).expect("fixture JSON")
}

fn rows(value: &Value, panel: &str) -> Vec<PanelRow> {
    value[panel]
        .as_array()
        .expect("panel")
        .iter()
        .map(|row| PanelRow {
            address: row["address"].as_str().unwrap_or("").to_string(),
            content: row["content"].as_str().unwrap_or("").to_string(),
            hex: row["hex"].as_str().unwrap_or("").to_string(),
            text: row["text"].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

#[test]
fn golden_programs_keep_their_output_and_instruction_count() {
    // The counts come from the Python emulator that the differential test
    // used before the rewrite: a different decoding fails here first.
    for (name, expected_output, expected_steps) in [("loop.json", "03", 59), ("if.json", "42", 31)]
    {
        let document = fixture(name);
        let mut emulator =
            Emulator::new(&rows(&document, "data"), &rows(&document, "code")).expect("emulator");

        let output = emulator.run().expect("run");

        assert_eq!(output, expected_output, "{name}");
        assert_eq!(emulator.steps(), expected_steps, "{name}");
    }
}
