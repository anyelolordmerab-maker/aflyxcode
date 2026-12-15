#![allow(
    clippy::type_complexity,
    clippy::new_ret_no_self,
    clippy::redundant_guard,
    clippy::manual_is_multiple_of,
    clippy::redundant_closure,
    clippy::collapsible_if,
    clippy::manual_range_contains,
    clippy::single_char_pattern,
    clippy::byte_char_slices,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::let_and_return,
    clippy::manual_lifetime_elision,
    clippy::large_enum_variant
)]
//! Rust port of `@aflyx/codemode`: a confined interpreter for a JavaScript subset that scripts host tools.

pub mod ast;
pub mod bigint;
pub mod catalog;
pub mod codemode;
pub mod data;
pub mod execute_tool;
pub mod glob;
pub mod host;
pub mod input_blocks;
pub mod interp;
pub mod number;
pub mod object;
pub mod openapi;
pub mod parser;
pub mod path;
pub mod replay;
pub mod scan;
pub mod session;
pub mod snapshot;
pub mod stdlib;
pub mod tool_runtime;
pub mod tool_schema;
pub mod value;
pub mod web;
