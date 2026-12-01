// Encoder tests: every table example, in hex and in nibbles.

use pyngo::encoder::{Operand, encode, encode_jump, jump_size};

fn reg(name: &'static str) -> Operand {
    Operand::Reg(name)
}

fn mem(address: u16) -> Operand {
    Operand::Mem(address)
}

fn based(base: &'static str, displacement: i16) -> Operand {
    Operand::MemBase(base, displacement)
}

fn imm(value: i32) -> Operand {
    Operand::Imm(value)
}

fn hex_of(encoded_bytes: &[u8]) -> String {
    encoded_bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn nibbles_of(encoded_bytes: &[u8]) -> String {
    // Two nibbles per byte, separated by ONE space; bytes separated by TWO.
    encoded_bytes
        .iter()
        .map(|byte| format!("{:04b} {:04b}", byte >> 4, byte & 0x0F))
        .collect::<Vec<_>>()
        .join("  ")
}

fn check(mnemonic: &str, operands: &[Operand], expected: &str) {
    let result = encode(mnemonic, operands, None).expect("encode");
    assert_eq!(hex_of(&result), expected);
}

// ==================================
// MOV
// ==================================

#[test]
fn mov_mem_reg() {
    check("MOV", &[mem(0x2000), reg("BX")], "89 1E 00 20");
}

#[test]
fn mov_reg_mem() {
    check("MOV", &[reg("BX"), mem(0x2000)], "8B 1E 00 20");
}

#[test]
fn mov_reg_reg() {
    check("MOV", &[reg("AX"), reg("BX")], "89 D8");
}

#[test]
fn mov_reg_imm() {
    check("MOV", &[reg("AX"), imm(5)], "B8 05 00");
}

#[test]
fn mov_mem_imm() {
    check("MOV", &[mem(0x2000), imm(5)], "C7 06 00 20 05 00");
}

#[test]
fn mov_mem_d8_reg() {
    check("MOV", &[based("BP", -4), reg("AX")], "89 46 FC");
}

#[test]
fn mov_reg_mem_d8() {
    check("MOV", &[reg("AX"), based("BP", -4)], "8B 46 FC");
}

#[test]
fn mov_mem_d8_imm() {
    check("MOV", &[based("BP", -4), imm(5)], "C7 46 FC 05 00");
}

#[test]
fn mov_ax_mem() {
    check("MOV", &[reg("AX"), mem(0x2000)], "A1 00 20");
}

#[test]
fn mov_mem_ax() {
    check("MOV", &[mem(0x2000), reg("AX")], "A3 00 20");
}

#[test]
fn mov_dx_zero() {
    check("MOV", &[reg("DX"), imm(0)], "BA 00 00");
    assert_eq!(
        nibbles_of(&encode("MOV", &[reg("DX"), imm(0)], None).unwrap()),
        "1011 1010  0000 0000  0000 0000"
    );
}

// ==================================
// 8-bit MOV (used by print)
// ==================================

#[test]
fn mov_reg8_imm8() {
    check("MOV", &[reg("DL"), imm(10)], "B2 0A");
    check("MOV", &[reg("AH"), imm(2)], "B4 02");
}

#[test]
fn mov_mem_reg8() {
    check("MOV", &[mem(0x2000), reg("AL")], "88 06 00 20");
    check("MOV", &[mem(0x2000), reg("AH")], "88 26 00 20");
}

#[test]
fn mov_reg8_mem() {
    check("MOV", &[reg("DL"), mem(0x2000)], "8A 16 00 20");
}

#[test]
fn mov_reg8_reg8() {
    check("MOV", &[reg("DL"), reg("AL")], "88 C2");
}

// ==================================
// ADD (@)
// ==================================

#[test]
fn add_mem_reg() {
    check("ADD", &[mem(0x2000), reg("AX")], "01 06 00 20");
}

#[test]
fn add_reg_mem() {
    check("ADD", &[reg("AX"), mem(0x2000)], "03 06 00 20");
}

#[test]
fn add_reg_reg() {
    check("ADD", &[reg("AX"), reg("BX")], "01 D8");
}

#[test]
fn add_ax_imm() {
    check("ADD", &[reg("AX"), imm(5)], "05 05 00");
}

#[test]
fn add_reg_imm() {
    check("ADD", &[reg("BX"), imm(5)], "81 C3 05 00");
}

#[test]
fn add_mem_imm() {
    check("ADD", &[mem(0x2000), imm(5)], "81 06 00 20 05 00");
}

#[test]
fn add_reg_imm8() {
    assert_eq!(
        hex_of(&encode("ADD", &[reg("BX"), imm(5)], Some("imm8")).unwrap()),
        "83 C3 05"
    );
}

#[test]
fn add_mem_imm8() {
    assert_eq!(
        hex_of(&encode("ADD", &[mem(0x2000), imm(5)], Some("imm8")).unwrap()),
        "83 06 00 20 05"
    );
}

#[test]
fn add_ax_mem_d8() {
    check("ADD", &[reg("AX"), based("BP", -4)], "03 46 FC");
}

// ==================================
// SUB (#)
// ==================================

#[test]
fn sub_reg_reg() {
    check("SUB", &[reg("AX"), reg("BX")], "29 D8");
}

#[test]
fn sub_ax_imm() {
    check("SUB", &[reg("AX"), imm(5)], "2D 05 00");
}

#[test]
fn sub_reg_imm() {
    check("SUB", &[reg("BX"), imm(5)], "81 EB 05 00");
}

#[test]
fn sub_mem_imm() {
    check("SUB", &[mem(0x2000), imm(5)], "81 2E 00 20 05 00");
}

// ==================================
// CMP (==, >, <)
// ==================================

#[test]
fn cmp_reg_reg() {
    check("CMP", &[reg("AX"), reg("BX")], "39 D8");
}

#[test]
fn cmp_ax_imm() {
    check("CMP", &[reg("AX"), imm(0)], "3D 00 00");
}

#[test]
fn cmp_ax_mem() {
    check("CMP", &[reg("AX"), mem(0x2000)], "3B 06 00 20");
}

// ==================================
// MUL (&) and DIV (|)
// ==================================

#[test]
fn mul_reg() {
    let result = encode("MUL", &[reg("BX")], None).unwrap();

    assert_eq!(hex_of(&result), "F7 E3");
    assert_eq!(nibbles_of(&result), "1111 0111  1110 0011");
}

#[test]
fn mul_cx() {
    check("MUL", &[reg("CX")], "F7 E1");
}

#[test]
fn mul_direct_mem() {
    let result = encode("MUL", &[mem(0x2000)], None).unwrap();

    assert_eq!(hex_of(&result), "F7 26 00 20");
    assert_eq!(
        nibbles_of(&result),
        "1111 0111  0010 0110  0000 0000  0010 0000"
    );
}

#[test]
fn mul_mem_d8() {
    check("MUL", &[based("BP", -4)], "F7 66 FC");
}

#[test]
fn mul_mem_d16() {
    check("MUL", &[based("BP", 0x1234)], "F7 A6 34 12");
}

#[test]
fn div_reg() {
    let result = encode("DIV", &[reg("BX")], None).unwrap();

    assert_eq!(hex_of(&result), "F7 F3");
    assert_eq!(nibbles_of(&result), "1111 0111  1111 0011");
}

#[test]
fn div_direct_mem() {
    let result = encode("DIV", &[mem(0x2000)], None).unwrap();

    assert_eq!(hex_of(&result), "F7 36 00 20");
    assert_eq!(
        nibbles_of(&result),
        "1111 0111  0011 0110  0000 0000  0010 0000"
    );
}

#[test]
fn div_mem_d8() {
    check("DIV", &[based("BP", -4)], "F7 76 FC");
}

#[test]
fn div_mem_d16() {
    check("DIV", &[based("BP", 0x1234)], "F7 B6 34 12");
}

// 8-bit DIV: F6 /6. Divides AX by DL (quotient in AL, remainder in AH).
#[test]
fn div_reg8() {
    check("DIV", &[reg("DL")], "F6 F2");
}

// 8-bit ADD with immediate: 80 /0. Turns a digit into ASCII (+30H).
#[test]
fn add_reg8_imm8() {
    check("ADD", &[reg("DL"), imm(0x30)], "80 C2 30");
}

#[test]
fn int_21h() {
    check("INT", &[imm(0x21)], "CD 21");
}

// ==================================
// JUMPS, CALLS AND STACK
// ==================================

#[test]
fn near_jmp() {
    // Displacement = 0x0103 - (0 + 3) = 0x0100
    assert_eq!(hex_of(&encode_jump("JMP", 0x0103, 0).unwrap()), "E9 00 01");
}

#[test]
fn near_je() {
    // Displacement = 0x0104 - (0 + 4) = 0x0100
    assert_eq!(
        hex_of(&encode_jump("JE", 0x0104, 0).unwrap()),
        "0F 84 00 01"
    );
}

#[test]
fn near_jne() {
    assert_eq!(
        hex_of(&encode_jump("JNE", 0x0104, 0).unwrap()),
        "0F 85 00 01"
    );
}

#[test]
fn near_ja() {
    assert_eq!(
        hex_of(&encode_jump("JA", 0x0104, 0).unwrap()),
        "0F 87 00 01"
    );
}

#[test]
fn near_jb() {
    assert_eq!(
        hex_of(&encode_jump("JB", 0x0104, 0).unwrap()),
        "0F 82 00 01"
    );
}

#[test]
fn near_jae() {
    assert_eq!(
        hex_of(&encode_jump("JAE", 0x0104, 0).unwrap()),
        "0F 83 00 01"
    );
}

#[test]
fn near_jbe() {
    assert_eq!(
        hex_of(&encode_jump("JBE", 0x0104, 0).unwrap()),
        "0F 86 00 01"
    );
}

#[test]
fn near_call() {
    // Displacement = 0x0013 - (0 + 3) = 0x0010
    assert_eq!(hex_of(&encode_jump("CALL", 0x0013, 0).unwrap()), "E8 10 00");
}

#[test]
fn ret() {
    check("RET", &[], "C3");
}

#[test]
fn push_reg() {
    check("PUSH", &[reg("AX")], "50");
    check("PUSH", &[reg("BX")], "53");
    check("PUSH", &[reg("DX")], "52");
}

#[test]
fn pop_reg() {
    check("POP", &[reg("AX")], "58");
    check("POP", &[reg("BX")], "5B");
    check("POP", &[reg("DX")], "5A");
}

#[test]
fn hlt() {
    check("HLT", &[], "F4");
}

// ==================================
// SIZES AND ERRORS
// ==================================

#[test]
fn jump_sizes() {
    assert_eq!(jump_size("JMP"), 3);
    assert_eq!(jump_size("CALL"), 3);
    assert_eq!(jump_size("JE"), 4);
    assert_eq!(jump_size("JA"), 4);
}

#[test]
fn imm8_out_of_range() {
    assert!(encode("ADD", &[reg("BX"), imm(300)], Some("imm8")).is_err());
}

#[test]
fn large_immediate() {
    assert!(encode("MOV", &[reg("AX"), imm(70000)], None).is_err());
}
