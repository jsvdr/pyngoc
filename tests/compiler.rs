// Compiler smoke tests: cases that must always pass.

use pyngo::ir::{IrRow, generate_ir};
use pyngo::lexer::tokenize;
use pyngo::parser::Parser;
use pyngo::semantic::SemanticAnalyzer;
use pyngo::symbols::SymbolTable;

fn row(name: &str, operator: &str, attribute: &str) -> IrRow {
    (
        name.to_string(),
        operator.to_string(),
        attribute.to_string(),
    )
}

fn compile_to_semantic(source_text: &str) -> (bool, Vec<String>, SymbolTable) {
    let (token_list, lexer_errors) = tokenize(source_text);
    assert!(lexer_errors.is_empty(), "{lexer_errors:?}");

    let (is_valid, syntax_errors) = Parser::new(token_list.clone()).analyze();
    assert!(is_valid, "{syntax_errors:?}");

    let mut type_checker = SemanticAnalyzer::new(token_list);
    let (is_valid, type_errors) = type_checker.analyze();

    (is_valid, type_errors, type_checker.symbol_table)
}

fn entries(symbol_table: &SymbolTable) -> Vec<(String, String)> {
    symbol_table
        .iter()
        .map(|(name, data_type)| (name.to_string(), data_type.to_string()))
        .collect()
}

fn rows(source: &str) -> Vec<IrRow> {
    let (token_list, _) = tokenize(source);
    let (_, _, symbol_table) = compile_to_semantic(source);

    generate_ir(&symbol_table, &token_list).expect("IR")
}

#[test]
fn valid_program() {
    let (is_valid, error_list, symbol_table) = compile_to_semantic("{ int a = 1; bool b = true; }");

    assert!(is_valid);
    assert_eq!(error_list, vec!["Semantic OK"]);
    assert_eq!(
        entries(&symbol_table),
        vec![
            ("a".to_string(), "int".to_string()),
            ("b".to_string(), "bool".to_string())
        ]
    );
}

#[test]
fn type_error_in_declaration() {
    let (is_valid, error_list, _) = compile_to_semantic("{ int x = true; }");

    assert!(!is_valid);
    assert_eq!(
        error_list,
        vec!["Line 1: TYPE ERROR: Variable 'x' is int, but got bool."]
    );
}

#[test]
fn undeclared_variable() {
    let (is_valid, error_list, _) = compile_to_semantic("{ x = 10; }");

    assert!(!is_valid);
    assert_eq!(
        error_list,
        vec!["Line 1: DECLARATION ERROR: Variable 'x' has not been declared."]
    );
}

#[test]
fn already_declared_variable() {
    let (is_valid, error_list, _) = compile_to_semantic("{ int x = 1; int x = 2; }");

    assert!(!is_valid);
    assert_eq!(
        error_list,
        vec!["Line 1: DECLARATION ERROR: Variable 'x' has already been declared."]
    );
}

#[test]
fn number_that_does_not_fit_in_16_bits() {
    let (is_valid, error_list, _) = compile_to_semantic("{ int x = 70000; }");

    assert!(!is_valid);
    assert_eq!(
        error_list,
        vec!["Line 1: TYPE ERROR: The number does not fit in 16 bits (0..65535)."]
    );
}

#[test]
fn a_very_long_number_is_an_error_not_a_crash() {
    let source = format!("{{ int x = {}; }}", "9".repeat(5000));
    let (is_valid, error_list, _) = compile_to_semantic(&source);

    assert!(!is_valid);
    assert_eq!(
        error_list,
        vec!["Line 1: TYPE ERROR: The number does not fit in 16 bits (0..65535)."]
    );
}

#[test]
fn leading_zeros_are_still_a_small_number() {
    let (is_valid, error_list, symbol_table) = compile_to_semantic("{ int x = 0000000000000001; }");

    assert!(is_valid);
    assert_eq!(error_list, vec!["Semantic OK"]);
    assert_eq!(
        entries(&symbol_table),
        vec![("x".to_string(), "int".to_string())]
    );
}

#[test]
fn ir_table_has_3_fields() {
    let source = "{ int counter = 1; bool active = true; }";
    let (token_list, _) = tokenize(source);
    let (_, _, symbol_table) = compile_to_semantic(source);

    let generated = generate_ir(&symbol_table, &token_list).expect("IR");

    assert_eq!(
        generated,
        vec![
            row("", "TITLE", "Pyngo"),
            row("", ".MODEL", "Small"),
            row("", ".486", ""),
            row("", ".STACK", ""),
            row("", "", ""),
            row("", ".DATA", ""),
            row("counter", "DW", "?"),
            row("active", "DB", "?"),
            row("", "", ""),
            row("", ".CODE", ""),
            row("MAIN", "PROC", "FAR"),
            row("", ".STARTUP", ""),
            row("", "", ""),
            row("", "MOV", "AX, 1"),
            row("", "MOV", "counter, AX"),
            row("", "MOV", "AL, 1"),
            row("", "MOV", "AH, 0"),
            row("", "MOV", "active, AL"),
            row("", "", ""),
            row("", ".EXIT", ""),
            row("MAIN", "ENDP", ""),
            row("", "", ""),
            row("", "END", ""),
        ]
    );
}

fn print_rows(value: u16) -> Vec<IrRow> {
    let source = format!("{{ int x = {value}; print ( x ); }}");
    rows(&source)
}

#[test]
fn print_uses_tens_and_ones() {
    assert_eq!(
        print_rows(42),
        vec![
            row("", "TITLE", "Pyngo"),
            row("", ".MODEL", "Small"),
            row("", ".486", ""),
            row("", ".STACK", ""),
            row("", "", ""),
            row("", ".DATA", ""),
            row("x", "DW", "?"),
            row("TENS", "DB", "?"),
            row("ONES", "DB", "?"),
            row("", "", ""),
            row("", ".CODE", ""),
            row("MAIN", "PROC", "FAR"),
            row("", ".STARTUP", ""),
            row("", "", ""),
            row("", "MOV", "AX, 42"),
            row("", "MOV", "x, AX"),
            row("", "MOV", "AX, x"),
            row("", "MOV", "DL, 10"),
            row("", "DIV", "DL"),
            row("", "MOV", "TENS, AL"),
            row("", "MOV", "ONES, AH"),
            row("", "MOV", "DL, TENS"),
            row("", "ADD", "DL, 30H"),
            row("", "MOV", "AH, 02H"),
            row("", "INT", "21H"),
            row("", "MOV", "DL, ONES"),
            row("", "ADD", "DL, 30H"),
            row("", "MOV", "AH, 02H"),
            row("", "INT", "21H"),
            row("", "", ""),
            row("", ".EXIT", ""),
            row("MAIN", "ENDP", ""),
            row("", "", ""),
            row("", "END", ""),
        ]
    );
}

#[test]
fn without_print_no_tens_or_ones() {
    let generated = rows("{ int x = 1; }");

    assert!(
        generated
            .iter()
            .all(|(name, _, _)| name != "TENS" && name != "ONES")
    );
}

#[test]
fn ir_rejects_print_literal_out_of_range() {
    // print only accepts a variable (the result of operations)
    let (token_list, _) = tokenize("{ print ( 200 ); }");
    let (is_valid, error_list) = Parser::new(token_list).analyze();

    assert!(!is_valid);
    assert!(
        error_list
            .iter()
            .any(|error| error.contains("print only accepts a variable"))
    );
}

#[test]
fn ir_accepts_two_digit_print() {
    let generated = rows("{ int r = 99; print ( r ); }");

    assert!(generated.contains(&row("", "MOV", "AX, r")));
}

#[test]
fn ir_does_not_confuse_a_large_first_operand() {
    let generated = rows("{ int r = 200 # 100; print ( r ); }");

    assert!(generated.contains(&row("", "MOV", "AX, 200")));
    assert!(generated.contains(&row("", "MOV", "AX, r")));
}

#[test]
fn ir_four_operators() {
    let generated = rows(
        "{ int a = 1; int b = 2; int c = a @ b; int d = a # b; int e = a & b; int f = a | b; }",
    );

    // @ -> ADD, # -> SUB.
    assert!(generated.contains(&row("", "ADD", "AX, b")));
    assert!(generated.contains(&row("", "SUB", "AX, b")));

    // & -> MUL, | -> DIV (the operand goes through BX and DX is cleared first).
    assert!(generated.contains(&row("", "MOV", "BX, b")));
    assert!(generated.contains(&row("", "MUL", "BX")));
    assert!(generated.contains(&row("", "MOV", "DX, 0")));
    assert!(generated.contains(&row("", "DIV", "BX")));
}

#[test]
fn ir_if_with_labels() {
    let generated = rows("{ int a = 1; int b = 2; int m = 0; if (a < b) { m = b; }; }");

    // Condition: MOV AX, a / CMP AX, b / unsigned jump if false (a < b -> JAE).
    assert!(generated.contains(&row("", "CMP", "AX, b")));
    assert!(generated.contains(&row("", "JAE", "IF_FALSE_1")));

    // True branch and false label at the end (no else).
    assert!(generated.contains(&row("", "MOV", "m, AX")));
    assert!(generated.contains(&row("IF_FALSE_1:", "", "")));

    let index = |wanted: &IrRow| generated.iter().position(|item| item == wanted).unwrap();
    assert!(index(&row("", "CMP", "AX, b")) < index(&row("", "JAE", "IF_FALSE_1")));
    assert!(index(&row("", "JAE", "IF_FALSE_1")) < index(&row("", "MOV", "AX, b")));
    assert!(index(&row("", "MOV", "AX, b")) < index(&row("IF_FALSE_1:", "", "")));
}

#[test]
fn ir_while_with_labels() {
    let generated = rows("{ int i = 0; while (i < 3) { i = i @ 1; }; }");

    assert!(generated.contains(&row("WHILE_START_1:", "", "")));
    assert!(generated.contains(&row("", "CMP", "AX, 3")));
    assert!(generated.contains(&row("", "JAE", "WHILE_END_2")));
    assert!(generated.contains(&row("", "ADD", "AX, 1")));
    assert!(generated.contains(&row("", "JMP", "WHILE_START_1")));
    assert!(generated.contains(&row("WHILE_END_2:", "", "")));

    let index = |wanted: &IrRow| generated.iter().position(|item| item == wanted).unwrap();
    assert!(index(&row("WHILE_START_1:", "", "")) < index(&row("", "CMP", "AX, 3")));
    assert!(index(&row("", "CMP", "AX, 3")) < index(&row("", "JAE", "WHILE_END_2")));
    assert!(index(&row("", "JAE", "WHILE_END_2")) < index(&row("", "JMP", "WHILE_START_1")));
    assert!(index(&row("", "JMP", "WHILE_START_1")) < index(&row("WHILE_END_2:", "", "")));
}

#[test]
fn type_error_in_while() {
    let (is_valid, error_list, _) = compile_to_semantic("{ int a = 1; while (a) { a = 1; }; }");

    assert!(!is_valid);
    assert_eq!(
        error_list,
        vec!["Line 1: TYPE ERROR: The while condition must be bool."]
    );
}

#[test]
fn ir_sum_and_subtraction_chain() {
    let generated = rows("{ int a = 1; int b = 2; int c = 3; int d = a @ b # c; }");

    let index = |wanted: &IrRow| generated.iter().position(|item| item == wanted).unwrap();
    assert!(index(&row("", "MOV", "AX, a")) < index(&row("", "ADD", "AX, b")));
    assert!(index(&row("", "ADD", "AX, b")) < index(&row("", "SUB", "AX, c")));
    assert!(generated.contains(&row("", "MOV", "d, AX")));
}

#[test]
fn ir_product_chain() {
    let generated = rows("{ int a = 1; int b = 2; int c = 3; int d = a & b & c; }");

    assert_eq!(
        generated
            .iter()
            .filter(|item| **item == row("", "MUL", "BX"))
            .count(),
        2
    );
    assert!(generated.contains(&row("", "MOV", "d, AX")));
}

#[test]
fn ir_rejects_nested_expression() {
    let source = "{ int a = 1; int b = 2; int c = 3; int d = a @ b & c; }";
    let (token_list, _) = tokenize(source);
    let (_, _, symbol_table) = compile_to_semantic(source);

    assert!(generate_ir(&symbol_table, &token_list).is_err());
}

#[test]
fn ir_rejects_parentheses() {
    let source = "{ int a = 1; int b = 2; int c = ( a @ b ); }";
    let (token_list, _) = tokenize(source);
    let (_, _, symbol_table) = compile_to_semantic(source);

    assert!(generate_ir(&symbol_table, &token_list).is_err());
}

#[test]
fn ir_rejects_compound_comparison() {
    let source = "{ int a = 1; int b = 2; int c = 3; if (a < b @ c) { a = 1; }; }";
    let (token_list, _) = tokenize(source);
    let (_, _, symbol_table) = compile_to_semantic(source);

    assert!(generate_ir(&symbol_table, &token_list).is_err());
}

// Parentheses must surround the whole condition: "(a @ 1) > 2" is not accepted.
#[test]
fn ir_rejects_partial_parentheses_in_condition() {
    for source in [
        "{ int a = 1; if (a @ 1) > 2 { a = 0; }; }",
        "{ int a = 1; while (a @ 1) > 2 { a = 0; }; }",
    ] {
        let (token_list, _) = tokenize(source);
        let (_, _, symbol_table) = compile_to_semantic(source);

        assert!(generate_ir(&symbol_table, &token_list).is_err(), "{source}");
    }
}

#[test]
fn lexer_rejects_non_ascii_identifiers() {
    for (source, expected) in [
        ("{ int A = 1; }", "Line 1: Invalid character 'A'."),
        ("{ int ñ = 1; }", "Line 1: Invalid character 'ñ'."),
        ("{ int añ = 1; }", "Line 1: Invalid character 'ñ'."),
        ("{ int a² = 1; }", "Line 1: Invalid character '²'."),
    ] {
        let (_, error_list) = tokenize(source);

        assert_eq!(error_list, vec![expected], "{source}");
    }
}

#[test]
fn lexer_accepts_lowercase_and_digits() {
    let (token_list, error_list) = tokenize("{ int counter1 = 1; }");

    assert!(error_list.is_empty());
    assert!(token_list.iter().any(|token| token.lexeme == "counter1"));
}

#[test]
fn ir_bool_is_loaded_with_al() {
    let generated = rows("{ bool p = true; bool r = p; }");

    // p is DB (1 byte): load AL and clear AH, so AX is 0 or 1.
    assert!(generated.contains(&row("", "MOV", "AL, p")));
    assert!(generated.contains(&row("", "MOV", "AH, 0")));
    assert!(generated.contains(&row("", "MOV", "r, AL")));

    // A DB is never loaded with a 16-bit register.
    assert!(!generated.contains(&row("", "MOV", "AX, p")));
}

#[test]
fn ir_bool_comparison_uses_al() {
    let generated = rows("{ bool p = true; bool q = p == p; }");

    assert!(generated.contains(&row("", "CMP", "AL, p")));
    assert!(generated.contains(&row("", "SETE", "AL")));
    assert!(generated.contains(&row("", "MOV", "q, AL")));
    assert!(!generated.contains(&row("", "CMP", "AX, p")));
}

#[test]
fn ir_if_with_bool_uses_al() {
    let generated = rows("{ int x = 1; bool p = false; if (p) { print ( x ); }; }");

    // The condition ends up complete in AX (0 or 1) and only then is compared with 0.
    let jump_index = generated
        .iter()
        .position(|item| *item == row("", "JE", "IF_FALSE_1"))
        .unwrap();

    assert_eq!(generated[jump_index - 1], row("", "CMP", "AX, 0"));
    assert_eq!(generated[jump_index - 2], row("", "MOV", "AH, 0"));
    assert_eq!(generated[jump_index - 3], row("", "MOV", "AL, p"));
}

#[test]
fn ir_never_mixes_ax_with_a_bool() {
    let generated = rows("{ bool p = true; bool q = p == p; if (p) { q = q == p; }; }");

    for (_, operator, attribute) in &generated {
        if (operator == "MOV" || operator == "CMP")
            && (attribute.starts_with("AX,") || attribute.starts_with("BX,"))
        {
            assert!(!attribute.contains('p') && !attribute.contains('q'));
        }
    }
}
