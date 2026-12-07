// Shared by the CLI crate root and the unpublished development library.
pub use fatou_parser::{ast, parser, syntax};

pub mod cli;
pub mod config;
pub mod debug;
pub mod documentation;
pub mod environment;
pub mod file_discovery;
pub mod formatter;
pub mod incremental;
pub mod index;
pub mod julia_version;
pub mod linter;
pub mod lsp;
pub mod parse_context;
pub mod project;
pub mod project_files;
pub(crate) mod registry;
pub mod resolve;
pub mod script_loading;
pub mod semantic;
pub mod text;
