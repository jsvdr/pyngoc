# Security baseline

This page separates what lives in this repository from what belongs to the
deployment account. The app is a Rust server deployed on Render
(`render.yaml`); there is no infrastructure code in this repository.

## In the repository (verified by tests or CI)

| Control | Where |
|---|---|
| Strict CSP, no inline script or style, no third party | `src/app.rs`, `web/` |
| No JavaScript, no cookies, no analytics, no external fonts | `web/`, `src/page.rs` |
| `nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer` | `src/app.rs` |
| `Permissions-Policy`, COOP, CORP, `X-Permitted-Cross-Domain-Policies: none` | `src/app.rs` |
| HSTS (two years), `no-cache` for the page and assets, `no-store` for answers | `src/app.rs` |
| 404 with `noindex` and absolute links | `web/404.html`, `src/app.rs` |
| `security.txt` (RFC 9116) with `Contact`, `Expires`, `Policy` | `web/security.txt` |
| Expiry check that fails 30 days before `Expires` | `.github/workflows/security.yml` |
| 64 KB body limit that answers an HTML `413` | `src/app.rs`, `tests/app.rs` |
| Parser depth guard instead of stack overflow | `src/parser.rs` |
| No user program is executed by the server | `src/app.rs`, `SECURITY.md` |
| Dependency audit, clippy, Trivy, SBOM | `.github/workflows/{ci,security}.yml` |
| CodeQL static analysis | `.github/workflows/codeql.yml` |
| Fuzzing every phase and the emulator | `.github/workflows/fuzz.yml`, `fuzz/`, `.clusterfuzzlite/` |
| Actions pinned by commit SHA and minimal `permissions` | `.github/workflows/` |
| Dependabot for Cargo, fuzz and Actions | `.github/dependabot.yml` |
| `CODEOWNERS` and `make verify` | `.github/CODEOWNERS`, `Makefile` |
| OpenSSF Scorecard | `.github/workflows/scorecard.yml` |
| Unprivileged, read-only container | `Dockerfile`, `SECURITY.md` |

## Outside the repository (needs the platform account)

These are real and recommended, but cannot be created from this codebase:

- **Render**: enable MFA on the account, limit who can deploy and review the
  build and access logs. The free plan sleeps after inactivity, which also
  bounds idle cost.
- **DNS/email** (only if the app gets its own domain): DNSSEC, CAA, SPF,
  DKIM, DMARC (`p=reject`), MTA-STS and TLS-RPT. `includeSubDomains` and
  `preload` for HSTS are decided there too: they are hard to undo and must
  cover every subdomain first.
- **GitHub settings**: rulesets on `main` (PR, required checks, linear
  history, signed commits), secret scanning with push protection, and
  passkeys or a hardware key.

If the project moves to another platform or gets its own domain, add those
controls in the infrastructure repository and link them here; do not fake
them in application code.
