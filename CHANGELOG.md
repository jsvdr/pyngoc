# Changelog

All notable changes to this project are documented here. The format loosely
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the
project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- CodeQL analysis for Rust (`.github/workflows/codeql.yml`).
- ClusterFuzzLite build integration for the existing `cargo-fuzz` target
  (`.clusterfuzzlite/`).
- A header with the phase pipeline, the version and links that load the
  bundled `examples/*.pyn` programs (`default`, `while loop`, `if`,
  `type error`).
- The open panel is marked on its button (`is-active`, `aria-pressed`) and the
  analysis panel shows an `OK` / `ERROR` / `NOT RUN` badge.
- Source statistics, token counts and empty-state hints explain what each
  panel will show before it is opened.
- An SVG favicon (`web/favicon.svg`) and labels, table captions, a skip link
  and a status badge for screen readers.
- A stacked, full-size layout for screens narrower than 1280 px instead of
  zooming the 1920×1080 projector stage down.
- A `Run all` button that opens every panel and runs the deepest analysis,
  plus a native `<details>` syntax cheat sheet in the program panel.
- Button tooltips, `aria-controls`, labelled sections and column scopes for
  assistive technology, and a branded 404 page with example links.
- On phones the panels are shorter, the IR header no longer clips, and the
  wide object-code tables scroll sideways with a short hint.

### Changed

- Both Docker base images are pinned by digest.
- `SECURITY.md` links directly to the private advisory form and states the
  acknowledgement and disclosure windows.
- CI and `make verify` run `cargo check --locked --all-targets` before the
  slower format, clippy and test steps.
- `Cargo.toml` declares the repository URL and keeps five keywords, the
  crates.io limit.
- `docs/demo.gif` was regenerated from the new UI (960×540, 9 frames, 9.1 s).

### Removed

- The `Procfile`: Render deploys the Docker image described by `render.yaml`.
- The Python-based `pre-commit` runner and its Dependabot ecosystem; the
  Cargo checks live in `make verify` and CI.
- The Python-era tags `v1.1` and `v1.2.0` and the stale `v1.2.0` release;
  `v1.4.0` is the only tag.

## [1.4.0] — 2026-12-03

### Changed

- The whole implementation is now Rust (edition 2024): `src/*.rs` replaces
  `src/pyngo/*.py`, and `tests/*.rs` replaces the `pytest` suite.
- The web server uses `axum` + `tokio` instead of Flask + gunicorn. The
  frontend files are embedded into the binary with `include_str!`.
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test`
  replace `ruff`, `pyright` and `pytest`.
- The Docker image is a two-stage Rust build (`rust:1.85-bookworm` →
  `debian:bookworm-slim`) and the `HEALTHCHECK` calls `pyngo healthcheck`
  instead of `curl`.
- `cargo-audit` and `cargo-fuzz` replace `pip-audit`, `bandit`, `semgrep` and
  Atheris in CI.
- The parser uses an explicit depth guard (`MAX_DEPTH = 200`) instead of
  relying on Python's recursion limit.
- The Go executor is now `pyngo run`, backed by the same Rust emulator that
  the differential tests use. The `tools/` directory and the Go CI job are
  gone; the golden object files live in `tests/fixtures/`.
- The web UI is server-rendered HTML: one `<form>` posts the source and the
  server fills the panels in `src/page.rs`. There is no JavaScript, and the
  CSP is now `script-src 'none'`.

### Added

- `pyngo run [--vars] [--steps N] [--quiet] <file.json>`: executes object
  code from `build --json`, from a file or stdin.
- `pyngo healthcheck`: makes a `GET /healthz` request with the standard
  library, so the container needs no extra package.
- `fuzz/` with a `cargo-fuzz` target that runs every phase and the emulator.
- `/.well-known/security.txt` (RFC 9116) and `X-Robots-Tag: noindex` on the
  new 404 page.
- `Cross-Origin-Resource-Policy` and `X-Permitted-Cross-Domain-Policies` on
  every response.
- `make verify`, `CODEOWNERS`, and GitHub Actions pinned by commit SHA.

### Removed

- Python packaging and tooling: `pyproject.toml`, `uv.lock`, `.python-version`,
  `pyrightconfig.json`, the `uv`/`ruff`/`pytest` caches and the Atheris setup.
- The `tools/pyngo-run` Go module, its `go.mod`, tests and CI job.
- `web/script.js` and the `POST /tokens`, `/parser`, `/semantic`, `/ir` and
  `/object` JSON endpoints; the page posts to `/` and the server answers HTML.
- The GUI file picker: reading a local file needs JavaScript or multipart, so
  files are compiled with `pyngo build <file>`.

The language, the messages, the IR, the object code and the CLI `--json`
contract are unchanged; the existing tests were ported one by one to pin
exactly the same behavior.

## [1.3.0] — 2026-11-26

### Added

- `pyngo build --json`: one JSON object (`ok`, `data`, `code`, `errors`)
  instead of the readable report. It is the input format of `pyngo-run`.
- `tools/pyngo-run`: a Go executor for the emitted object code, with table
  tests, two golden programs and a CI job. It runs the same bytes the Python
  emulator runs and is checked against it.
- Security headers on every response: a restrictive `Content-Security-Policy`,
  `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`,
  `Permissions-Policy`, `Cross-Origin-Opener-Policy`, HSTS, and `no-store` on
  analysis answers.
- A JSON `413` for bodies over 64 KB and a JSON `400` if a recursion error
  still escapes a view.
- `Security` workflow: `pip-audit` on the exported lock, `bandit`, `semgrep`
  and a Trivy scan of the built image.
- `Fuzz` workflow: an Atheris target that sends arbitrary text through every
  phase and into the emulator, seeded with programs the language accepts.
- `tests/test_app.py` (headers, limits) and `tests/test_cli.py` (JSON form).

### Changed

- The container runs as an unprivileged user (`pyngo`, uid 10001) and has a
  `HEALTHCHECK`; it can run with `--read-only --tmpfs /tmp`.
- `uv sync --group fuzz` installs the fuzzer; the default sync does not.

### Fixed

- A number with more than 4300 digits raised `ValueError` inside `int()`
  (a 500 in the web UI and a traceback in the CLI). It is now the normal
  `TYPE ERROR: The number does not fit in 16 bits (0..65535).`
- A program nested deeply enough to exhaust Python's recursion limit now ends
  as `Line X: The program is nested too deeply.` instead of a traceback.

## [1.2.0] — 2026-11-24

### Added

- `pyngo` command line: `pyngo build <file>`, `pyngo check <file>` and
  `pyngo serve` (`pyngo/cli.py`, entry point in `pyproject.toml`).
- `GET /healthz` endpoint for container and platform health checks.
- `render.yaml`, `Procfile` and a gunicorn-based production start.
- Differential test suite: 300 seeded random programs compiled, executed in a
  small x86-16 emulator and compared with an independent reference
  interpreter (`tests/differential/`, `tests/test_differential.py`).
- `docs/architecture.md` with a Mermaid diagram, five ADRs in `docs/adr/` and
  `docs/limitations.md`.
- GitHub Actions matrix over Python 3.12, 3.13 and 3.14, using `uv` with
  caching; Dependabot for `uv`, GitHub Actions and pre-commit.
- `pre-commit` hooks: whitespace, YAML/TOML checks, `ruff`, `ruff-format` and
  `pyright`.

### Changed

- **The whole repository is now in English**: identifiers, comments, error
  messages, UI, documentation and commit messages. A short Spanish summary is
  kept in `README.es.md`.
- Source layout moved to `src/pyngo/` (`backend/` → `src/pyngo/`,
  `frontend/` → `web/`).
- Selected modules renamed: `scanner.py` → `lexer.py`,
  `recorrido.py` → `cursor.py`, `semantico.py` → `semantic.py`,
  `intermedio.py` → `ir.py`, `codificador.py` → `encoder.py`,
  `objeto.py` → `codegen.py`.
- Error messages: `Line X: ERROR DE TIPO` → `Line X: TYPE ERROR`,
  `ERROR DE DECLARACIÓN` → `Line X: DECLARATION ERROR`,
  `ERROR DE CÓDIGO OBJETO` → `Line X: OBJECT CODE ERROR`;
  `Sintaxis OK` → `Syntax OK`, `Semántico OK` → `Semantic OK`.
- Packaging: `uv` with `pyproject.toml`, `uv.lock` and `.python-version`
  replace `requirements.txt` / `requirements-dev.txt`.
- The `print` routine now reads its argument through `BP` (`MOV BP, SP` /
  `MOV AX, [BP+2]`), so it addresses the stack segment instead of the data
  segment.

### Fixed

- `print ( x )` printed the wrong value when the argument had been pushed,
  because `MOV BX, SP` plus `[BX+2]` reads `DS:`, not the stack.

## [1.1] — 2026-11-16

### Added

- Object-code phase: `DATA` and `CODE` panels with address, content and hex.
- `print` in object code, using `DIV DL`, `TENS`/`ONES` and `INT 21H`.

Earlier work (lexer, parser, semantic analyzer, intermediate code and the
Flask GUI) was developed before the first tag, so it has no entry here.
