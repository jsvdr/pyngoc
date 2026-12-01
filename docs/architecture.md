# Architecture

Pyngo is a chain of small modules. Each one receives what the previous one
produced and returns a simple value: a vector of tokens, a boolean, a symbol
table, a vector of rows. Nothing is shared through global state, so every
phase can be tested on its own.

```mermaid
flowchart LR
    source["source text<br/>(.pyn)"] --> lexer["lexer.rs<br/>tokenize()"]
    lexer --> parser["parser.rs<br/>Parser::analyze()"]
    parser --> semantic["semantic.rs<br/>SemanticAnalyzer::analyze()"]
    semantic --> ir["ir.rs<br/>generate_ir()"]
    semantic --> codegen["codegen.rs<br/>generate_object_code()"]
    codegen --> encoder["encoder.rs<br/>encode() / encode_jump()"]
    encoder --> object["16-bit x86 bytes"]
    ir --> panels["web/ panels"]
    object --> panels
```

## Data that crosses each boundary

| Phase | Input | Output |
|---|---|---|
| `lexer.rs` | source text | `(Vec<Token>, Vec<String>)` |
| `parser.rs` | tokens | `(bool, Vec<String>)` — `Syntax OK` or messages |
| `semantic.rs` | tokens | `(bool, Vec<String>)` + `SymbolTable` |
| `ir.rs` | symbol table + tokens | rows `(name, operator, attribute)` |
| `codegen.rs` | tokens + symbol table | DATA and CODE panel rows |
| `encoder.rs` | mnemonic + operands | `Vec<u8>` bytes |

## The token cursor

`cursor.rs` holds the four methods the token walkers share
(`current_token`, `current_is`, `advance`, `advance_if`). `Parser`,
`SemanticAnalyzer`, `IRGenerator` and `CodeGenerator` own one and add their
own grammar methods, with the same names as the productions in
[`grammar.md`](grammar.md).

Because there is no AST, each walker re-reads the token list from the
beginning: the parser validates, the semantic analyzer types, and the two
generators emit. That is the price of not maintaining a tree; see
[ADR 0001](adr/0001-no-ast.md).

## Two back ends

The same language has two outputs:

- **`ir.rs`** builds lines of text (`MOV AX, a`) and splits them into the
  three columns of the IR panel. It is the didactic view of the assembly.
- **`codegen.rs`** builds `Instruction` / `Jump` / `Label` objects and calls
  `encoder.rs` to turn each one into bytes. Jumps are resolved in two passes,
  because their offset depends on the final position.

Both walk the tokens in the same order, so their output is directly
comparable in the GUI.

## Web layer

`app.rs` is an `axum` router with one route per phase:

| Route | Runs |
|---|---|
| `POST /tokens` | lexer |
| `POST /parser` | lexer + parser |
| `POST /semantic` | lexer + parser + semantic |
| `POST /ir` | … + IR generator |
| `POST /object` | … + object code generator |
| `GET /healthz` | nothing (liveness probe) |
| `GET /`, `/script.js`, `/style.css` | embedded static files |

Each route re-runs the previous phases from the source, so a broken program
always stops at the phase that found the problem. The frontend
(`web/script.js`) only paints strings with `textContent`; user code is never
executed and never injected as HTML.
