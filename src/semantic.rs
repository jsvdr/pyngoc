use crate::cursor::TokenCursor;
use crate::symbols::SymbolTable;
use crate::tokens::{Token, TokenKind};

// Semantic analyzer: token list -> Semantic OK or errors. Returns int/bool.
// None means an earlier error already happened, so we do not cascade another.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DataType {
    Int,
    Bool,
}

impl DataType {
    fn as_str(self) -> &'static str {
        match self {
            DataType::Int => "int",
            DataType::Bool => "bool",
        }
    }
}

fn data_type_from_name(name: &str) -> DataType {
    if name == "bool" {
        DataType::Bool
    } else {
        DataType::Int
    }
}

#[derive(Clone, Copy)]
enum OperandKind {
    Term,
    Factor,
}

pub struct SemanticAnalyzer {
    cursor: TokenCursor,
    errors: Vec<String>,
    pub symbol_table: SymbolTable,
}

impl SemanticAnalyzer {
    pub fn new(tokens: Vec<Token>) -> Self {
        SemanticAnalyzer {
            cursor: TokenCursor::new(tokens),
            errors: Vec::new(),
            symbol_table: SymbolTable::new(),
        }
    }

    pub fn analyze(&mut self) -> (bool, Vec<String>) {
        self.program();

        if self.errors.is_empty() {
            (true, vec!["Semantic OK".to_string()])
        } else {
            (false, std::mem::take(&mut self.errors))
        }
    }

    // PROGRAM -> { DECL_LIST }
    fn program(&mut self) {
        self.cursor.advance_if(TokenKind::Lbrace);
        self.decl_list();
        self.cursor.advance_if(TokenKind::Rbrace);
    }

    // DECL_LIST -> [ DECL ; ]*
    fn decl_list(&mut self) {
        while !self.cursor.current_is(TokenKind::Rbrace) && !self.cursor.current_is(TokenKind::Eof)
        {
            self.decl();
            self.cursor.advance_if(TokenKind::Semicolon);
        }
    }

    // DECL -> VAR_DECL | ASSIGNMENT | IF | WHILE | PRINT
    fn decl(&mut self) {
        if self.cursor.current_is(TokenKind::Int) || self.cursor.current_is(TokenKind::Bool) {
            self.var_decl();
        } else if self.cursor.current_is(TokenKind::Id) {
            self.assignment();
        } else if self.cursor.current_is(TokenKind::If) {
            self.if_stmt();
        } else if self.cursor.current_is(TokenKind::While) {
            self.while_stmt();
        } else if self.cursor.current_is(TokenKind::Print) {
            self.print_stmt();
        } else {
            self.cursor.advance();
        }
    }

    // VAR_DECL -> DATA_TYPE ID = EXPRESSION
    fn var_decl(&mut self) {
        // Capture it BEFORE reading the rest, or it would point at the ";".
        let line_number = self.cursor.current_token().line;

        let declared_type = match self.data_type() {
            Some(data_type) => data_type,
            None => return,
        };

        let variable_name = self.cursor.current_token().lexeme.clone();

        self.cursor.advance_if(TokenKind::Id);
        self.cursor.advance_if(TokenKind::Assign);

        let found_type = self.expression();

        // Does the variable already exist?
        if self.symbol_table.contains(&variable_name) {
            self.declaration_error(
                line_number,
                &format!("Variable '{variable_name}' has already been declared."),
            );
            return;
        }

        // Do the types match?
        if let Some(found_type) = found_type {
            if declared_type != found_type {
                self.type_error(
                    line_number,
                    &format!(
                        "Variable '{variable_name}' is {}, but got {}.",
                        declared_type.as_str(),
                        found_type.as_str()
                    ),
                );
            }
        }

        // It is stored even after a type error.
        self.symbol_table
            .insert(variable_name, declared_type.as_str().to_string());
    }

    // ASSIGNMENT -> ID = EXPRESSION
    fn assignment(&mut self) {
        // Capture it BEFORE reading the rest, or it would point at the ";".
        let line_number = self.cursor.current_token().line;

        let variable_name = self.cursor.current_token().lexeme.clone();

        self.cursor.advance_if(TokenKind::Id);
        self.cursor.advance_if(TokenKind::Assign);

        let found_type = self.expression();

        // Does the variable exist?
        let declared_type = match self.symbol_table.get(&variable_name) {
            Some(name) => data_type_from_name(name),
            None => {
                self.declaration_error(
                    line_number,
                    &format!("Variable '{variable_name}' has not been declared."),
                );
                return;
            }
        };

        // Do the types match?
        if let Some(found_type) = found_type {
            if declared_type != found_type {
                self.type_error(
                    line_number,
                    &format!(
                        "Variable '{variable_name}' is {}, but was assigned {}.",
                        declared_type.as_str(),
                        found_type.as_str()
                    ),
                );
            }
        }
    }

    // IF -> if EXPRESSION { DECL_LIST }
    fn if_stmt(&mut self) {
        let line_number = self.cursor.current_token().line;

        self.cursor.advance_if(TokenKind::If);

        let condition_type = self.expression();

        if let Some(condition_type) = condition_type {
            if condition_type != DataType::Bool {
                self.type_error(line_number, "The if condition must be bool.");
            }
        }

        self.cursor.advance_if(TokenKind::Lbrace);
        self.decl_list();
        self.cursor.advance_if(TokenKind::Rbrace);
    }

    // WHILE -> while EXPRESSION { DECL_LIST }
    fn while_stmt(&mut self) {
        let line_number = self.cursor.current_token().line;

        self.cursor.advance_if(TokenKind::While);

        let condition_type = self.expression();

        if let Some(condition_type) = condition_type {
            if condition_type != DataType::Bool {
                self.type_error(line_number, "The while condition must be bool.");
            }
        }

        self.cursor.advance_if(TokenKind::Lbrace);
        self.decl_list();
        self.cursor.advance_if(TokenKind::Rbrace);
    }

    // PRINT -> print ( ID )   only int variables that are already declared
    fn print_stmt(&mut self) {
        self.cursor.advance_if(TokenKind::Print);
        self.cursor.advance_if(TokenKind::Lparen);

        let token = self.cursor.current_token().clone();
        let line_number = token.line;

        if token.kind != TokenKind::Id {
            self.declaration_error(line_number, "print only accepts a variable.");
        } else if !self.symbol_table.contains(&token.lexeme) {
            self.declaration_error(
                line_number,
                &format!("Variable '{}' has not been declared.", token.lexeme),
            );
        } else if self.symbol_table.get(&token.lexeme) != Some("int") {
            let current_type = self.symbol_table.get(&token.lexeme).unwrap_or("int");
            self.type_error(
                line_number,
                &format!(
                    "print only accepts int, but '{}' is {current_type}.",
                    token.lexeme
                ),
            );
        }

        self.cursor.advance_if(TokenKind::Id);
        self.cursor.advance_if(TokenKind::Rparen);
    }

    // DATA_TYPE -> int | bool
    fn data_type(&mut self) -> Option<DataType> {
        let data_type = match self.cursor.current_kind() {
            TokenKind::Int => Some(DataType::Int),
            TokenKind::Bool => Some(DataType::Bool),
            _ => None,
        };

        if data_type.is_some() {
            self.cursor.advance();
        }

        data_type
    }

    // EXPRESSION -> SUM [ ( == | > | < ) SUM ]
    fn expression(&mut self) -> Option<DataType> {
        let first_type = self.sum();

        // ==
        if self.cursor.current_is(TokenKind::Eq) {
            let line_number = self.cursor.current_token().line;
            self.cursor.advance();
            let second_type = self.sum();

            let (Some(first_type), Some(second_type)) = (first_type, second_type) else {
                return None;
            };

            if first_type != second_type {
                self.type_error(line_number, "Both sides of '==' must have the same type.");
                return None;
            }

            return Some(DataType::Bool);
        }

        // > or <
        if self.cursor.current_is(TokenKind::Greater) || self.cursor.current_is(TokenKind::Less) {
            let operator = self.cursor.current_token().lexeme.clone();
            let line_number = self.cursor.current_token().line;
            self.cursor.advance();
            let second_type = self.sum();

            let (Some(first_type), Some(second_type)) = (first_type, second_type) else {
                return None;
            };

            if first_type != DataType::Int || second_type != DataType::Int {
                self.type_error(
                    line_number,
                    &format!("Operator '{operator}' requires int values."),
                );
                return None;
            }

            return Some(DataType::Bool);
        }

        first_type
    }

    // SUM -> TERM [ ( @ | # ) TERM ]*
    fn sum(&mut self) -> Option<DataType> {
        self.check_operation(&[TokenKind::At, TokenKind::Hash], OperandKind::Term)
    }

    // TERM -> FACTOR [ ( & | | ) FACTOR ]*
    fn term(&mut self) -> Option<DataType> {
        self.check_operation(
            &[TokenKind::Ampersand, TokenKind::Pipe],
            OperandKind::Factor,
        )
    }

    // Walk a chain of same-level operators (@ # or & |).
    // Each side must be int; otherwise record the error for that line.
    fn check_operation(
        &mut self,
        operator_kinds: &[TokenKind],
        operand_kind: OperandKind,
    ) -> Option<DataType> {
        let mut accumulated_type = self.read_operand(operand_kind);

        while operator_kinds.contains(&self.cursor.current_kind()) {
            let operator = self.cursor.current_token().lexeme.clone();
            let line_number = self.cursor.current_token().line;

            self.cursor.advance();

            let new_type = self.read_operand(operand_kind);

            let (Some(accumulated), Some(new_type)) = (accumulated_type, new_type) else {
                accumulated_type = None;
                continue;
            };

            if accumulated != DataType::Int || new_type != DataType::Int {
                self.type_error(
                    line_number,
                    &format!("Operator '{operator}' requires int values."),
                );

                accumulated_type = None;
            } else {
                accumulated_type = Some(DataType::Int);
            }
        }

        accumulated_type
    }

    fn read_operand(&mut self, operand_kind: OperandKind) -> Option<DataType> {
        match operand_kind {
            OperandKind::Term => self.term(),
            OperandKind::Factor => self.factor(),
        }
    }

    // FACTOR -> ID | NUM | BOOL | ( EXPRESSION )
    fn factor(&mut self) -> Option<DataType> {
        // ID
        if self.cursor.current_is(TokenKind::Id) {
            let variable_name = self.cursor.current_token().lexeme.clone();
            let line_number = self.cursor.current_token().line;

            self.cursor.advance();

            let data_type = match self.symbol_table.get(&variable_name) {
                Some(name) => Some(data_type_from_name(name)),
                None => {
                    self.declaration_error(
                        line_number,
                        &format!("Variable '{variable_name}' has not been declared."),
                    );
                    None
                }
            };

            return data_type;
        }

        // NUM
        if self.cursor.current_is(TokenKind::Num) {
            // Strip leading zeros and look at the length first: a 5000-digit
            // literal must be a type error, not an overflow panic.
            let lexeme = self.cursor.current_token().lexeme.clone();
            let digits = lexeme.trim_start_matches('0');
            let digits = if digits.is_empty() { "0" } else { digits };

            if digits.len() > 5 || digits.parse::<u32>().unwrap_or(u32::MAX) > 0xFFFF {
                let line_number = self.cursor.current_token().line;
                self.type_error(
                    line_number,
                    "The number does not fit in 16 bits (0..65535).",
                );
            }

            self.cursor.advance();
            return Some(DataType::Int);
        }

        // true / false
        if self.cursor.current_is(TokenKind::True) || self.cursor.current_is(TokenKind::False) {
            self.cursor.advance();
            return Some(DataType::Bool);
        }

        // ( EXPRESSION ): the inner expression decides the type.
        if self.cursor.current_is(TokenKind::Lparen) {
            self.cursor.advance();
            let inner_type = self.expression();
            self.cursor.advance_if(TokenKind::Rparen);
            return inner_type;
        }

        None
    }

    fn type_error(&mut self, line_number: usize, error_text: &str) {
        self.errors
            .push(format!("Line {line_number}: TYPE ERROR: {error_text}"));
    }

    fn declaration_error(&mut self, line_number: usize, error_text: &str) {
        self.errors.push(format!(
            "Line {line_number}: DECLARATION ERROR: {error_text}"
        ));
    }
}
