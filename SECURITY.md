# Security policy

Pyngo is a didactic compiler. It has no user accounts, no database, no secrets
and no stored programs. The only untrusted input is the text typed or POSTed
into the web UI.

## Reporting a vulnerability

Open a private advisory at
<https://github.com/jsvdr/pyngoc/security/advisories/new> describing the
problem and how to reproduce it. The same contact is published in
[`web/security.txt`](web/security.txt) and in this repository's security
policy at <https://github.com/jsvdr/pyngoc/security/policy>.

We will acknowledge a report within 7 days. If the report is confirmed, we
will prepare a fix and publish a coordinated disclosure within 90 days,
crediting the reporter unless they ask to remain anonymous.

`security.txt` follows RFC 9116 and is served at `/.well-known/security.txt`.
Its `Expires` field must be rotated before it lapses; the date is checked when
the file is reviewed, and a stale file is a bug.

## Privacy

The page sets no cookies, loads no third party and sends no analytics. The
only data that leaves the browser is the program text posted with the form; it
is not stored. Render's access logs are outside the app: keep
their retention bounded if you deploy it.

## Scope

- `src/app.rs` — the HTTP surface (`127.0.0.1:5000` locally, `0.0.0.0` in
  containers)
- `src/page.rs` — the HTML renderer; it escapes every value
- `src/{lexer,parser,semantic,ir,codegen,encoder}.rs` — they receive the
  pasted text indirectly and must not panic on it
- `web/` — the page that sends the text
- Dependencies pinned in `Cargo.toml` / `Cargo.lock`
- `Dockerfile` — the image that runs it

## What the app does with untrusted input

1. The body reader rejects anything over 64 KB with an HTML `413`.
2. `analyze` accepts only an `application/x-www-form-urlencoded` body with a
   `source` field; anything else is an HTML `400`.
3. The text goes through lexer → parser → semantic → IR → object code. User
   programs are **never executed** by the server. The x86-16 emulator
   (`src/emulator.rs`) is used by the tests, the fuzzer and the explicit
   `pyngo run` command; no HTTP handler calls it.
4. A deeply nested expression is a syntax error
   (`Line X: The program is nested too deeply.`), not a stack overflow: the
   parser has an explicit depth guard (`MAX_DEPTH = 200`).
5. A number that does not fit in 16 bits is a type error; the check looks at
   the length first, so a 5000-digit literal never reaches the integer parser.

## Threat model

| Threat | What happens now |
|---|---|
| Injected HTML in the page | The server HTML-escapes every value in `src/page.rs`. There is no JavaScript, and the CSP forbids it: `default-src 'none'; script-src 'none'`. |
| Clickjacking | `X-Frame-Options: DENY` and `frame-ancestors 'none'`. |
| MIME sniffing | `X-Content-Type-Options: nosniff`. |
| Leaking the URL of a pasted program | `Referrer-Policy: no-referrer`; analysis answers use `Cache-Control: no-store`. |
| Huge request body | 64 KB limit → HTML `413`. |
| Deep recursion / stack exhaustion | The parser depth guard returns `Line X: The program is nested too deeply.` |
| Huge integer literal | Length check before conversion → `TYPE ERROR`, never a panic. |
| Code execution through a debugger | There is no debugger in the server; `--debug` is accepted for compatibility and does nothing. The app listens on `127.0.0.1` by default. |
| Compromised dependency | `cargo audit` checks `Cargo.lock` in CI; Trivy scans the built image. |
| Vulnerable base image | The same Trivy job fails on HIGH/CRITICAL fixes, and the base image is rebuilt on every push. |
| Container breakout | The image runs as uid 10001, needs no writable path and can run with `--read-only --tmpfs /tmp`. |
| Malformed input crashing a phase | A `cargo-fuzz` target sends arbitrary bytes through every phase and into the emulator; CI runs it for two minutes per push and ten per week. |

## Known limitations (honest list)

- **No authentication and no per-IP rate limit.** The public demo is a free
  Render instance; anyone can use its CPU. The work per request is small, but
  a determined client can keep it busy. Render's free plan sleeps on its own.
- **The 64 KB limit is on the body, not on time.** A large but valid program
  still takes CPU proportional to its size (milliseconds, not seconds).
- **No WAF and no TLS termination in the app.** Render (or the reverse proxy
  in front) terminates TLS; HSTS is sent by the app.
- **The fuzzer has not proven absence of bugs.** It is evidence, not a proof.

## Verifying the controls yourself

```bash
cargo test --test app                 # headers, 413, 400, no-store
cargo install cargo-audit --locked
cargo audit
cargo fuzz run fuzz_compiler -- -max_total_time=60 -dict=fuzz/pyngo.dict
```

The CI workflows are [`.github/workflows/security.yml`](.github/workflows/security.yml)
and [`.github/workflows/fuzz.yml`](.github/workflows/fuzz.yml). The control
inventory, including what belongs to DNS/AWS/GitHub settings rather than this
repository, is in [`docs/security.md`](docs/security.md).
