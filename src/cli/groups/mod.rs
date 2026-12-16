//! One module per command group: each parses nothing (clap did), calls the same typed function
//! the app calls, and shapes the answer.

pub mod branch;
pub mod history;
pub mod meta;
pub mod repo;
pub mod settings;
pub mod sync;
pub mod work;
