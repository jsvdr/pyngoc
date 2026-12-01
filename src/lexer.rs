use crate::tokens::{Token, TokenKind};

// Lexer: source text -> (token list, error list). It never stops early.
// It always appends EOF at the end so the parser knows where the program ends.

/// An identifier is a lowercase letter followed by lowercase letters or
/// digits, ASCII only. We deliberately do not accept 'ñ', 'á' or '²'.
fn is_letter(character: char) -> bool {
    character.is_ascii_lowercase()
}

fn is_digit(character: char) -> bool {
    character.is_ascii_digit()
}

fn reserved_word(word: &str) -> Option<TokenKind> {
    match word {
        "if" => Some(TokenKind::If),
        "while" => Some(TokenKind::While),
        "print" => Some(TokenKind::Print),
        "int" => Some(TokenKind::Int),
        "bool" => Some(TokenKind::Bool),
        "true" => Some(TokenKind::True),
        "false" => Some(TokenKind::False),
        _ => None,
    }
}

fn character_token(character: char) -> Option<TokenKind> {
    match character {
        '{' => Some(TokenKind::Lbrace),
        '}' => Some(TokenKind::Rbrace),
        ';' => Some(TokenKind::Semicolon),
        '(' => Some(TokenKind::Lparen),
        ')' => Some(TokenKind::Rparen),
        '=' => Some(TokenKind::Assign),
        '>' => Some(TokenKind::Greater),
        '<' => Some(TokenKind::Less),
        '@' => Some(TokenKind::At),
        '#' => Some(TokenKind::Hash),
        '&' => Some(TokenKind::Ampersand),
        '|' => Some(TokenKind::Pipe),
        _ => None,
    }
}

/// Turn text into tokens. Unknown characters become INVALID and are reported,
/// but they do not stop the scan: the parser decides what to do with them.
pub fn tokenize(source_text: &str) -> (Vec<Token>, Vec<String>) {
    let characters: Vec<char> = source_text.chars().collect();
    let mut tokens = Vec::new();
    let mut errors = Vec::new();

    let mut position = 0;
    let mut line_number = 1;

    while position < characters.len() {
        let character = characters[position];

        // Spaces are not tokens; skip them.
        if character == ' ' || character == '\t' || character == '\r' {
            position += 1;
            continue;
        }

        // Only \n advances the line, so the error reports the real line.
        if character == '\n' {
            line_number += 1;
            position += 1;
            continue;
        }

        // Identifiers and reserved words.
        if is_letter(character) {
            let start = position;

            while position < characters.len()
                && (is_letter(characters[position]) || is_digit(characters[position]))
            {
                position += 1;
            }

            let word: String = characters[start..position].iter().collect();
            let kind = reserved_word(&word).unwrap_or(TokenKind::Id);

            tokens.push(Token {
                kind,
                lexeme: word,
                line: line_number,
            });

            continue;
        }

        // Numbers.
        if is_digit(character) {
            let start = position;

            while position < characters.len() && is_digit(characters[position]) {
                position += 1;
            }

            let number_text: String = characters[start..position].iter().collect();

            tokens.push(Token {
                kind: TokenKind::Num,
                lexeme: number_text,
                line: line_number,
            });

            continue;
        }

        // "==" is two characters: check position+1 or it looks like "=".
        if character == '=' && position + 1 < characters.len() && characters[position + 1] == '=' {
            tokens.push(Token {
                kind: TokenKind::Eq,
                lexeme: "==".to_string(),
                line: line_number,
            });

            position += 2;
            continue;
        }

        // Single characters.
        if let Some(kind) = character_token(character) {
            tokens.push(Token {
                kind,
                lexeme: character.to_string(),
                line: line_number,
            });

            position += 1;
            continue;
        }

        // Anything unknown is recorded and skipped, so we do not stop everything.
        errors.push(format!(
            "Line {line_number}: Invalid character '{character}'."
        ));

        tokens.push(Token {
            kind: TokenKind::Invalid,
            lexeme: character.to_string(),
            line: line_number,
        });

        position += 1;
    }

    // EOF marks the end; the parser requires it.
    tokens.push(Token {
        kind: TokenKind::Eof,
        lexeme: "EOF".to_string(),
        line: line_number,
    });

    (tokens, errors)
}
