use crate::cursor::TokenCursor;
use crate::tokens::{Token, TokenKind};

// Parser: token list -> Syntax OK or an error list. It only validates.
// Each method mirrors one rule from docs/grammar.md and returns nothing.

/// Around 200 nested parentheses are enough for a teaching language. Going
/// deeper is bad input, not a server failure, so it becomes a normal syntax
/// error instead of a stack overflow.
const MAX_DEPTH: usize = 200;

pub struct Parser {
    cursor: TokenCursor,
    errors: Vec<String>,
    depth: usize,
    aborted: bool,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Parser {
            cursor: TokenCursor::new(tokens),
            errors: Vec::new(),
            depth: 0,
            aborted: false,
        }
    }

    pub fn analyze(mut self) -> (bool, Vec<String>) {
        self.program();

        if !self.aborted && !self.cursor.current_is(TokenKind::Eof) {
            self.note_error("Expected end of program.");
        }

        if self.errors.is_empty() {
            (true, vec!["Syntax OK".to_string()])
        } else {
            (false, self.errors)
        }
    }

    // PROGRAM -> { DECL_LIST }
    fn program(&mut self) {
        if self.aborted {
            return;
        }
        self.consume(TokenKind::Lbrace, "Expected '{'.");
        self.decl_list();
        self.consume(TokenKind::Rbrace, "Expected '}'.");
    }

    // DECL_LIST -> [ DECL ; ]*
    // Stops at } or EOF so it does not read past the end.
    fn decl_list(&mut self) {
        while !self.aborted
            && !self.cursor.current_is(TokenKind::Rbrace)
            && !self.cursor.current_is(TokenKind::Eof)
        {
            self.decl();
            self.consume(TokenKind::Semicolon, "Expected ';'.");
        }
    }

    // DECL -> VAR_DECL | ASSIGNMENT | IF | WHILE | PRINT
    fn decl(&mut self) {
        if self.aborted {
            return;
        }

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
            let lexeme = self.cursor.current_token().lexeme.clone();
            self.note_error(&format!("Invalid declaration: '{lexeme}'."));
            self.cursor.advance();
        }
    }

    // VAR_DECL -> DATA_TYPE ID = EXPRESSION
    fn var_decl(&mut self) {
        self.data_type();
        self.consume(TokenKind::Id, "Expected an ID.");
        self.consume(TokenKind::Assign, "Expected '='.");
        self.expression();
    }

    // ASSIGNMENT -> ID = EXPRESSION
    fn assignment(&mut self) {
        self.consume(TokenKind::Id, "Expected an ID.");
        self.consume(TokenKind::Assign, "Expected '='.");
        self.expression();
    }

    // IF -> if EXPRESSION { DECL_LIST }
    fn if_stmt(&mut self) {
        self.consume(TokenKind::If, "Expected 'if'.");
        self.expression();
        self.consume(TokenKind::Lbrace, "Expected '{'.");
        self.decl_list();
        self.consume(TokenKind::Rbrace, "Expected '}'.");
    }

    // WHILE -> while EXPRESSION { DECL_LIST }
    fn while_stmt(&mut self) {
        self.consume(TokenKind::While, "Expected 'while'.");
        self.expression();
        self.consume(TokenKind::Lbrace, "Expected '{'.");
        self.decl_list();
        self.consume(TokenKind::Rbrace, "Expected '}'.");
    }

    // PRINT -> print ( ID )
    fn print_stmt(&mut self) {
        self.consume(TokenKind::Print, "Expected 'print'.");
        self.consume(TokenKind::Lparen, "Expected '('.");
        self.consume(TokenKind::Id, "print only accepts a variable.");
        self.consume(TokenKind::Rparen, "Expected ')'.");
    }

    // DATA_TYPE -> int | bool
    fn data_type(&mut self) {
        if self.cursor.current_is(TokenKind::Int) || self.cursor.current_is(TokenKind::Bool) {
            self.cursor.advance();
            return;
        }

        self.note_error("Expected 'int' or 'bool'.");
    }

    // EXPRESSION -> SUM [ ( == | > | < ) SUM ]
    fn expression(&mut self) {
        if self.aborted {
            return;
        }

        self.sum();

        if self.cursor.current_is(TokenKind::Eq)
            || self.cursor.current_is(TokenKind::Greater)
            || self.cursor.current_is(TokenKind::Less)
        {
            self.cursor.advance();
            self.sum();
        }
    }

    // SUM -> TERM [ ( @ | # ) TERM ]*
    fn sum(&mut self) {
        if self.aborted {
            return;
        }

        self.term();

        while self.cursor.current_is(TokenKind::At) || self.cursor.current_is(TokenKind::Hash) {
            self.cursor.advance();
            self.term();
        }
    }

    // TERM -> FACTOR [ ( & | | ) FACTOR ]*
    fn term(&mut self) {
        if self.aborted {
            return;
        }

        self.factor();

        while self.cursor.current_is(TokenKind::Ampersand)
            || self.cursor.current_is(TokenKind::Pipe)
        {
            self.cursor.advance();
            self.factor();
        }
    }

    // FACTOR -> ID | NUM | BOOL | ( EXPRESSION )
    fn factor(&mut self) {
        if self.aborted {
            return;
        }

        let kind = self.cursor.current_token().kind;

        if matches!(
            kind,
            TokenKind::Id | TokenKind::Num | TokenKind::True | TokenKind::False
        ) {
            self.cursor.advance();
            return;
        }

        if self.cursor.current_is(TokenKind::Lparen) {
            let line_number = self.cursor.current_token().line;

            if self.depth >= MAX_DEPTH {
                self.errors.push(format!(
                    "Line {line_number}: The program is nested too deeply."
                ));
                self.aborted = true;
                return;
            }

            self.depth += 1;
            self.cursor.advance();
            self.expression();
            self.consume(TokenKind::Rparen, "Expected ')'.");
            self.depth -= 1;
            return;
        }

        let lexeme = self.cursor.current_token().lexeme.clone();
        self.note_error(&format!("Expected a FACTOR, but found '{lexeme}'."));
    }

    // If it is what we expect, advance; otherwise record the error.
    fn consume(&mut self, expected_kind: TokenKind, error_message: &str) {
        if self.aborted {
            return;
        }

        if self.cursor.current_is(expected_kind) {
            self.cursor.advance();
            return;
        }

        self.note_error(error_message);
    }

    fn note_error(&mut self, error_text: &str) {
        let line_number = self.cursor.current_token().line;
        self.errors
            .push(format!("Line {line_number}: {error_text}"));
    }
}
