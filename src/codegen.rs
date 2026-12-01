use std::collections::HashMap;

use serde::Serialize;

use crate::cursor::TokenCursor;
use crate::encoder::{EncoderError, Operand, encode, encode_jump};
use crate::symbols::SymbolTable;
use crate::tokens::{Token, TokenKind};

// Object code: tokens + symbol table -> 16-bit x86 bytes. Every expression
// leaves its result in AX.

const DATA_BASE: u16 = 0x0000; // DATA and CODE are different segments: both start at 0
const CODE_BASE: u16 = 0x0000;

const AX: Operand = Operand::Reg("AX");
const BX: Operand = Operand::Reg("BX");
const BP: Operand = Operand::Reg("BP");
const DX: Operand = Operand::Reg("DX");
const SP: Operand = Operand::Reg("SP");
const AL: Operand = Operand::Reg("AL");
const AH: Operand = Operand::Reg("AH");
const DL: Operand = Operand::Reg("DL");

const ARITHMETIC: &[TokenKind] = &[
    TokenKind::At,
    TokenKind::Hash,
    TokenKind::Ampersand,
    TokenKind::Pipe,
];

/// One row of the DATA or CODE panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PanelRow {
    pub address: String,
    pub content: String,
    pub hex: String,
    pub text: String,
}

pub type AssembledRow = (u16, Vec<u8>, String);

/// Something that this phase cannot generate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenError(pub String);

impl std::fmt::Display for CodegenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for CodegenError {}

impl From<EncoderError> for CodegenError {
    fn from(error: EncoderError) -> Self {
        CodegenError(error.0)
    }
}

enum ObjectItem {
    Label(String),
    Instruction {
        mnemonic: String,
        operands: Vec<Operand>,
        force: Option<&'static str>,
        text: String,
    },
    Jump {
        mnemonic: String,
        label: String,
    },
}

#[derive(Clone, Copy)]
enum NextOperand {
    Sum,
    Term,
    Factor,
}

fn comparison_jump(kind: TokenKind) -> Option<&'static str> {
    match kind {
        TokenKind::Eq => Some("JE"),
        TokenKind::Greater => Some("JA"),
        TokenKind::Less => Some("JB"),
        _ => None,
    }
}

fn is_comparison(kind: TokenKind) -> bool {
    comparison_jump(kind).is_some()
}

pub fn operand_text(operand: &Operand) -> String {
    match operand {
        Operand::Reg(name) => (*name).to_string(),
        Operand::Imm(value) => value.to_string(),
        Operand::Mem(address) => format!("[{address:04X}h]"),
        Operand::MemBase(base, displacement) => format!("[{base}{displacement:+}]"),
    }
}

pub struct CodeGenerator {
    cursor: TokenCursor,
    symbol_table: SymbolTable,
    addresses: Vec<(String, u16)>,
    has_print: bool,
    items: Vec<ObjectItem>,
    label_number: usize,
}

impl CodeGenerator {
    pub fn new(tokens: Vec<Token>, symbol_table: &SymbolTable) -> Self {
        let mut addresses = Vec::new();
        let mut address = DATA_BASE;

        // int: 2 bytes · bool: 1 byte
        for (name, data_type) in symbol_table.iter() {
            addresses.push((name.to_string(), address));
            address += if data_type == "bool" { 1 } else { 2 };
        }

        let has_print = tokens.iter().any(|token| token.kind == TokenKind::Print);

        if has_print {
            // TENS and ONES: 1 byte each, after the variables
            addresses.push(("TENS".to_string(), address));
            addresses.push(("ONES".to_string(), address + 1));
        }

        CodeGenerator {
            cursor: TokenCursor::new(tokens),
            symbol_table: symbol_table.clone(),
            addresses,
            has_print,
            items: Vec::new(),
            label_number: 0,
        }
    }

    pub fn generate(&mut self) -> Result<Vec<AssembledRow>, CodegenError> {
        self.block()?;
        self.emit("HLT", Vec::new(), None, "");
        if self.has_print {
            self.print_routine();
        }
        assemble(&self.items)
    }

    pub fn data_rows(&self) -> Vec<PanelRow> {
        self.addresses
            .iter()
            .map(|(name, address)| {
                let data_type = self.symbol_table.get(name).unwrap_or("byte");
                let size = if data_type == "int" { 2 } else { 1 };
                panel_row(*address, &vec![0; size], &format!("{name} : {data_type}"))
            })
            .collect()
    }

    // ---------- statements ----------

    // { DECL_LIST }: used by the program, if and while
    fn block(&mut self) -> Result<(), CodegenError> {
        self.cursor.advance_if(TokenKind::Lbrace);
        while !self.cursor.current_is(TokenKind::Rbrace) && !self.cursor.current_is(TokenKind::Eof)
        {
            self.decl()?;
            self.cursor.advance_if(TokenKind::Semicolon);
        }
        self.cursor.advance_if(TokenKind::Rbrace);
        Ok(())
    }

    fn decl(&mut self) -> Result<(), CodegenError> {
        match self.cursor.current_kind() {
            TokenKind::If => self.if_stmt(),
            TokenKind::While => self.while_stmt(),
            TokenKind::Print => {
                self.print_stmt()?;
                Ok(())
            }
            // VAR_DECL and ASSIGNMENT generate the same code
            _ => self.assignment(),
        }
    }

    // [int | bool] ID = EXPRESSION
    fn assignment(&mut self) -> Result<(), CodegenError> {
        if matches!(self.cursor.current_kind(), TokenKind::Int | TokenKind::Bool) {
            self.cursor.advance();
        }

        let name = self.cursor.current_token().clone();
        self.cursor.advance(); // ID
        self.cursor.advance(); // =
        self.expression()?;

        // bool = 1 byte
        let register = if self.symbol_table.get(&name.lexeme) == Some("bool") {
            AL
        } else {
            AX
        };

        let address = self.address_of(&name)?;
        self.emit("MOV", vec![Operand::Mem(address), register], None, "");
        Ok(())
    }

    // jump if the expression is 0
    fn condition(&mut self, false_label: &str) -> Result<(), CodegenError> {
        self.cursor.advance(); // if / while
        self.expression()?;
        self.emit("CMP", vec![AX, Operand::Imm(0)], None, "");
        self.jump("JE", false_label);
        Ok(())
    }

    fn if_stmt(&mut self) -> Result<(), CodegenError> {
        let false_label = self.new_label("IF_FALSE");
        self.condition(&false_label)?;
        self.block()?;
        self.label(&false_label);
        Ok(())
    }

    fn while_stmt(&mut self) -> Result<(), CodegenError> {
        let start = self.new_label("WHILE_START");
        let end = self.new_label("WHILE_END");
        self.label(&start);
        self.condition(&end)?;
        self.block()?;
        self.jump("JMP", &start);
        self.label(&end);
        Ok(())
    }

    fn print_stmt(&mut self) -> Result<(), CodegenError> {
        self.cursor.advance(); // print
        self.cursor.advance(); // (
        let name = self.cursor.current_token().clone();
        self.cursor.advance(); // ID
        self.cursor.advance(); // )

        let address = self.address_of(&name)?;
        self.emit("MOV", vec![AX, Operand::Mem(address)], None, "");
        self.emit("PUSH", vec![AX], None, "");
        self.jump("CALL", "print_routine");
        self.emit("ADD", vec![SP, Operand::Imm(2)], Some("imm8"), "");
        Ok(())
    }

    // same as IR: DIV DL, TENS, ONES, INT 21H
    fn print_routine(&mut self) {
        let tens = self.address_of_name("TENS").unwrap_or(0);
        let ones = self.address_of_name("ONES").unwrap_or(0);

        self.label("print_routine");
        // BP-relative addressing reads SS, where PUSH stored the argument.
        self.emit("MOV", vec![BP, SP], None, "");
        self.emit("MOV", vec![AX, Operand::MemBase("BP", 2)], None, "");
        self.emit("MOV", vec![DL, Operand::Imm(10)], None, "");
        self.emit("DIV", vec![DL], None, "");
        self.emit("MOV", vec![Operand::Mem(tens), AL], None, "MOV TENS, AL");
        self.emit("MOV", vec![Operand::Mem(ones), AH], None, "MOV ONES, AH");

        for (address, name) in [(tens, "TENS"), (ones, "ONES")] {
            self.emit(
                "MOV",
                vec![DL, Operand::Mem(address)],
                None,
                &format!("MOV DL, {name}"),
            );
            self.emit("ADD", vec![DL, Operand::Imm(0x30)], None, "ADD DL, 30H");
            self.emit("MOV", vec![AH, Operand::Imm(2)], None, "MOV AH, 02H");
            self.emit("INT", vec![Operand::Imm(0x21)], None, "INT 21H");
        }

        self.emit("RET", Vec::new(), None, "");
    }

    // ---------- expressions ----------

    // SUM [ (== | > | <) SUM ]: leaves 0 or 1 in AX
    fn expression(&mut self) -> Result<(), CodegenError> {
        self.sum()?;

        let kind = self.cursor.current_kind();
        if is_comparison(kind) {
            self.cursor.advance();
            self.operate("CMP", NextOperand::Sum)?;

            let true_label = self.new_label("CMP_TRUE");
            let end_label = self.new_label("CMP_END");

            self.jump(comparison_jump(kind).expect("comparison"), &true_label);
            self.emit("MOV", vec![AX, Operand::Imm(0)], None, "");
            self.jump("JMP", &end_label);
            self.label(&true_label);
            self.emit("MOV", vec![AX, Operand::Imm(1)], None, "");
            self.label(&end_label);
        }

        Ok(())
    }

    fn sum(&mut self) -> Result<(), CodegenError> {
        self.binary(
            &[(TokenKind::At, "ADD"), (TokenKind::Hash, "SUB")],
            NextOperand::Term,
        )
    }

    fn term(&mut self) -> Result<(), CodegenError> {
        self.binary(
            &[(TokenKind::Ampersand, "MUL"), (TokenKind::Pipe, "DIV")],
            NextOperand::Factor,
        )
    }

    fn binary(
        &mut self,
        operators: &[(TokenKind, &'static str)],
        next_operand: NextOperand,
    ) -> Result<(), CodegenError> {
        self.read_operand(next_operand)?;

        while let Some((_, mnemonic)) = operators
            .iter()
            .find(|(kind, _)| *kind == self.cursor.current_kind())
        {
            let mnemonic = *mnemonic;
            self.cursor.advance();
            self.operate(mnemonic, next_operand)?;
        }

        Ok(())
    }

    fn read_operand(&mut self, next_operand: NextOperand) -> Result<(), CodegenError> {
        match next_operand {
            NextOperand::Sum => self.sum(),
            NextOperand::Term => self.term(),
            NextOperand::Factor => self.factor(),
        }
    }

    /// AX = AX <mnemonic> right-hand side. MUL and DIV work with BX.
    fn operate(&mut self, mnemonic: &'static str, right: NextOperand) -> Result<(), CodegenError> {
        let simple = self.is_simple();
        let mul_div = mnemonic == "MUL" || mnemonic == "DIV";

        if simple && !mul_div {
            // ADD AX,[x] · SUB AX,1 · CMP AX,5
            let source = self.source()?;
            self.emit(mnemonic, vec![AX, source], None, "");
            return Ok(());
        }

        if simple {
            let source = self.source()?;
            self.emit("MOV", vec![BX, source], None, "");
        } else {
            // compound right-hand side (or bool): AX waits on the stack
            self.emit("PUSH", vec![AX], None, "");
            self.read_operand(right)?;
            self.emit("MOV", vec![BX, AX], None, "");
            self.emit("POP", vec![AX], None, "");
        }

        if mnemonic == "DIV" {
            self.emit("MOV", vec![DX, Operand::Imm(0)], None, "");
        }

        if mul_div {
            self.emit(mnemonic, vec![BX], None, "");
        } else {
            self.emit(mnemonic, vec![AX, BX], None, "");
        }

        Ok(())
    }

    // ID | NUM | BOOL | ( EXPRESSION )
    fn factor(&mut self) -> Result<(), CodegenError> {
        if self.cursor.current_is(TokenKind::Lparen) {
            self.cursor.advance();
            self.expression()?;
            self.cursor.advance();
            return Ok(());
        }

        let token = self.cursor.current_token().clone();

        if matches!(token.kind, TokenKind::True | TokenKind::False) {
            let source = self.source()?;
            self.emit("MOV", vec![AL, source], None, "");
            self.emit("MOV", vec![AH, Operand::Imm(0)], None, "");
        } else if self.symbol_table.get(&token.lexeme) == Some("bool") {
            // 1 byte: load AL and clear AH
            let address = self.address_of(&token)?;
            self.emit("MOV", vec![AL, Operand::Mem(address)], None, "");
            self.emit("MOV", vec![AH, Operand::Imm(0)], None, "");
            self.cursor.advance();
        } else {
            let source = self.source()?;
            self.emit("MOV", vec![AX, source], None, "");
        }

        Ok(())
    }

    // a single int ID / NUM, with no operator after it
    fn is_simple(&self) -> bool {
        let token = self.cursor.current_token();

        matches!(token.kind, TokenKind::Id | TokenKind::Num)
            && self.symbol_table.get(&token.lexeme) != Some("bool")
            && !self.cursor.next_is_any(ARITHMETIC)
    }

    // ID -> [address] · NUM -> number · true / false -> 1 / 0
    fn source(&mut self) -> Result<Operand, CodegenError> {
        let token = self.cursor.current_token().clone();
        self.cursor.advance();

        if token.kind == TokenKind::Id {
            return Ok(Operand::Mem(self.address_of(&token)?));
        }

        if token.kind == TokenKind::Num {
            let value = token.lexeme.parse::<i32>().map_err(|_| {
                CodegenError(format!(
                    "Line {}: OBJECT CODE ERROR: The number does not fit in 16 bits (0..65535).",
                    token.line
                ))
            })?;
            return Ok(Operand::Imm(value));
        }

        Ok(Operand::Imm(i32::from(token.kind == TokenKind::True)))
    }

    fn address_of(&self, token: &Token) -> Result<u16, CodegenError> {
        self.address_of_name(&token.lexeme).ok_or_else(|| {
            CodegenError(format!(
                "Line {}: OBJECT CODE ERROR: Variable '{}' has not been declared.",
                token.line, token.lexeme
            ))
        })
    }

    fn address_of_name(&self, name: &str) -> Option<u16> {
        self.addresses
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, address)| *address)
    }

    // ---------- emission ----------

    fn emit(
        &mut self,
        mnemonic: &str,
        operands: Vec<Operand>,
        force: Option<&'static str>,
        text: &str,
    ) {
        let parts = operands
            .iter()
            .map(operand_text)
            .collect::<Vec<_>>()
            .join(", ");

        let default_text = format!("{mnemonic} {parts}");
        let text = if text.is_empty() {
            default_text.trim().to_string()
        } else {
            text.to_string()
        };

        self.items.push(ObjectItem::Instruction {
            mnemonic: mnemonic.to_string(),
            operands,
            force,
            text,
        });
    }

    fn jump(&mut self, mnemonic: &str, label: &str) {
        self.items.push(ObjectItem::Jump {
            mnemonic: mnemonic.to_string(),
            label: label.to_string(),
        });
    }

    fn label(&mut self, name: &str) {
        self.items.push(ObjectItem::Label(name.to_string()));
    }

    fn new_label(&mut self, prefix: &str) -> String {
        self.label_number += 1;
        format!("{prefix}_{}", self.label_number)
    }
}

/// Two passes: the first computes addresses; the second already knows jump targets.
fn assemble(items: &[ObjectItem]) -> Result<Vec<AssembledRow>, CodegenError> {
    let mut destinations: HashMap<String, u16> = HashMap::new();
    let mut rows = Vec::new();

    for _ in 0..2 {
        rows = Vec::new();
        let mut position = CODE_BASE;

        for item in items {
            match item {
                ObjectItem::Label(name) => {
                    destinations.insert(name.clone(), position);
                    continue;
                }
                ObjectItem::Jump { mnemonic, label } => {
                    let destination = destinations.get(label).copied().unwrap_or(0);
                    let code = encode_jump(mnemonic, destination, position)?;
                    rows.push((position, code, format!("{mnemonic} {label}")));
                }
                ObjectItem::Instruction {
                    mnemonic,
                    operands,
                    force,
                    text,
                } => {
                    let code = encode(mnemonic, operands, *force)?;
                    rows.push((position, code, text.clone()));
                }
            }

            let (_, code, _) = rows.last().expect("just pushed");
            position += code.len() as u16;
        }
    }

    Ok(rows)
}

pub fn format_address(address: u16) -> String {
    [12, 8, 4, 0]
        .iter()
        .map(|shift| format!("{:04b}", (address >> shift) & 0xF))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn format_binary(code: &[u8]) -> String {
    code.iter()
        .map(|byte| format!("{:04b} {:04b}", byte >> 4, byte & 0xF))
        .collect::<Vec<_>>()
        .join("  ")
}

pub fn format_hex(code: &[u8]) -> String {
    code.iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// One panel row: ADDRESS and CONTENT in nibbles (4 bits), HEX in bytes.
pub fn panel_row(address: u16, code: &[u8], text: &str) -> PanelRow {
    PanelRow {
        address: format_address(address),
        content: format_binary(code),
        hex: format_hex(code),
        text: text.to_string(),
    }
}

pub struct ObjectCode {
    pub ok: bool,
    pub data: Vec<PanelRow>,
    pub code: Vec<PanelRow>,
    pub errors: Vec<String>,
}

pub fn generate_object_code(tokens: &[Token], symbol_table: &SymbolTable) -> ObjectCode {
    let mut generator = CodeGenerator::new(tokens.to_vec(), symbol_table);

    let rows = match generator.generate() {
        Ok(rows) => rows,
        Err(error) => {
            return ObjectCode {
                ok: false,
                data: Vec::new(),
                code: Vec::new(),
                errors: vec![error.0],
            };
        }
    };

    let data = generator.data_rows();
    let code = rows
        .iter()
        .map(|(address, bytes, text)| panel_row(*address, bytes, text))
        .collect();

    ObjectCode {
        ok: true,
        data,
        code,
        errors: vec!["Object code OK".to_string()],
    }
}
