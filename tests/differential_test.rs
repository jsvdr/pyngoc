// Differential test: random programs through the compiler and an x86-16 emulator.
//
// The generator (with a fixed seed, so the test is reproducible) builds programs
// the language accepts. Each one is compiled to object code, emulated byte by
// byte, and compared with the reference interpreter:
//
// - the text printed by INT 21H / AH=02H,
// - the final value of every variable in the data segment.
//
// Both checks are needed: the values catch mistakes that never reach `print`.

#[path = "support/differential/mod.rs"]
mod differential;

use std::collections::BTreeMap;

use differential::{Interpreter, Value, generate_programs, render_source};
use pyngo::codegen::{PanelRow, generate_object_code};
use pyngo::emulator::Emulator;
use pyngo::lexer::tokenize;
use pyngo::parser::Parser;
use pyngo::semantic::SemanticAnalyzer;
use pyngo::symbols::SymbolTable;

const SEED: u64 = 20260101;
const PROGRAM_COUNT: usize = 300;

fn compile_to_object_code(source: &str) -> (Vec<PanelRow>, Vec<PanelRow>, SymbolTable) {
    let (token_list, lexer_errors) = tokenize(source);
    assert!(lexer_errors.is_empty(), "{lexer_errors:?}");

    let (is_valid, parser_errors) = Parser::new(token_list.clone()).analyze();
    assert!(is_valid, "{parser_errors:?}\n{source}");

    let mut analyzer = SemanticAnalyzer::new(token_list.clone());
    let (is_valid, semantic_errors) = analyzer.analyze();
    assert!(is_valid, "{semantic_errors:?}\n{source}");

    let generated = generate_object_code(&token_list, &analyzer.symbol_table);
    assert!(generated.ok, "{:?}\n{source}", generated.errors);

    (generated.data, generated.code, analyzer.symbol_table)
}

// Walk the data segment in declaration order, like codegen.rs lays it out.
fn read_variables(emulator: &Emulator, symbol_table: &SymbolTable) -> BTreeMap<String, Value> {
    let mut values = BTreeMap::new();
    let mut address = 0u16;

    for (name, data_type) in symbol_table.iter() {
        let is_int = data_type == "int";
        let raw = emulator.read_variable(address, is_int);

        values.insert(
            name.to_string(),
            if is_int {
                Value::Int(raw)
            } else {
                Value::Bool(raw != 0)
            },
        );

        address += if is_int { 2 } else { 1 };
    }

    values
}

#[test]
fn emulator_matches_reference() {
    let programs = generate_programs(PROGRAM_COUNT, SEED).expect("generate programs");

    for (index, program) in programs.iter().enumerate() {
        let source = render_source(program).expect("render");

        let (data, code, symbol_table) = compile_to_object_code(&source);
        let mut emulator = Emulator::new(&data, &code).expect("emulator");
        let output = emulator.run().expect("run");

        let mut interpreter = Interpreter::new(program);
        let expected = interpreter.run().expect("reference");

        assert_eq!(output, expected.output, "program {index}\n{source}");
        assert_eq!(
            read_variables(&emulator, &symbol_table),
            expected.variables,
            "program {index}\n{source}"
        );
    }
}
