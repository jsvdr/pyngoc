use std::fmt;

/// What each piece of the source text is (int, if, @, ...).
///
/// The numbers are fixed by the contract, so the token list stays stable
/// for anything that compares kinds by value.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Eof = 0,

    If = 1,
    While = 3,
    Print = 4,
    Int = 5,
    Bool = 6,
    True = 7,
    False = 8,

    Id = 9,
    Num = 10,

    Eq = 11,
    Greater = 12,
    Less = 13,
    Assign = 14,

    At = 15,
    Hash = 16,
    Ampersand = 17,
    Pipe = 18,

    Lbrace = 19,
    Rbrace = 20,
    Semicolon = 21,
    Lparen = 22,
    Rparen = 23,

    Invalid = 24,
}

impl TokenKind {
    /// The uppercase name used by `<TKN INT int>`.
    pub fn name(self) -> &'static str {
        match self {
            TokenKind::Eof => "EOF",
            TokenKind::If => "IF",
            TokenKind::While => "WHILE",
            TokenKind::Print => "PRINT",
            TokenKind::Int => "INT",
            TokenKind::Bool => "BOOL",
            TokenKind::True => "TRUE",
            TokenKind::False => "FALSE",
            TokenKind::Id => "ID",
            TokenKind::Num => "NUM",
            TokenKind::Eq => "EQ",
            TokenKind::Greater => "GREATER",
            TokenKind::Less => "LESS",
            TokenKind::Assign => "ASSIGN",
            TokenKind::At => "AT",
            TokenKind::Hash => "HASH",
            TokenKind::Ampersand => "AMPERSAND",
            TokenKind::Pipe => "PIPE",
            TokenKind::Lbrace => "LBRACE",
            TokenKind::Rbrace => "RBRACE",
            TokenKind::Semicolon => "SEMICOLON",
            TokenKind::Lparen => "LPAREN",
            TokenKind::Rparen => "RPAREN",
            TokenKind::Invalid => "INVALID",
        }
    }
}

/// One token: its kind, the original text and the line it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub lexeme: String,
    pub line: usize,
}

impl fmt::Display for Token {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "<TKN {} {}>", self.kind.name(), self.lexeme)
    }
}
