// Even when Cargo explicitly checks all targets, the CLI owns the unit tests.
#![cfg(not(test))]

#[path = "../../../src/modules.rs"]
mod modules;

pub use modules::*;
