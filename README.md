# Pyngo

**A small compiler, one phase at a time.** Lexer → parser → semantic analysis
→ intermediate code → 16-bit x86 object code, with a projector-friendly web UI
that shows every phase next to the next one. Written in Rust with `axum` and
`tokio`.

[![CI](https://github.com/jsvdr/pyngoc/actions/workflows/ci.yml/badge.svg)](https://github.com/jsvdr/pyngoc/actions/workflows/ci.yml)
[![Security](https://github.com/jsvdr/pyngoc/actions/workflows/security.yml/badge.svg)](https://github.com/jsvdr/pyngoc/actions/workflows/security.yml)
[![Fuzz](https://github.com/jsvdr/pyngoc/actions/workflows/fuzz.yml/badge.svg)](https://github.com/jsvdr/pyngoc/actions/workflows/fuzz.yml)
[![Rust](https://img.shields.io/badge/rust-1.85%2B-orange)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

![Pyngo compiling examples/loop.pyn](docs/demo.gif)

The language has `int` and `bool`, `if` / `while` / `print`, and four
arithmetic operators (`@` add, `#` subtract, `&` multiply, `|` divide) plus
`==`, `>` and `<`. The object-code panel shows the real bytes of every
instruction, with its address, its binary content and its hex.

## Quick start

```bash
git clone https://github.com/jsvdr/pyngoc.git
cd pyngoc
cargo run --release -- serve     # → http://127.0.0.1:5000
```

Compile a file from the terminal:

```bash
$ cargo run --release -- build examples/loop.pyn
Syntax OK
Semantic OK
IR
NAME        OPERATOR  ATTRIBUTE
            TITLE     Pyngo
...
WHILE_START_1:
            MOV       AX, i
            CMP       AX, 3
            JAE       WHILE_END_2
...
OBJECT CODE
DATA
ADDRESS             HEX     TEXT
0000 0000 0000 0000 00 00   i : int
...
CODE
ADDRESS             HEX                 TEXT
0000 0000 0000 0000 B8 00 00            MOV AX, 0
0000 0000 0000 0011 A3 00 00            MOV [0000h], AX
...
```

| Command | What it does |
|---|---|
| `cargo run -- serve [--port 5001] [--host 0.0.0.0] [--debug]` | web UI (axum + tokio) |
| `cargo run -- build <file>` | phases, IR table and object code |
| `cargo run -- build <file> --json` | one JSON object, for `pyngo-run` |
| `cargo run -- check <file>` | lexer, parser and semantic analysis only |
| `cargo run -- healthcheck` | ask the running server `/healthz` |
| `cargo run -- --version` | version |

For a binary you can move anywhere:

```bash
cargo build --release        # target/release/pyngo
./target/release/pyngo serve
```

## The pipeline

| Phase | Module | Output |
|---|---|---|
| Tokens | `src/lexer.rs` | `<TKN INT int>`, `<TKN ID counter>`, … |
| Syntax | `src/parser.rs` | `Syntax OK` or `Line X: …` |
| Semantics | `src/semantic.rs` | `Semantic OK` + symbol table |
| Intermediate code | `src/ir.rs` | `NAME / OPERATOR / ATTRIBUTE` rows |
| Object code | `src/codegen.rs` + `src/encoder.rs` | `ADDRESS / CONTENT / HEX` rows |

Each GUI button (`TOKENS`, `Parser`, `Semantic`, `IR`, `OBJECT CODE`) re-runs
the phases from the source and stops at the first one that fails. Success is
green, errors are red, and nothing is shared between panels.

The grammar fits on one screen: [`docs/grammar.md`](docs/grammar.md).
The error strategy is explained in [`docs/errors.md`](docs/errors.md).

## Object code

`DATA` holds the variables (`int` = 2 bytes, `bool` = 1) and `CODE` holds the
instructions. For `x` at `0000h` and `y` at `0002h`:

```text
x = y & 3;   → A1 02 00 · BB 03 00 · F7 E3 · A3 00 00
x = y | 3;   → A1 02 00 · BB 03 00 · BA 00 00 · F7 F3 · A3 00 00
```

Every expression is computed in `AX`; `MUL` and `DIV` use `BX`, and `DX` is
cleared before a 16-bit division. Comparisons leave `0`/`1` in `AX` and use
the **unsigned** jumps (`JA`, `JB`), because `int` is `0..65535`. `print`
divides by 10 and writes the two digits with `INT 21H` / `AH=02H` through a
`print_routine` that reads its argument with `MOV BP, SP` / `MOV AX, [BP+2]`.

Jumps are always near, and they are assembled in two passes: the first one
computes the address of every label, the second one encodes the relative
offset. `src/encoder.rs` owns the tables (ModR/M composition included) and
returns `EncoderError` for anything outside the emitted subset.

## Tests

```bash
cargo test
```

- `tests/compiler.rs` — the contract of the front end, with exact messages.
- `tests/encoder.rs` — every encoding, in hex and in nibbles.
- `tests/codegen.rs` — addresses, bytes, jumps and the two examples above.
- `tests/differential_test.rs` — 300 programs from a fixed seed are compiled,
  executed in a small x86-16 emulator (`src/emulator.rs`) and compared with an
  independent reference interpreter (`tests/support/differential/`): printed
  text **and** final variable values. The emulator keeps data and stack in
  separate segments, like real mode.
- `tests/app.rs` — the headers, the 64 KB limit and the JSON errors.
- `tests/cli.rs` — the `--json` form that `pyngo-run` consumes.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
pre-commit run --all-files
```

## Security

The web app has a small attack surface and is treated that way:

- **No code execution.** A pasted program is lexed, parsed and compiled; it is
  never executed by the server. The only executor is the x86 emulator used by
  the tests and the fuzzer.
- **Input limits.** 64 KB per request body, answered with a JSON `413`;
  deeply nested programs answered with a normal syntax error; literals that do
  not fit in 16 bits answered with a `TYPE ERROR`.
- **Browser hardening.** A strict `Content-Security-Policy`
  (`default-src 'none'`, no inline script), `X-Content-Type-Options:
  nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`,
  `Permissions-Policy`, HSTS and `Cache-Control: no-store` on analysis
  answers. The UI paints with `textContent`, never `innerHTML`.
- **Container.** It runs as an unprivileged user and needs no writable path:

  ```bash
  docker run --read-only --tmpfs /tmp -p 5000:5000 pyngo
  ```

- **CI.** `cargo audit` against `Cargo.lock`, `cargo clippy`, a Trivy scan of
  the image (HIGH/CRITICAL, fixed only) and a `cargo-fuzz` run that sends
  arbitrary text through every phase and into the emulator.

[`SECURITY.md`](SECURITY.md) has the threat model and how to report a
problem.

## Run the object code (Go)

`pyngo build` stops at bytes. [`tools/pyngo-run`](tools/pyngo-run) executes
them:

```bash
cargo run -- build examples/loop.pyn --json > loop.json
cd tools/pyngo-run
go run . ../../loop.json        # prints 03
go run . -vars ../../loop.json  # also prints i = 3, TENS = 0, ONES = 3
```

It is a small 8086 executor for exactly the instructions the compiler emits:
64 KB data and stack segments, `MOV`/`ADD`/`SUB`/`CMP`/`MUL`/`DIV`,
`PUSH`/`POP`, jumps, `CALL`/`RET`, `INT 21H` with `AH=02H` and `HLT`. It has
no dependency outside the Go standard library, and its golden tests compare
the output **and** the instruction count with the Rust emulator, so a decoding
difference cannot pass unnoticed.

## Documentation

| Document | Contents |
|---|---|
| [`docs/grammar.md`](docs/grammar.md) | the grammar, one line per production |
| [`docs/errors.md`](docs/errors.md) | how each error is detected, as pseudocode |
| [`docs/architecture.md`](docs/architecture.md) | modules, data crossing each boundary, Mermaid diagram |
| [`docs/limitations.md`](docs/limitations.md) | everything the compiler does not do |
| [`docs/adr/`](docs/adr) | architecture decision records |
| [`CHANGELOG.md`](CHANGELOG.md) | versions |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | setup, style, commit prefixes |

A Spanish summary of the project is in [`README.es.md`](README.es.md).

## Run it with Docker or deploy it

```bash
docker build -t pyngo .
docker run -p 5000:5000 pyngo
# with a read-only root filesystem, as the app needs no writable path:
docker run --read-only --tmpfs /tmp -p 5000:5000 pyngo
```

The image is two stages: `rust:1.85-bookworm` builds the release binary, then a
slim `debian:bookworm-slim` runs it as the unprivileged user `pyngo`
(uid 10001) on `$PORT` (5000 by default), with a `HEALTHCHECK` that calls
`pyngo healthcheck` (no `curl` in the image).

[`render.yaml`](render.yaml) deploys the same image as a Render web service
with a health check. The free plan sleeps after inactivity, so the first
request after a while takes **30–50 s**; after that it answers in
milliseconds.

## Project layout

```text
src/         tokens.rs cursor.rs lexer.rs parser.rs semantic.rs
             symbols.rs ir.rs encoder.rs codegen.rs emulator.rs app.rs cli.rs main.rs
web/         index.html script.js style.css
tests/       compiler.rs encoder.rs codegen.rs app.rs cli.rs
             differential_test.rs support/differential/
fuzz/        Cargo.toml fuzz_targets/fuzz_compiler.rs corpus/ pyngo.dict
tools/       pyngo-run/ (Go executor: main.go object.go machine.go)
docs/        grammar.md errors.md architecture.md limitations.md adr/ demo.gif
examples/    loop.pyn
```

## How AI was used

AI assistants helped draft code, comments, tests and documentation, and the
pull requests were reviewed by a human. Nothing here is trusted because a
model produced it:

- every encoding is checked against the instruction tables by a unit test
  (`tests/encoder.rs`, hex and nibbles);
- the object code is checked by a differential test that runs 300 seeded
  random programs in an emulator and compares the result with an independent
  reference interpreter (`tests/differential_test.rs`);
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test`
  run in CI on stable and on the 1.85 minimum.

Suggestions that did not survive those checks were discarded; the commit
history keeps the fixes.

## License

MIT — see [`LICENSE`](LICENSE).
