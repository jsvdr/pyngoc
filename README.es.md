# Pyngo

Compilador didáctico por fases: lexer → parser → análisis semántico → código
intermedio → código objeto x86 de 16 bits. El lenguaje tiene `int` y `bool`,
`if` / `while` / `print` y los operadores `@` (suma), `#` (resta), `&`
(multiplicación), `|` (división), `==`, `>` y `<`.

Está escrito en Rust con `axum` y `tokio`; el frontend es HTML/CSS generado
por el servidor, sin JavaScript ni frameworks. El código está escrito para
leerse de arriba a abajo, sin AST.

**La documentación completa está en inglés**, en [`README.md`](README.md).
Este archivo es solo un resumen para quien llegue desde el español.

## Correrlo

```bash
cargo run --release -- serve   # → http://127.0.0.1:5000
```

Compilar un archivo desde la terminal:

```bash
cargo run --release -- build examples/loop.pyn
cargo run --release -- check examples/loop.pyn

# Compilar y ejecutar el código objeto:
cargo run --release -- build examples/loop.pyn --json > loop.json
cargo run --release -- run --vars loop.json
```

## Pruebas

```bash
cargo check --all-targets
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Las pruebas incluyen 300 programas aleatorios (semilla fija) que se compilan,
se ejecutan en un emulador x86 de 16 bits y se comparan contra un intérprete de
referencia independiente.

## Documentación

- [`docs/grammar.md`](docs/grammar.md) — la gramática.
- [`docs/errors.md`](docs/errors.md) — cómo se detecta cada error.
- [`docs/architecture.md`](docs/architecture.md) — módulos y diagrama.
- [`docs/limitations.md`](docs/limitations.md) — lo que el compilador no hace.

## Licencia

MIT.
