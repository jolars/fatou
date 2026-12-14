//! `format --check`: report which files would be reformatted, with a diff.

use std::path::{Path, PathBuf};

use rayon::prelude::*;
use similar::DiffTag;

use crate::file_discovery::{ExcludeFilter, FileDiscoveryError, collect_julia_files};
use crate::formatter::{
    FormatError, FormatStyle, VerifiedFormatError, format_verified_with_style, format_with_style,
};
use crate::text::line_diff::bounded_line_diff;

pub struct ChangedFile {
    pub path: PathBuf,
    original: String,
    formatted: String,
}

impl ChangedFile {
    pub fn write(self) -> Result<(), CheckError> {
        std::fs::write(&self.path, self.formatted).map_err(|error| CheckError::Write {
            path: self.path,
            message: error.to_string(),
        })
    }

    /// Render the line diff on demand. Callers that only need the changed path
    /// never pay for diff construction.
    pub fn diff(&self) -> String {
        line_diff(&self.original, &self.formatted)
    }

    /// Consume the changed file and render its diff, allowing batch callers to
    /// release the retained texts as each parallel job completes.
    pub fn into_diff(self) -> (PathBuf, String) {
        let diff = line_diff(&self.original, &self.formatted);
        (self.path, diff)
    }
}

pub struct CheckResult {
    pub checked: usize,
    pub changed: Vec<ChangedFile>,
}

#[derive(Debug)]
pub enum CheckError {
    Discovery(FileDiscoveryError),
    Io {
        path: PathBuf,
        message: String,
    },
    Format {
        path: PathBuf,
        error: FormatError,
    },
    Write {
        path: PathBuf,
        message: String,
    },
    VerifiedFormat {
        path: PathBuf,
        error: VerifiedFormatError,
    },
}

impl std::fmt::Display for CheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckError::Discovery(err) => write!(f, "{err}"),
            CheckError::Io { path, message } => {
                write!(f, "failed to read {}: {message}", path.display())
            }
            CheckError::Write { path, message } => {
                write!(f, "failed to write {}: {message}", path.display())
            }
            CheckError::Format { path, error } => {
                write!(f, "failed to format {}: {error}", path.display())
            }
            CheckError::VerifiedFormat { path, error } => {
                write!(f, "failed to format {}: {error}", path.display())
            }
        }
    }
}

impl std::error::Error for CheckError {}

/// Check every `.jl` file under `paths`. Files whose formatted output differs
/// from disk retain both texts so callers can render a diff only when needed.
pub fn check_paths(
    paths: &[PathBuf],
    style: FormatStyle,
    exclude: &ExcludeFilter,
) -> Result<CheckResult, CheckError> {
    check_paths_impl(paths, style, exclude, false, None)
}

/// The verified counterpart of [`check_paths`]. Every prospective output is
/// checked before the result exposes any diffs to its caller.
pub fn check_paths_verified(
    paths: &[PathBuf],
    style: FormatStyle,
    exclude: &ExcludeFilter,
) -> Result<CheckResult, CheckError> {
    check_paths_impl(paths, style, exclude, true, None)
}

pub fn check_paths_in_contexts(
    paths: &[PathBuf],
    style: FormatStyle,
    exclude: &ExcludeFilter,
    verified: bool,
    contexts: &crate::parse_context::ContextCatalog,
) -> Result<CheckResult, CheckError> {
    check_paths_impl(paths, style, exclude, verified, Some(contexts))
}

fn check_paths_impl(
    paths: &[PathBuf],
    style: FormatStyle,
    exclude: &ExcludeFilter,
    verified: bool,
    contexts: Option<&crate::parse_context::ContextCatalog>,
) -> Result<CheckResult, CheckError> {
    let files = collect_julia_files(paths, exclude).map_err(CheckError::Discovery)?;

    // Each file is independent, so check them in parallel; `collect` preserves
    // the sorted discovery order for deterministic output.
    let check_file = |path: &PathBuf| check_file(path, style, verified, contexts);
    let checked = if verified {
        // Materialize every parallel result before returning the first error,
        // so a safe caller never observes a partially checked batch.
        files
            .par_iter()
            .map(check_file)
            .collect::<Vec<Result<_, CheckError>>>()
            .into_iter()
            .collect::<Result<Vec<_>, CheckError>>()?
    } else {
        files
            .par_iter()
            .map(check_file)
            .collect::<Result<Vec<_>, CheckError>>()?
    };
    let changed = checked.into_iter().flatten().collect();

    Ok(CheckResult {
        checked: files.len(),
        changed,
    })
}

pub fn check_file_in_context(
    path: &Path,
    style: FormatStyle,
    verified: bool,
    contexts: &crate::parse_context::ContextCatalog,
) -> Result<Option<ChangedFile>, CheckError> {
    check_file(path, style, verified, Some(contexts))
}

fn check_file(
    path: &Path,
    style: FormatStyle,
    verified: bool,
    contexts: Option<&crate::parse_context::ContextCatalog>,
) -> Result<Option<ChangedFile>, CheckError> {
    let original = std::fs::read_to_string(path).map_err(|err| CheckError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    })?;
    let formatted = if let Some(contexts) = contexts {
        crate::parse_context::format_source(&original, style, verified, contexts.selections(path))
            .map_err(|message| CheckError::Format {
            path: path.to_path_buf(),
            error: FormatError::Unsupported(message),
        })?
    } else if verified {
        format_verified_with_style(&original, style).map_err(|error| {
            CheckError::VerifiedFormat {
                path: path.to_path_buf(),
                error,
            }
        })?
    } else {
        format_with_style(&original, style).map_err(|error| CheckError::Format {
            path: path.to_path_buf(),
            error,
        })?
    };
    Ok(if formatted != original {
        Some(ChangedFile {
            path: path.to_path_buf(),
            original,
            formatted,
        })
    } else {
        None
    })
}

fn line_diff(original: &str, formatted: &str) -> String {
    let diff = bounded_line_diff(original, formatted);
    let mut out = String::new();
    for op in diff.ops() {
        let (tag, old_lines, new_lines) = op.as_tag_tuple();
        if tag != DiffTag::Insert {
            for line in &diff.old_lines()[old_lines] {
                push_diff_line(
                    &mut out,
                    if tag == DiffTag::Equal { ' ' } else { '-' },
                    line,
                );
            }
        }
        if tag != DiffTag::Delete && tag != DiffTag::Equal {
            for line in &diff.new_lines()[new_lines] {
                push_diff_line(&mut out, '+', line);
            }
        }
    }
    out
}

fn push_diff_line(out: &mut String, sign: char, line: &str) {
    out.push(sign);
    out.push_str(line);
    if !line.ends_with('\n') {
        out.push('\n');
    }
}

/// Convenience for callers that only have a path slice (used in tests).
pub fn diff_for(path: &Path, style: FormatStyle) -> Result<Option<String>, CheckError> {
    let result = check_paths(
        std::slice::from_ref(&path.to_path_buf()),
        style,
        &ExcludeFilter::none(),
    )?;
    Ok(result
        .changed
        .into_iter()
        .next()
        .map(|changed| changed.into_diff().1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_renders_both_sides() {
        assert_eq!(line_diff("a\nb\nc\n", "a\nB\nc\n"), " a\n-b\n+B\n c\n");
        assert_eq!(line_diff("a\nb", "a\nc"), " a\n-b\n+c\n");
    }
}
