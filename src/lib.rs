#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod cli;
pub mod concrete;
pub mod debug;
pub mod errors;
pub mod ir;
pub mod lexer;
pub mod newlines;
pub mod parser;
pub mod resolver;
pub mod semantic;
pub mod stdlib;
