#![no_main]

// Arbitrary text through every phase and into the emulator.
//
// The contract is that no input makes the compiler panic. Syntax errors, type
// errors and code-generation errors are expected results; an uncaught panic is
// a bug.

use libfuzzer_sys::fuzz_target;

use pyngo::codegen::generate_object_code;
use pyngo::emulator::Emulator;
use pyngo::ir::generate_ir;
use pyngo::lexer::tokenize;
use pyngo::parser::Parser;
use pyngo::semantic::SemanticAnalyzer;

// The HTTP layer rejects bodies over 64 KB; do not spend fuzzing time beyond it.
const MAX_SOURCE: usize = 64 * 1024;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_SOURCE {
        return;
    }

    let source = String::from_utf8_lossy(data);

    let (token_list, lexer_errors) = tokenize(&source);
    if !lexer_errors.is_empty() {
        return;
    }

    let (is_valid, _) = Parser::new(token_list.clone()).analyze();
    if !is_valid {
        return;
    }

    let mut analyzer = SemanticAnalyzer::new(token_list.clone());
    let (is_valid, _) = analyzer.analyze();
    if !is_valid {
        return;
    }

    // A rejected IR is a result, not a crash.
    let _ = generate_ir(&analyzer.symbol_table, &token_list);

    let generated = generate_object_code(&token_list, &analyzer.symbol_table);
    if !generated.ok {
        return;
    }

    if let Ok(mut emulator) = Emulator::new(&generated.data, &generated.code) {
        // A real CPU would trap too: division by zero, an endless loop, a bad
        // opcode. The emulator returns an error instead of hanging.
        let _ = emulator.run();
    }
});
