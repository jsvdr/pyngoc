use crate::tokens::{Token, TokenKind};

/// Shared cursor: the token list and the current position.
///
/// The parser, semantic analyzer, IR generator and code generator each own one
/// of these and reuse the same four navigation methods.
pub struct TokenCursor {
    pub tokens: Vec<Token>,
    pub position: usize,
}

impl TokenCursor {
    pub fn new(tokens: Vec<Token>) -> Self {
        TokenCursor {
            tokens,
            position: 0,
        }
    }

    pub fn current_token(&self) -> &Token {
        &self.tokens[self.position]
    }

    pub fn current_kind(&self) -> TokenKind {
        self.current_token().kind
    }

    pub fn current_is(&self, expected_kind: TokenKind) -> bool {
        self.current_kind() == expected_kind
    }

    /// Never move past the last token, so we cannot leave the list.
    pub fn advance(&mut self) {
        if self.position + 1 < self.tokens.len() {
            self.position += 1;
        }
    }

    pub fn advance_if(&mut self, expected_kind: TokenKind) {
        if self.current_is(expected_kind) {
            self.advance();
        }
    }

    /// True when the next token has one of the given kinds.
    pub fn next_is_any(&self, kinds: &[TokenKind]) -> bool {
        self.position + 1 < self.tokens.len()
            && kinds.contains(&self.tokens[self.position + 1].kind)
    }
}
