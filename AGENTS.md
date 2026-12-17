# AGENTS.md — Pyngo

A didactic, phase-by-phase compiler. The code is written for people to read
and explain, even if that is less "professional": simplicity beats DRY and
ceremony.

## Stack and commands

- Backend: Rust 1.85 (edition 2024) + `axum` + `tokio`.
- Server: `cargo run -- serve` → `http://127.0.0.1:5000`.
- Type check: `cargo check --all-targets`.
- Lint/format: `cargo fmt --check` and
  `cargo clippy --all-targets -- -D warnings`.
- Tests: `cargo test` (must always pass; smoke tests live in
  `tests/compiler.rs`).
- CLI: `cargo run -- build examples/loop.pyn`.
- Object-code executor: `cargo run -- run tests/fixtures/loop.json`.
- Frontend: server-rendered HTML/CSS embedded into the binary with
  `include_str!`; there is no JavaScript. The server listens on `:5000`.

## Tests are part of the contract

- `tests/compiler.rs` pins the exact messages of the front end.
- `tests/encoder.rs` pins every encoding, in hex and in nibbles.
- `tests/codegen.rs` pins addresses, bytes and the two examples.
- `tests/differential_test.rs` compiles 300 seeded random programs, runs the
  bytes in `src/emulator.rs` and compares them with
  `tests/support/differential/reference.rs` (output and final variables).
  The emulator only implements the emitted subset, not general x86.
- `tests/app.rs` pins the HTTP headers, the 64 KB limit and the HTML page.
- `tests/cli.rs` pins the `--json` contract and the `run` command that
  consumes it (`tests/fixtures/` holds the golden object files).

## Conventions (do not change without asking)

- Everything in the repository is in English: identifiers, comments, error
  messages, UI, docs and commits. The only exception is `README.es.md`, a
  short Spanish summary that points to the English documentation. The
  language keywords are already English (`if`, `while`, `print`, `int`,
  `bool`, `true`, `false`).
- No AST: the parser only recognizes (no node types, no `tree.rs`). The
  semantic analyzer copies the parser's shape and returns types
  (`Option<&str>`: `Some("int")`/`Some("bool")`, `None` = unknown because of
  an earlier error).
- The duplication between `var_decl` and `assignment` is intentional: each
  method reads on its own and mirrors its production. Do not extract helpers
  without being asked.
- Fixed messages: `Syntax OK`, `Semantic OK`,
  `Line X: TYPE ERROR: ...`, `Line X: DECLARATION ERROR: ...`,
  `Line X: OBJECT CODE ERROR: ...`. Tests compare them exactly.
- Grammar with `@ # & |` and `{}`, `;`. Do not change operators or
  productions without explicit confirmation.
- A symbol is stored even after a type error; the early return only happens on
  redeclaration. `line` is captured BEFORE consuming the expression. Do not
  "optimize" this: it avoids cascading errors.
- The symbol table keeps insertion order (`SymbolTable` wraps a `Vec`), because
  DATA and IR order are observable.
- GUI: fixed 1920×1080 base with a 64px header, scaled with CSS media queries
  and `zoom` down to 1280px and stacked at 100% below that (there is no
  JavaScript); PROGRAM/TOKEN STREAM/ANALYSIS on top (528px each) and
  IR/OBJECT CODE below at 50% each (928px), with DATA above and CODE below.
  Each button reveals its own panel (the header's `Run all` reveals all of
  them) and never clears another (there is no Clear button); the active
  button carries `is-active` and `aria-pressed`.
  Success in green `#065F46`, error in red `#991B1B`, projector fonts
  (text/UI 22px, tables 20px).

## Guardrails

- `.github/workflows/` can be pushed: the token has `workflow` scope. If that
  ever fails, make that change through the GitHub web UI + `git pull`.
- Do not add dependencies, frameworks or a `src/` layout change without
  asking first.
- Commits in English, `feat:`/`fix:`/`ci:`/`docs:`/`refactor:`/`build:` style.

## Verification and delivery

- Do not say something works or that tests pass unless you ran the command.
  Show the command and its real output.
- If something cannot be verified, say so explicitly. "It should work" is not
  "it works".
- Do not weaken or delete tests, and do not silence errors, just to make CI
  pass.
- Do not use `push --force` or `reset --hard` without authorization.
- The code must be explainable in an exam: when there are two solutions,
  choose the one that can be defended out loud.
- When done, report: what changed, which files, which commands you ran, what
  happened and what is still pending.

## Local material (not versioned)

Local course material is ignored through `.git/info/exclude`: never add it to
git, never upload it and never quote its contents in the repository.
