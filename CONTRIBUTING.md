# Contributing

Thanks for reading the code. Pyngo is didactic material, so the first rule is
that the code must be explainable out loud, line by line.

## Setup

```bash
git clone https://github.com/jsvdr/pyngoc.git
cd pyngoc
cargo test
pre-commit install
```

The project needs Rust 1.85 or newer (edition 2024) and `cargo`.

## Before opening a pull request

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

All three must pass. `pre-commit` runs the same commands for you; CI repeats
them on stable and on the 1.85 minimum.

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

## The Go executor

`tools/pyngo-run` is its own Go module and has no dependencies outside the
standard library:

```bash
cd tools/pyngo-run
gofmt -l .        # must print nothing
go vet ./...
go test ./...
```

Its golden files are real compiler output; regenerate them when the object
code changes:

```bash
cargo run -- build examples/loop.pyn --json > tools/pyngo-run/testdata/loop.json
cargo run -- build tools/pyngo-run/testdata/if.pyn --json > tools/pyngo-run/testdata/if.json
```

Then update the expected output and step count in `machine_test.go`.

## Style

- Everything in the repository is in English: identifiers, comments, error
  messages, UI text, documentation and commit messages.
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
5. Run the three commands above.

## Reporting bugs

Open an issue with the smallest program that reproduces the problem, the
button you pressed (or the command you ran) and the output you expected.
Security issues: see [`SECURITY.md`](SECURITY.md).
