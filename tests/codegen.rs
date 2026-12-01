// Object code generator tests: addresses, bytes and jumps.

use pyngo::codegen::{
    CodeGenerator, ObjectCode, PanelRow, format_address, format_binary, format_hex,
    generate_object_code,
};
use pyngo::lexer::tokenize;
use pyngo::parser::Parser;
use pyngo::semantic::SemanticAnalyzer;
use pyngo::symbols::SymbolTable;
use pyngo::tokens::Token;

fn table(pairs: &[(&str, &str)]) -> SymbolTable {
    SymbolTable::from(
        pairs
            .iter()
            .map(|(name, data_type)| (name.to_string(), data_type.to_string()))
            .collect::<Vec<_>>(),
    )
}

fn symbol_table() -> SymbolTable {
    table(&[("x", "int"), ("y", "int")])
}

fn tokens_of(source: &str) -> Vec<Token> {
    let (token_list, errors) = tokenize(source);

    assert!(errors.is_empty());

    token_list
}

fn generate(source: &str, symbol_table: &SymbolTable) -> ObjectCode {
    generate_object_code(&tokens_of(source), symbol_table)
}

fn assembled_rows(source: &str, symbol_table: &SymbolTable) -> Vec<(u16, Vec<u8>, String)> {
    let mut generator = CodeGenerator::new(tokens_of(source), symbol_table);
    generator.generate().expect("assemble")
}

fn real_symbol_table(source: &str) -> (Vec<Token>, SymbolTable) {
    let token_list = tokens_of(source);

    let (is_valid, syntax_errors) = Parser::new(token_list.clone()).analyze();
    assert!(is_valid, "{syntax_errors:?}");

    let mut type_checker = SemanticAnalyzer::new(token_list.clone());
    let (is_valid, type_errors) = type_checker.analyze();
    assert!(is_valid, "{type_errors:?}");

    (token_list, type_checker.symbol_table)
}

fn hexes(rows: &[PanelRow]) -> Vec<String> {
    rows.iter().map(|row| row.hex.clone()).collect()
}

fn addresses(rows: &[PanelRow]) -> Vec<String> {
    rows.iter().map(|row| row.address.clone()).collect()
}

fn contents(rows: &[PanelRow]) -> Vec<String> {
    rows.iter().map(|row| row.content.clone()).collect()
}

// ==================================
// THE TWO EXAMPLES FROM THE ASSIGNMENT
// ==================================

#[test]
fn mul_example() {
    let generated = generate("{ x = y & 3; }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    assert_eq!(
        hexes(&generated.code[..4]),
        vec!["A1 02 00", "BB 03 00", "F7 E3", "A3 00 00"]
    );
    assert_eq!(
        addresses(&generated.code[..4]),
        vec![
            "0000 0000 0000 0000",
            "0000 0000 0000 0011",
            "0000 0000 0000 0110",
            "0000 0000 0000 1000",
        ]
    );
    assert_eq!(
        contents(&generated.code[..4]),
        vec![
            "1010 0001  0000 0010  0000 0000",
            "1011 1011  0000 0011  0000 0000",
            "1111 0111  1110 0011",
            "1010 0011  0000 0000  0000 0000",
        ]
    );
}

#[test]
fn div_example() {
    let generated = generate("{ x = y | 3; }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    assert_eq!(
        hexes(&generated.code[..5]),
        vec!["A1 02 00", "BB 03 00", "BA 00 00", "F7 F3", "A3 00 00"]
    );
    assert_eq!(
        addresses(&generated.code[..5]),
        vec![
            "0000 0000 0000 0000",
            "0000 0000 0000 0011",
            "0000 0000 0000 0110",
            "0000 0000 0000 1001",
            "0000 0000 0000 1011",
        ]
    );
    assert_eq!(generated.code[2].content, "1011 1010  0000 0000  0000 0000");
}

#[test]
fn variable_data() {
    let generated = generate("{ x = 1; }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    assert_eq!(
        addresses(&generated.data),
        vec!["0000 0000 0000 0000", "0000 0000 0000 0010"]
    );
    assert_eq!(
        contents(&generated.data),
        vec!["0000 0000  0000 0000", "0000 0000  0000 0000"]
    );
    assert_eq!(hexes(&generated.data), vec!["00 00", "00 00"]);
}

#[test]
fn ends_with_hlt() {
    let generated = generate("{ x = 1; }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let last = generated.code.last().unwrap();
    assert_eq!(last.hex, "F4");
    assert_eq!(last.text, "HLT");

    // Without print nobody calls print_routine: it is not emitted.
    assert!(generated.code.iter().all(|row| row.text != "RET"));
}

// ==================================
// STATEMENTS
// ==================================

#[test]
fn declaration_stores_at_its_address() {
    let source = "{ int x = 5; }";
    let (token_list, symbol_table) = real_symbol_table(source);
    let generated = generate_object_code(&token_list, &symbol_table);
    assert!(generated.ok, "{:?}", generated.errors);

    assert_eq!(generated.code[0].hex, "B8 05 00"); // MOV AX,5
    assert_eq!(generated.code[1].hex, "A3 00 00"); // MOV [0000h],AX
}

#[test]
fn if_generates_cmp_and_jump() {
    let generated = generate("{ if (x == 0) { y = 1; } }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let hexes = hexes(&generated.code);
    let texts = generated
        .code
        .iter()
        .map(|row| row.text.clone())
        .collect::<Vec<_>>();

    assert!(hexes.contains(&"3D 00 00".to_string())); // CMP AX,0
    assert!(texts.iter().any(|text| text.starts_with("JE ")));
}

#[test]
fn while_jumps_back_to_start() {
    let generated = generate("{ while (x == 0) { y = y @ 1; } }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let texts = generated
        .code
        .iter()
        .map(|row| row.text.clone())
        .collect::<Vec<_>>();

    assert!(texts.iter().any(|text| text.starts_with("JE ")));
    assert!(texts.iter().any(|text| text.starts_with("JMP ")));
}

#[test]
fn full_program_with_while() {
    let source = "{ int x = 5; while x > 0 { x = x # 1; }; }";
    let (token_list, symbol_table) = real_symbol_table(source);
    let generated = generate_object_code(&token_list, &symbol_table);
    assert!(generated.ok, "{:?}", generated.errors);

    assert_eq!(
        hexes(&generated.code),
        vec![
            "B8 05 00",    // 0000  MOV AX, 5
            "A3 00 00",    // 0003  MOV [0000h], AX
            "A1 00 00",    // 0006  MOV AX, [0000h]
            "3D 00 00",    // 0009  CMP AX, 0
            "0F 87 06 00", // 000C  JA CMP_TRUE
            "B8 00 00",    // 0010  MOV AX, 0
            "E9 03 00",    // 0013  JMP CMP_END
            "B8 01 00",    // 0016  MOV AX, 1
            "3D 00 00",    // 0019  CMP AX, 0
            "0F 84 0C 00", // 001C  JE WHILE_END
            "A1 00 00",    // 0020  MOV AX, [0000h]
            "2D 01 00",    // 0023  SUB AX, 1
            "A3 00 00",    // 0026  MOV [0000h], AX
            "E9 DA FF",    // 0029  JMP WHILE_START
            "F4",          // 002C  HLT
        ]
    );
    assert_eq!(
        assembled_rows(source, &symbol_table)
            .iter()
            .map(|(address, _, _)| *address)
            .collect::<Vec<_>>(),
        vec![
            0x0000, 0x0003, 0x0006, 0x0009, 0x000C, 0x0010, 0x0013, 0x0016, 0x0019, 0x001C, 0x0020,
            0x0023, 0x0026, 0x0029, 0x002C,
        ]
    );
}

#[test]
fn print_uses_stack_and_routine() {
    let generated = generate("{ print ( x ); }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let hexes = hexes(&generated.code);

    assert!(hexes.contains(&"50".to_string())); // PUSH AX
    assert!(hexes.contains(&"83 C4 02".to_string())); // ADD SP,2
    assert!(
        generated
            .code
            .iter()
            .any(|row| row.text.starts_with("CALL "))
    );

    // The routine reads its argument through BP, which addresses SS.
    assert!(hexes.contains(&"89 E5".to_string())); // MOV BP,SP
    assert!(hexes.contains(&"8B 46 02".to_string())); // MOV AX,[BP+2]
}

#[test]
fn print_uses_int_21h() {
    let generated = generate("{ print ( x ); }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let hexes = hexes(&generated.code);
    let texts = generated
        .code
        .iter()
        .map(|row| row.text.clone())
        .collect::<Vec<_>>();

    assert_eq!(hexes.iter().filter(|hex| *hex == "CD 21").count(), 2);
    assert!(hexes.contains(&"B2 0A".to_string())); // MOV DL,10
    assert!(hexes.contains(&"F6 F2".to_string())); // DIV DL
    assert!(hexes.contains(&"80 C2 30".to_string())); // ADD DL,30H
    assert!(texts.contains(&"MOV TENS, AL".to_string()));
    assert!(texts.contains(&"MOV ONES, AH".to_string()));
    assert_eq!(texts.last().unwrap(), "RET");
}

#[test]
fn print_adds_tens_and_ones_to_data() {
    let source = "{ int x = 1; print ( x ); }";
    let (token_list, symbol_table) = real_symbol_table(source);
    let generated = generate_object_code(&token_list, &symbol_table);
    assert!(generated.ok, "{:?}", generated.errors);

    // x takes 0000h-0001h; TENS and ONES are 1 byte each: 0002h and 0003h.
    assert_eq!(
        addresses(&generated.data),
        vec![
            "0000 0000 0000 0000",
            "0000 0000 0000 0010",
            "0000 0000 0000 0011",
        ]
    );
    assert_eq!(hexes(&generated.data), vec!["00 00", "00", "00"]);
}

#[test]
fn print_of_out_of_range_literal() {
    let tokens = tokens_of("{ print ( 200 ); }");
    let mut analyzer = SemanticAnalyzer::new(tokens);
    let (is_valid, errors) = analyzer.analyze();

    assert!(!is_valid);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("print only accepts a variable"))
    );
}

#[test]
fn print_of_operation_with_two_digits() {
    let generated = generate("{ x = 200 # 100; print ( x ); }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);
}

// ==================================
// EXPRESSIONS
// ==================================

#[test]
fn compound_expression_uses_stack() {
    let generated = generate("{ x = 2 & (y @ 1); }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let hexes = hexes(&generated.code);

    assert!(hexes.contains(&"50".to_string())); // PUSH AX
    assert!(hexes.contains(&"89 C3".to_string())); // MOV BX,AX
    assert!(hexes.contains(&"58".to_string())); // POP AX
    assert!(hexes.contains(&"F7 E3".to_string())); // MUL BX
}

#[test]
fn sum_with_variable_and_number() {
    let generated = generate("{ x = y @ 5; }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    assert_eq!(
        hexes(&generated.code[..3]),
        vec!["A1 02 00", "05 05 00", "A3 00 00"]
    );
}

#[test]
fn comparison_against_sum() {
    let generated = generate("{ if (x == y @ 1) { y = 2; } }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let hexes = hexes(&generated.code);

    assert!(hexes.contains(&"50".to_string())); // PUSH AX
    assert!(hexes.contains(&"89 C3".to_string())); // MOV BX,AX
    assert!(hexes.contains(&"58".to_string())); // POP AX
    assert!(hexes.contains(&"39 D8".to_string())); // CMP AX,BX
}

// The language handles 0..65535 and MUL/DIV are unsigned, so jumps are too.
#[test]
fn greater_uses_unsigned_jump() {
    let generated = generate("{ if (x > y) { y = 1; } }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let texts = generated
        .code
        .iter()
        .map(|row| row.text.clone())
        .collect::<Vec<_>>();

    assert!(texts.iter().any(|text| text.starts_with("JA ")));
    assert!(!texts.iter().any(|text| text.starts_with("JG ")));
}

#[test]
fn less_uses_unsigned_jump() {
    let generated = generate("{ if (x < y) { y = 1; } }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let texts = generated
        .code
        .iter()
        .map(|row| row.text.clone())
        .collect::<Vec<_>>();

    assert!(texts.iter().any(|text| text.starts_with("JB ")));
    assert!(!texts.iter().any(|text| text.starts_with("JL ")));
}

// The condition parentheses belong to FACTOR, not IF: they are not swallowed.
#[test]
fn if_with_parentheses_and_operator() {
    let generated = generate("{ if (x @ 1) & (y @ 2) { y = 3; } }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let hexes = hexes(&generated.code);

    assert!(hexes.contains(&"F7 E3".to_string())); // MUL BX: the full condition arrived
    assert_eq!(hexes.last().unwrap(), "F4"); // HLT: every token was consumed
}

#[test]
fn while_with_parentheses() {
    let generated = generate("{ while (x @ 1) { y = y @ 1; } }", &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let hexes = hexes(&generated.code);

    assert_eq!(hexes.last().unwrap(), "F4"); // HLT: every token was consumed
    assert!(hexes[hexes.len() - 2].starts_with("E9")); // JMP back to the start
}

// ==================================
// NEAR JUMPS
// ==================================

#[test]
fn near_jump_when_it_fits() {
    let rows = assembled_rows("{ while (x == 0) { y = 1; } }", &symbol_table());
    let all_bytes: Vec<u8> = rows
        .iter()
        .flat_map(|(_, bytes, _)| bytes.clone())
        .collect();

    assert!(all_bytes.windows(2).any(|window| window == [0x0F, 0x84])); // near JE
    assert!(all_bytes.contains(&0xE9)); // near JMP
}

#[test]
fn near_jump_when_it_does_not_fit() {
    let body = " y = y @ 1;".repeat(40);
    let source = format!("{{ while (x == 0) {{{body} }} }}");
    let generated = generate(&source, &symbol_table());
    assert!(generated.ok, "{:?}", generated.errors);

    let hexes = hexes(&generated.code);

    assert!(hexes.iter().any(|hex| hex.starts_with("0F 84"))); // near JE
    assert!(hexes.iter().any(|hex| hex.starts_with("E9"))); // near JMP
}

// ==================================
// ERRORS
// ==================================

#[test]
fn undeclared_variable() {
    let generated = generate("{ z = 1; }", &symbol_table());

    assert!(!generated.ok);
    assert!(
        generated
            .errors
            .iter()
            .any(|error| error.contains("has not been declared"))
    );
}

// Without this guard, source_of and emit_mul_div would panic.
#[test]
fn undeclared_variable_in_expression() {
    let generated = generate("{ x = z @ 1; }", &symbol_table());

    assert!(!generated.ok);
    assert_eq!(
        generated.errors,
        vec!["Line 1: OBJECT CODE ERROR: Variable 'z' has not been declared."]
    );
}

#[test]
fn undeclared_variable_in_mul_div() {
    let generated = generate("{ x = x & z; }", &symbol_table());

    assert!(!generated.ok);
    assert_eq!(
        generated.errors,
        vec!["Line 1: OBJECT CODE ERROR: Variable 'z' has not been declared."]
    );
}

// The generator stops at the first error.
#[test]
fn undeclared_variables_keep_their_line() {
    let generated = generate("{\n x = z @ 1;\n y = w @ 2;\n}", &symbol_table());

    assert!(!generated.ok);
    assert_eq!(
        generated.errors,
        vec!["Line 2: OBJECT CODE ERROR: Variable 'z' has not been declared."]
    );
}

#[test]
fn number_outside_16_bits() {
    let tokens = tokens_of("{ x = 70000; }");
    let mut analyzer = SemanticAnalyzer::new(tokens);
    let (is_valid, errors) = analyzer.analyze();

    assert!(!is_valid);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("does not fit in 16 bits"))
    );
}

// ==================================
// FORMAT
// ==================================

#[test]
fn format_address_test() {
    assert_eq!(format_address(0x2000), "0010 0000 0000 0000");
    assert_eq!(format_address(0x0000), "0000 0000 0000 0000");
    assert_eq!(format_address(0x2002), "0010 0000 0000 0010");
}

#[test]
fn format_binary_test() {
    assert_eq!(
        format_binary(&[0x89, 0x06, 0x00, 0x20]),
        "1000 1001  0000 0110  0000 0000  0010 0000"
    );
}

#[test]
fn format_hex_test() {
    assert_eq!(format_hex(&[0x89, 0x06, 0x00, 0x20]), "89 06 00 20");
}
