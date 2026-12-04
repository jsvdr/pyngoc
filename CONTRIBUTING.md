# Contributing

Thanks for reading the code. Pyngo is didactic material, so the first rule is
that the code must be explainable out loud, line by line.

## Setup

```bash
git clone https://github.com/jsvdr/pyngoc.git
cd pyngoc
cargo test
```

The project needs Rust 1.85 or newer (edition 2024) and `cargo`.

## Before opening a pull request

```bash
make verify
```

That runs `cargo check --locked --all-targets`, `cargo fmt --check`,
`cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked`.
All of them must pass. CI runs the tests on stable and on the 1.85 minimum,
and format and clippy on stable.

The security jobs are cheap to reproduce:

```bash
cargo install cargo-audit --locked
cargo audit
```

## Fuzzing

```bash
rustup toolchain install nightly
cargo install cargo-fuzz --locked
cargo fuzz run fuzz_compiler -- -max_total_time=60 -dict=fuzz/pyngo.dict
```

Every phase must answer with an error, never with a panic. If it crashes, the
input is written under `fuzz/artifacts/fuzz_compiler/`: fix the bug, then copy
that file into `fuzz/corpus/fuzz_compiler/` so it is tried again on every run.

## Running object code

`pyngo run` is the Rust executor (`src/runner.rs` over `src/emulator.rs`). Its
golden files in `tests/fixtures/` are real compiler output; regenerate them
when the object code changes:

```bash
cargo run -- build examples/loop.pyn --json > tests/fixtures/loop.json
cargo run -- build tests/fixtures/if.pyn --json > tests/fixtures/if.json
cargo run -- run --vars tests/fixtures/loop.json
```

Then update the expected output and instruction count in `tests/cli.rs`.

## Style

- Everything in the repository is in English: identifiers, comments, error
  messages, UI text, documentation and commit messages. The only exception is
  [`README.es.md`](README.es.md), a short Spanish summary.
- Comments explain *why*, in one line, next to the line they describe.
- No new dependency without a reason: the only runtime ones are `axum`,
  `tokio`, `serde` and `serde_json`.
- The duplication between `var_decl` and `assignment`, and between the token
  walkers, is intentional. Each method reads like its production.
- Fixed messages (`Syntax OK`, `Semantic OK`, `Line X: TYPE ERROR: …`) are
  compared by tests. Do not reword them casually.

## Commits

Conventional-ish prefixes, in English:

```text
feat: add the object code panel
fix: read the print argument through BP
refactor: rename the encoder tables
test: cover 8-bit division
docs: explain the IR limitations
ci: cache the cargo registry
build: pin Rust 1.85
```

## Adding a language feature

1. Update [`docs/grammar.md`](docs/grammar.md).
2. Update `src/parser.rs` and `src/semantic.rs` (same shape).
3. Update `src/ir.rs` and `src/codegen.rs`.
4. Add a unit test in `tests/` and, if the feature changes the semantics, a
   program shape in `tests/support/differential/generator.rs`.
5. Run `make verify`.

## Reporting bugs

Open an issue with the smallest program that reproduces the problem, the
button you pressed (or the command you ran) and the output you expected.
Security issues: see [`SECURITY.md`](SECURITY.md).
