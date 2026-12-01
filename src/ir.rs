use crate::cursor::TokenCursor;
use crate::symbols::SymbolTable;
use crate::tokens::{Token, TokenKind};

// IR: symbol table + tokens -> rows with 3 fields (Name, Operator, Attribute).
// Every expression is computed in AX and only simple operands are allowed
// (variable, number or true/false). Bools are DB: loaded into AL with AH = 0.

/// A construct that this simple version of the generator cannot produce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IRError(pub String);

impl std::fmt::Display for IRError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for IRError {}

pub type IrRow = (String, String, String);

const HEADER: &[(&str, &str, &str)] = &[
    ("", "TITLE", "Pyngo"),
    ("", ".MODEL", "Small"),
    ("", ".486", ""),
    ("", ".STACK", ""),
    ("", "", ""),
    ("", ".DATA", ""),
];

const CODE: &[(&str, &str, &str)] = &[
    ("", "", ""),
    ("", ".CODE", ""),
    ("MAIN", "PROC", "FAR"),
    ("", ".STARTUP", ""),
    ("", "", ""),
];

const FOOTER: &[(&str, &str, &str)] = &[
    ("", "", ""),
    ("", ".EXIT", ""),
    ("MAIN", "ENDP", ""),
    ("", "", ""),
    ("", "END", ""),
];

const FORBIDDEN_AFTER_SUM: &[TokenKind] = &[TokenKind::Ampersand, TokenKind::Pipe];
const FORBIDDEN_AFTER_COMPARISON: &[TokenKind] = &[
    TokenKind::At,
    TokenKind::Hash,
    TokenKind::Ampersand,
    TokenKind::Pipe,
];

fn jump_if_false(kind: TokenKind) -> Option<&'static str> {
    match kind {
        TokenKind::Less => Some("JAE"),
        TokenKind::Greater => Some("JBE"),
        TokenKind::Eq => Some("JNE"),
        _ => None,
    }
}

fn set_if_true(kind: TokenKind) -> Option<&'static str> {
    match kind {
        TokenKind::Eq => Some("SETE"),
        TokenKind::Greater => Some("SETA"),
        TokenKind::Less => Some("SETB"),
        _ => None,
    }
}

fn is_set_if_true(kind: TokenKind) -> bool {
    set_if_true(kind).is_some()
}

pub struct IRGenerator {
    cursor: TokenCursor,
    rows: Vec<IrRow>,
    label_number: usize,
    symbol_table: SymbolTable,
}

impl IRGenerator {
    pub fn new(tokens: Vec<Token>, symbol_table: &SymbolTable) -> Self {
        IRGenerator {
            cursor: TokenCursor::new(tokens),
            rows: Vec::new(),
            label_number: 0,
            symbol_table: symbol_table.clone(),
        }
    }

    // ---------- statements ----------

    // { DECL_LIST }: used by the program, if and while
    fn block(&mut self) -> Result<(), IRError> {
        self.cursor.advance_if(TokenKind::Lbrace);
        while !self.cursor.current_is(TokenKind::Rbrace) && !self.cursor.current_is(TokenKind::Eof)
        {
            self.decl()?;
            self.cursor.advance_if(TokenKind::Semicolon);
        }
        self.cursor.advance_if(TokenKind::Rbrace);
        Ok(())
    }

    fn decl(&mut self) -> Result<(), IRError> {
        match self.cursor.current_kind() {
            TokenKind::If => self.if_stmt(),
            TokenKind::While => self.while_stmt(),
            TokenKind::Print => {
                self.print_stmt();
                Ok(())
            }
            // VAR_DECL and ASSIGNMENT generate the same code
            _ => self.assignment(),
        }
    }

    // [int | bool] ID = EXPRESSION
    fn assignment(&mut self) -> Result<(), IRError> {
        if matches!(self.cursor.current_kind(), TokenKind::Int | TokenKind::Bool) {
            self.cursor.advance();
        }
        let name = self.cursor.current_token().lexeme.clone();
        self.cursor.advance(); // ID
        self.cursor.advance(); // =
        self.expression()?;
        let register = if self.symbol_table.get(&name) == Some("bool") {
            "AL"
        } else {
            "AX"
        };
        self.emit(&format!("MOV {name}, {register}"));
        Ok(())
    }

    // Jump to false_label if the condition is false. A simple comparison (a < b)
    // uses CMP + a direct jump; any other expression is evaluated and compared with 0.
    fn condition(&mut self, name: &str, false_label: &str) -> Result<(), IRError> {
        self.cursor.advance(); // if / while
        self.cursor.advance_if(TokenKind::Lparen);

        if self.is_comparison() {
            let operator = self.compare()?;
            let mnemonic = jump_if_false(operator).expect("comparison operator");
            self.emit(&format!("{mnemonic} {false_label}"));
        } else {
            self.expression()?;
            self.emit("CMP AX, 0");
            self.emit(&format!("JE {false_label}"));
        }

        self.cursor.advance_if(TokenKind::Rparen);

        if !self.cursor.current_is(TokenKind::Lbrace) {
            return Err(IRError(format!(
                "In the {name}, parentheses must surround the entire condition."
            )));
        }

        Ok(())
    }

    fn if_stmt(&mut self) -> Result<(), IRError> {
        let false_label = self.new_label("IF_FALSE");
        self.condition("if", &false_label)?;
        self.block()?;
        self.label(&false_label);
        Ok(())
    }

    fn while_stmt(&mut self) -> Result<(), IRError> {
        let start = self.new_label("WHILE_START");
        let end = self.new_label("WHILE_END");
        self.label(&start);
        self.condition("while", &end)?;
        self.block()?;
        self.emit(&format!("JMP {start}"));
        self.label(&end);
        Ok(())
    }

    // Load the variable into AX, divide by 10 to get the digits and print them with INT 21H.
    fn print_stmt(&mut self) {
        self.cursor.advance(); // print
        self.cursor.advance(); // (
        let name = self.cursor.current_token().lexeme.clone();
        self.cursor.advance(); // ID
        self.cursor.advance(); // )
        self.emit(&format!("MOV AX, {name}"));
        self.emit("MOV DL, 10");
        self.emit("DIV DL");
        self.emit("MOV TENS, AL");
        self.emit("MOV ONES, AH");
        for digit in ["TENS", "ONES"] {
            self.emit(&format!("MOV DL, {digit}"));
            self.emit("ADD DL, 30H");
            self.emit("MOV AH, 02H");
            self.emit("INT 21H");
        }
    }

    // ---------- expressions ----------

    // COMPARISON | SUM
    fn expression(&mut self) -> Result<(), IRError> {
        if self.is_comparison() {
            let operator = self.compare()?;
            let mnemonic = set_if_true(operator).expect("comparison operator");
            self.emit(&format!("{mnemonic} AL"));
            self.emit("MOV AH, 0");
            return Ok(());
        }

        self.sum()?;

        if is_set_if_true(self.cursor.current_kind()) {
            return Err(IRError(
                "In a comparison, both sides must be simple operands.".to_string(),
            ));
        }

        Ok(())
    }

    // a (== | > | <) b: sets the flags and returns the operator
    fn compare(&mut self) -> Result<TokenKind, IRError> {
        let left = self.operand()?;
        self.load_into_ax(&left);

        let operator = self.cursor.current_kind();
        self.cursor.advance();

        let right = self.operand()?;
        self.require_simple("the comparison", FORBIDDEN_AFTER_COMPARISON)?;

        let is_bool =
            self.symbol_table.get(&right) == Some("bool") || right == "true" || right == "false";
        let right_text = if right == "true" {
            "1".to_string()
        } else if right == "false" {
            "0".to_string()
        } else {
            right
        };

        self.emit(&format!(
            "CMP {}, {right_text}",
            if is_bool { "AL" } else { "AX" }
        ));

        Ok(operator)
    }

    // TERM [ ( @ | # ) OPERAND ]*
    fn sum(&mut self) -> Result<(), IRError> {
        self.term()?;

        while matches!(self.cursor.current_kind(), TokenKind::At | TokenKind::Hash) {
            let mnemonic = if self.cursor.current_is(TokenKind::At) {
                "ADD"
            } else {
                "SUB"
            };

            self.cursor.advance();

            let right = self.operand()?;
            self.require_simple("the addition or subtraction", FORBIDDEN_AFTER_SUM)?;
            self.emit(&format!("{mnemonic} AX, {right}"));
        }

        Ok(())
    }

    // OPERAND [ ( & | | ) OPERAND ]*
    fn term(&mut self) -> Result<(), IRError> {
        let operand = self.operand()?;
        self.load_into_ax(&operand);

        while matches!(
            self.cursor.current_kind(),
            TokenKind::Ampersand | TokenKind::Pipe
        ) {
            let mnemonic = self.cursor.current_kind();
            self.cursor.advance();

            let right = self.operand()?;
            self.emit(&format!("MOV BX, {right}"));

            if mnemonic == TokenKind::Ampersand {
                self.emit("MUL BX");
            } else {
                self.emit("MOV DX, 0");
                self.emit("DIV BX");
            }
        }

        Ok(())
    }

    // ID | NUM | true | false, as text
    fn operand(&mut self) -> Result<String, IRError> {
        let token = self.cursor.current_token().clone();

        if matches!(token.kind, TokenKind::True | TokenKind::False) {
            self.cursor.advance();
            return Ok(token.lexeme);
        }

        if matches!(token.kind, TokenKind::Id | TokenKind::Num) {
            self.cursor.advance();
            return Ok(token.lexeme);
        }

        if token.kind == TokenKind::Lparen {
            return Err(IRError(
                "Parentheses are not allowed inside an expression.".to_string(),
            ));
        }

        Err(IRError(
            "Expected a variable, a number, or true/false.".to_string(),
        ))
    }

    // a bool is DB: load into AL and leave AH = 0
    fn load_into_ax(&mut self, operand: &str) {
        if self.symbol_table.get(operand) == Some("bool") || operand == "true" || operand == "false"
        {
            let value = if operand == "true" {
                "1"
            } else if operand == "false" {
                "0"
            } else {
                operand
            };
            self.emit(&format!("MOV AL, {value}"));
            self.emit("MOV AH, 0");
        } else {
            self.emit(&format!("MOV AX, {operand}"));
        }
    }

    fn require_simple(&self, context: &str, forbidden: &[TokenKind]) -> Result<(), IRError> {
        if forbidden.contains(&self.cursor.current_kind()) {
            return Err(IRError(format!(
                "The right-hand side of {context} must be a simple operand."
            )));
        }
        Ok(())
    }

    // is it "operand ( == | > | < ) ..."?
    fn is_comparison(&self) -> bool {
        self.cursor
            .next_is_any(&[TokenKind::Eq, TokenKind::Greater, TokenKind::Less])
    }

    // ---------- emission ----------

    // "MOV AX, a" -> ("", "MOV", "AX, a")
    fn emit(&mut self, line: &str) {
        let (operator, attribute) = match line.split_once(' ') {
            Some((operator, attribute)) => (operator, attribute),
            None => (line, ""),
        };

        self.rows
            .push((String::new(), operator.to_string(), attribute.to_string()));
    }

    fn label(&mut self, name: &str) {
        self.rows
            .push((format!("{name}:"), String::new(), String::new()));
    }

    fn new_label(&mut self, prefix: &str) -> String {
        self.label_number += 1;
        format!("{prefix}_{}", self.label_number)
    }
}

pub fn generate_ir(symbol_table: &SymbolTable, tokens: &[Token]) -> Result<Vec<IrRow>, IRError> {
    let has_print = tokens.iter().any(|token| token.kind == TokenKind::Print);

    if symbol_table.is_empty() && !has_print {
        return Ok(Vec::new());
    }

    let mut rows: Vec<IrRow> = HEADER
        .iter()
        .map(|(name, operator, attribute)| {
            (
                name.to_string(),
                operator.to_string(),
                attribute.to_string(),
            )
        })
        .collect();

    for (name, data_type) in symbol_table.iter() {
        rows.push((
            name.to_string(),
            if data_type == "int" { "DW" } else { "DB" }.to_string(),
            "?".to_string(),
        ));
    }

    if has_print {
        // where print splits the number into tens and ones
        rows.push(("TENS".to_string(), "DB".to_string(), "?".to_string()));
        rows.push(("ONES".to_string(), "DB".to_string(), "?".to_string()));
    }

    rows.extend(CODE.iter().map(|(name, operator, attribute)| {
        (
            name.to_string(),
            operator.to_string(),
            attribute.to_string(),
        )
    }));

    let mut generator = IRGenerator::new(tokens.to_vec(), symbol_table);
    generator.block()?;

    rows.extend(generator.rows);

    rows.extend(FOOTER.iter().map(|(name, operator, attribute)| {
        (
            name.to_string(),
            operator.to_string(),
            attribute.to_string(),
        )
    }));

    Ok(rows)
}
