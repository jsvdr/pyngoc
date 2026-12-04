# Security baseline

This page separates what lives in this repository from what belongs to the
deployment account. The app is a static-looking Rust server deployed on Render
(`render.yaml`), not on S3/CloudFront; there is no Terraform, DNS zone or AWS
account in this repository.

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
| Dependabot for Cargo, fuzz, Actions and pre-commit | `.github/dependabot.yml` |
| `CODEOWNERS` and `make verify` | `.github/CODEOWNERS`, `Makefile` |
| OpenSSF Scorecard | `.github/workflows/scorecard.yml` |
| Unprivileged, read-only container | `Dockerfile`, `SECURITY.md` |

## Outside the repository (needs the account, DNS or AWS)

These are real and recommended, but cannot be created from this codebase:

- **DNS/email**: DNSSEC, CAA, SPF, DKIM, DMARC (`p=reject`), MTA-STS and
  TLS-RPT for the domain that serves the app. `includeSubDomains` and
  `preload` for HSTS are decided there too: they are hard to undo and must
  cover every subdomain first.
- **AWS**: root MFA, no root access keys, CloudTrail with integrity
  validation, GuardDuty, IAM Access Analyzer, AWS Budgets and cost alarms,
  Organizations/SCPs, and a remote Terraform state bucket.
- **Static hosting**: private S3 + CloudFront with OAC, TLS 1.2+, HTTP/2 and
  HTTP/3, S3 403 mapped to 404, immutable caching for hashed assets and
  bounded access-log retention. This repository serves the app from Render,
  so this module does not exist here.
- **GitHub settings**: rulesets on `main` (PR, required checks, linear
  history, signed commits), secret scanning with push protection, passkeys or
  a hardware key, and the OIDC roles for a Terraform plan/apply split.

If the project moves to AWS or gets its own domain, add those controls in the
infrastructure repository and link them here; do not fake them in application
code.
