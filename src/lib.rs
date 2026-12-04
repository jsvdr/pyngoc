//! Pyngo: a small multi-phase compiler for a typed teaching language.
//!
//! The pipeline is lexer -> parser -> semantic analyzer -> IR / object code.
//! There is no AST: every phase walks the token list again, which keeps each
//! module readable on its own.
//!
//! Each phase is a public module so the tests and the fuzzer can drive the
//! compiler without going through the HTTP layer.

pub mod app;
pub mod cli;
pub mod codegen;
pub mod cursor;
pub mod emulator;
pub mod encoder;
pub mod ir;
pub mod lexer;
pub mod page;
pub mod parser;
pub mod runner;
pub mod semantic;
pub mod symbols;
pub mod tokens;

/// Version shown by `pyngo --version`, taken from Cargo.toml.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
