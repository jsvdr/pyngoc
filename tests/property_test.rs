// Property-based tests for the lexer and parser.
//
// Uses a deterministic PRNG (SplitMix64) so failures are reproducible without
// external dependencies. Covers arbitrary UTF-8 strings, token-soup inputs,
// deeply nested parentheses, and grammar-valid programs with single-token
// mutations.

use pyngo::lexer::tokenize;
use pyngo::parser::Parser;
use pyngo::tokens::{Token, TokenKind};

struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn gen_range(&mut self, upper: usize) -> usize {
        (self.next_u64() % upper as u64) as usize
    }

    fn choose<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.gen_range(items.len())]
    }
}

const CHAR_ALPHABET: &[char] = &[
    ' ', '\t', '\r', '\n', '{', '}', ';', '(', ')', '=', '>', '<', '@', '#', '&', '|', '0', '1',
    '9', 'a', 'b', 'i', 'f', 'w', 'h', 'l', 'e', 'p', 'r', 'n', 't', 'o', 'u', 's', 'x', 'y', 'z',
    'A', 'Z', '!', '?', '+', '-', '*', '/', 'ñ', 'á', '²', '€',
];

const TOKEN_FRAGMENTS: &[&str] = &[
    "{", "}", ";", "(", ")", "=", "==", ">", "<", "@", "#", "&", "|", "int", "bool", "if", "while",
    "print", "true", "false", "x", "a1", "0", "42", "\n", " ", "!", "ñ",
];

fn random_arbitrary_string(rng: &mut Rng, max_len: usize) -> String {
    let len = rng.gen_range(max_len + 1);
    (0..len).map(|_| *rng.choose(CHAR_ALPHABET)).collect()
}

fn random_token_soup(rng: &mut Rng, max_tokens: usize) -> String {
    let count = rng.gen_range(max_tokens + 1);
    let mut out = String::new();
    for _ in 0..count {
        let fragment: &&str = rng.choose(TOKEN_FRAGMENTS);
        out.push_str(fragment);
        if rng.gen_range(3) == 0 {
            out.push(' ');
        }
    }
    out
}

fn random_factor(rng: &mut Rng, depth: usize) -> String {
    if depth >= 4 || rng.gen_range(4) != 0 {
        return (*rng.choose(&["x", "y", "a1", "b2", "0", "1", "42", "true", "false"])).to_string();
    }
    format!("({})", random_expr(rng, depth + 1))
}

fn random_sum(rng: &mut Rng, depth: usize) -> String {
    if depth >= 4 || rng.gen_range(2) == 0 {
        return random_factor(rng, depth + 1);
    }
    let op = *rng.choose(&["@", "#", "&", "|"]);
    format!(
        "{} {} {}",
        random_factor(rng, depth + 1),
        op,
        random_sum(rng, depth + 1)
    )
}

fn random_expr(rng: &mut Rng, depth: usize) -> String {
    if rng.gen_range(2) == 0 {
        return random_sum(rng, depth);
    }
    let cmp = *rng.choose(&["==", ">", "<"]);
    format!(
        "{} {} {}",
        random_sum(rng, depth + 1),
        cmp,
        random_sum(rng, depth + 1)
    )
}

fn random_decl_list(rng: &mut Rng, depth: usize, max_stmts: usize) -> String {
    let count = rng.gen_range(max_stmts + 1);
    let mut out = String::new();
    for _ in 0..count {
        let stmt = match rng.gen_range(5) {
            0 => {
                let ty = *rng.choose(&["int", "bool"]);
                let id = *rng.choose(&["a", "b", "c"]);
                format!("{ty} {id} = {};", random_expr(rng, depth))
            }
            1 => {
                let id = *rng.choose(&["a", "b", "c"]);
                format!("{id} = {};", random_expr(rng, depth))
            }
            2 if depth < 2 => {
                format!(
                    "if {} {{ {} }};",
                    random_expr(rng, depth + 1),
                    random_decl_list(rng, depth + 1, 2)
                )
            }
            3 if depth < 2 => {
                format!(
                    "while {} {{ {} }};",
                    random_expr(rng, depth + 1),
                    random_decl_list(rng, depth + 1, 2)
                )
            }
            _ => {
                let id = *rng.choose(&["a", "b", "c"]);
                format!("print({id});")
            }
        };
        out.push_str(&stmt);
        out.push('\n');
    }
    out
}

fn random_valid_program(rng: &mut Rng) -> String {
    format!("{{ {} }}", random_decl_list(rng, 0, 5))
}

fn assert_lexer_invariants(source: &str, tokens: &[Token], errors: &[String]) {
    assert!(!tokens.is_empty(), "token stream must always end with EOF");

    let last = tokens.last().expect("non-empty tokens");
    assert_eq!(last.kind, TokenKind::Eof);
    assert_eq!(last.lexeme, "EOF");

    let expected_lines = 1 + source.chars().filter(|&c| c == '\n').count();
    assert_eq!(
        last.line, expected_lines,
        "EOF line mismatch for {source:?}"
    );

    let mut prev_line = 1usize;
    let mut invalid_count = 0usize;
    let mut reconstructed = String::new();

    for token in &tokens[..tokens.len() - 1] {
        assert_ne!(token.kind, TokenKind::Eof, "EOF may only appear at the end");
        assert!(token.line >= prev_line, "line numbers must be monotonic");
        prev_line = token.line;
        reconstructed.push_str(&token.lexeme);

        match token.kind {
            TokenKind::Invalid => invalid_count += 1,
            TokenKind::Id => {
                let mut chars = token.lexeme.chars();
                let first = chars.next().expect("non-empty id");
                assert!(first.is_ascii_lowercase());
                assert!(chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
                assert!(!matches!(
                    token.lexeme.as_str(),
                    "if" | "while" | "print" | "int" | "bool" | "true" | "false"
                ));
            }
            TokenKind::Num => {
                assert!(!token.lexeme.is_empty());
                assert!(token.lexeme.chars().all(|c| c.is_ascii_digit()));
            }
            TokenKind::Eq => assert_eq!(token.lexeme, "=="),
            _ => {}
        }
    }

    assert_eq!(
        invalid_count,
        errors.len(),
        "each invalid token must produce one error"
    );
    for err in errors {
        assert!(err.starts_with("Line "), "unexpected lexer error: {err}");
    }

    let stripped_source: String = source
        .chars()
        .filter(|&c| c != ' ' && c != '\t' && c != '\r' && c != '\n')
        .collect();
    assert_eq!(
        reconstructed, stripped_source,
        "lexemes must partition non-whitespace characters"
    );
}

fn assert_parser_invariants(tokens: Vec<Token>) -> (bool, Vec<String>) {
    let (ok, messages) = Parser::new(tokens).analyze();
    if ok {
        assert_eq!(messages, vec!["Syntax OK"]);
    } else {
        assert!(
            !messages.is_empty(),
            "failure must report at least one error"
        );
        for msg in &messages {
            assert!(msg.starts_with("Line "), "unexpected parser error: {msg}");
        }
    }
    (ok, messages)
}

#[test]
fn lexer_properties_hold_for_arbitrary_inputs() {
    let mut rng = Rng::new(0x5eed_1e4e_0001);

    for _ in 0..500 {
        let source = random_arbitrary_string(&mut rng, 120);
        let (tokens, errors) = tokenize(&source);
        assert_lexer_invariants(&source, &tokens, &errors);
    }
}

#[test]
fn parser_properties_hold_for_arbitrary_and_token_soup_inputs() {
    let mut rng = Rng::new(0x5eed_9a5e_0002);

    for _ in 0..500 {
        let source = random_arbitrary_string(&mut rng, 120);
        let (tokens, errors) = tokenize(&source);
        assert_lexer_invariants(&source, &tokens, &errors);
        assert_parser_invariants(tokens);
    }

    for _ in 0..500 {
        let source = random_token_soup(&mut rng, 40);
        let (tokens, errors) = tokenize(&source);
        assert_lexer_invariants(&source, &tokens, &errors);
        assert_parser_invariants(tokens);
    }
}

#[test]
fn parser_accepts_all_generated_grammar_programs_and_survives_mutations() {
    let mut rng = Rng::new(0x5eed_b1a5_0003);

    for _ in 0..300 {
        let source = random_valid_program(&mut rng);
        let (tokens, errors) = tokenize(&source);
        assert!(
            errors.is_empty(),
            "valid program had lexer errors: {errors:?}"
        );
        assert_lexer_invariants(&source, &tokens, &errors);

        let (ok, messages) = assert_parser_invariants(tokens.clone());
        assert!(ok, "valid program rejected: {messages:?}\n{source}");

        // Drop one non-EOF token and verify the parser still terminates cleanly.
        if tokens.len() > 2 {
            let mut mutated = tokens.clone();
            let idx = rng.gen_range(mutated.len() - 1);
            mutated.remove(idx);
            assert_parser_invariants(mutated);
        }

        // Duplicate one non-EOF token and verify the parser still terminates cleanly.
        if tokens.len() > 1 {
            let mut mutated = tokens;
            let idx = rng.gen_range(mutated.len() - 1);
            let dup = mutated[idx].clone();
            mutated.insert(idx, dup);
            assert_parser_invariants(mutated);
        }
    }
}

#[test]
fn parser_depth_guard_holds_across_nesting_depths() {
    for depth in [1, 50, 199, 200, 201, 250, 500] {
        let expr = format!("{}{depth}{}", "(".repeat(depth), ")".repeat(depth));
        let source = format!("{{ int a = {expr}; }}");
        let (tokens, errors) = tokenize(&source);
        assert!(errors.is_empty());

        let (ok, messages) = assert_parser_invariants(tokens);
        if depth <= 200 {
            assert!(ok, "depth {depth} should be accepted: {messages:?}");
        } else {
            assert!(!ok, "depth {depth} should be rejected");
            assert!(
                messages.iter().any(|m| m.contains("nested too deeply")),
                "expected depth error for depth {depth}, got {messages:?}"
            );
        }
    }
}
