.PHONY: verify check fmt clippy test audit build run serve

# One command for local and CI: what must pass before a commit.
verify: check fmt clippy test

check:
	cargo check --locked --all-targets

fmt:
	cargo fmt --check

clippy:
	cargo clippy --locked --all-targets -- -D warnings

test:
	cargo test --locked

# Separate because it needs `cargo install cargo-audit --locked`.
audit:
	cargo audit

build:
	cargo build --release --locked

run:
	cargo run --quiet -- run tests/fixtures/loop.json

serve:
	cargo run --release -- serve
