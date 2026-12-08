//! CLI-level tests for `fatou format --check` output, and for the global
//! `--quiet` that gates it.
//!
//! `--check` writes nothing, so its output is the only account of what would
//! change — hence the diff by default, and hence `--quiet` still printing the
//! file list rather than going silent. These run the real binary
//! (`CARGO_BIN_EXE_fatou`) with the config-discovery environment sandboxed
//! inside the temp dir, so a developer's own `fatou.toml` cannot leak in.

use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

/// Extra spaces the formatter collapses, so `--check` always has something to
/// report.
const UNFORMATTED: &str = "y  =  2\n";

fn sandbox() -> TempDir {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("input.jl"), UNFORMATTED).unwrap();
    dir
}

/// Run the binary with `input` on stdin (`None` closes it: `/dev/null` is not a
/// terminal, so the interactive-input gate never fires and the run is the same
/// whether or not `cargo test` was started from a terminal).
fn run_stdin(dir: &Path, args: &[&str], input: Option<&str>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_fatou"));
    cmd.args(args)
        .current_dir(dir)
        .env("XDG_CONFIG_HOME", dir.join("xdg-config"))
        .env("HOME", dir)
        .env("APPDATA", dir)
        .env_remove("FATOU_CONFIG")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("run fatou");
    if let Some(input) = input
        && let Err(error) = child.stdin.take().unwrap().write_all(input.as_bytes())
    {
        // Argument errors can close stdin before the write finishes.
        // The caller still checks the child's exit status and output.
        assert_eq!(error.kind(), ErrorKind::BrokenPipe, "write stdin: {error}");
    }
    child.wait_with_output().expect("wait for fatou")
}

fn run(dir: &Path, args: &[&str]) -> Output {
    run_stdin(dir, args, None)
}

#[test]
fn check_prints_the_diff_by_default() {
    let dir = sandbox();

    let output = run(dir.path(), &["format", "--check", "input.jl"]);

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("would reformat"),
        "expected the file list, got:\n{stdout}"
    );
    assert!(
        stdout.contains("-y  =  2") && stdout.contains("+y = 2"),
        "expected both diff sides, got:\n{stdout}"
    );
}

#[test]
fn check_reports_execution_errors_with_status_two() {
    let dir = sandbox();
    let output = run(dir.path(), &["format", "--check", "input.jl", "missing.jl"]);

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("missing.jl"));
}

#[test]
fn quiet_check_lists_files_without_the_diff() {
    let dir = sandbox();

    let output = run(dir.path(), &["format", "--check", "--quiet", "input.jl"]);

    assert!(!output.status.success(), "unformatted file should exit 1");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("would reformat"),
        "quiet is not silent: the file list survives, got:\n{stdout}"
    );
    assert!(
        stdout.contains("1 of 1 file(s) would be reformatted"),
        "expected the summary, got:\n{stdout}"
    );
    assert!(
        !stdout.contains("-y  =  2"),
        "the diff should be suppressed, got:\n{stdout}"
    );
}

#[test]
fn quiet_check_is_silent_when_formatted() {
    let dir = sandbox();
    std::fs::write(dir.path().join("input.jl"), "y = 2\n").unwrap();

    let output = run(dir.path(), &["format", "--check", "--quiet", "input.jl"]);

    assert!(output.status.success(), "formatted file should exit 0");
    // No changed files means no list and no summary — nothing to report.
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "");
}

/// `--quiet` moved from `parse`-local to global so `format` could share it.
/// Globals accept the flag after the subcommand too, so this spelling — the one
/// that already existed — must keep working and keep its meaning.
#[test]
fn parse_quiet_still_suppresses_the_cst() {
    let dir = sandbox();

    let output = run(dir.path(), &["parse", "--quiet", "input.jl"]);

    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "");
}

/// The positional-input contract: `-` is the explicit stdin spelling, an
/// implicit (piped) stdin still works, and neither can be mixed with paths. The
/// gated case — no paths at an interactive terminal — is a usage error rather
/// than a silent wait; it needs a pty to reproduce, so the decision itself is
/// unit-tested in `main.rs` (`resolve_inputs`).
#[test]
fn dash_formats_stdin_to_stdout() {
    let dir = sandbox();

    let output = run_stdin(dir.path(), &["format", "-"], Some(UNFORMATTED));

    assert!(output.status.success(), "stdin should format cleanly");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "y = 2\n");
}

#[test]
fn piped_stdin_still_needs_no_dash() {
    // The pre-`-` spelling stays valid: a pipe is not a terminal, so nothing a
    // script or CI step does today changes behavior.
    let dir = sandbox();

    let output = run_stdin(dir.path(), &["format"], Some(UNFORMATTED));

    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "y = 2\n");
}

#[test]
fn safe_formats_verified_stdin() {
    let dir = sandbox();

    let output = run_stdin(dir.path(), &["format", "--safe", "-"], Some("x=.5\n"));

    assert!(output.status.success(), "safe stdin should format cleanly");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "x = 0.5\n");
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
}

#[test]
fn safe_preserves_macro_newline_operator_boundary() {
    let dir = sandbox();
    for (input, expected) in [
        ("(@m x\n - y)", "((@m x) - y)\n"),
        ("(@m x\r\n -y)", "((@m x) - y)\r\n"),
    ] {
        let output = run_stdin(dir.path(), &["format", "--safe", "-"], Some(input));
        assert!(output.status.success(), "{input:?}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        assert!(output.stderr.is_empty(), "{output:?}");
    }
}

#[test]
fn safe_config_applies_to_stdin_and_no_config_bypasses_it() {
    let dir = sandbox();
    std::fs::write(dir.path().join("fatou.toml"), "[format]\nsafe = true\n").unwrap();
    let output = run_stdin(dir.path(), &["format", "-"], Some("function f("));
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("input does not parse cleanly")
    );

    let output = run_stdin(dir.path(), &["format", "-"], Some("# keep\nx=.5\n"));
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "# keep\nx = 0.5\n"
    );

    let output = run_stdin(
        dir.path(),
        &["--no-config", "format", "-"],
        Some("function f("),
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "function f(\n");
}

#[test]
fn safe_formats_standalone_colons_with_trailing_spaces() {
    let dir = sandbox();
    let input = "A[ rows, : ]\nview( A, i, : )\n";
    let output = run_stdin(dir.path(), &["format", "--safe", "-"], Some(input));

    assert!(output.status.success(), "{:?}", output);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "A[rows, :]\nview(A, i, :)\n"
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn lint_checks_files_containing_standalone_colons_with_trailing_spaces() {
    let dir = sandbox();
    std::fs::write(
        dir.path().join("fatou.toml"),
        "[lint]\nselect = [\"nothing-comparison\"]\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("input.jl"),
        "A[ rows, : ]\nview( A, i, : )\nx == nothing\n",
    )
    .unwrap();
    let output = run(dir.path(), &["lint", "input.jl"]);

    assert_eq!(output.status.code(), Some(1), "{:?}", output);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("nothing-comparison"), "{stderr}");
    assert!(!stderr.contains("parse-error"), "{stderr}");
}

#[test]
fn lint_json_reports_execution_errors_as_objects() {
    let dir = sandbox();

    for (args, message) in [
        (vec!["lint", "--output", "json", "missing.jl"], "missing.jl"),
        (
            vec!["lint", "--output", "json", "-"],
            "cannot read from stdin",
        ),
        (
            vec![
                "lint",
                "--output",
                "json",
                "--config",
                "missing.toml",
                "input.jl",
            ],
            "missing.toml",
        ),
    ] {
        let output = run(dir.path(), &args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(
            error["error"].as_str().unwrap().contains(message),
            "{error}"
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains(message));
    }
}

// macOS's default filesystem rejects the invalid UTF-8 test filename.
#[cfg(all(unix, not(target_vendor = "apple")))]
#[test]
fn lint_json_reports_non_utf8_diagnostic_paths_as_serialization_errors() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let dir = sandbox();
    let path = dir.path().join(OsStr::from_bytes(b"bad-\xff.jl"));
    std::fs::write(path, "function f(").unwrap();

    for args in [
        vec!["lint", "--output", "json", "."],
        vec!["lint", "--output", "json", "--fix", "."],
    ] {
        let output = run(dir.path(), &args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let message = error["error"].as_str().unwrap();
        assert!(message.contains("serialize lint diagnostics"), "{error}");
        assert!(message.contains("UTF-8"), "{error}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(message));
    }
}

#[test]
fn safe_stdin_fails_closed_without_output() {
    let dir = sandbox();

    let output = run_stdin(
        dir.path(),
        &["format", "--safe", "--quiet", "-"],
        Some("function f("),
    );

    assert!(!output.status.success());
    assert!(
        output.stdout.is_empty(),
        "unverified output must not be emitted"
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("safe formatting verification failed")
            && stderr.contains("input does not parse cleanly"),
        "unexpected error: {stderr}"
    );
}

#[test]
fn safe_stdin_rejects_overflowing_decimal_literals() {
    let dir = sandbox();

    let output = run_stdin(
        dir.path(),
        &["format", "--safe", "--quiet", "-"],
        Some("x=1e400\n"),
    );

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("input does not parse cleanly")
            && stderr.contains("overflow in floating point literal"),
        "unexpected error: {stderr}"
    );
}

#[test]
fn ordinary_stdin_formatting_remains_best_effort() {
    let dir = sandbox();

    let output = run_stdin(dir.path(), &["format", "-"], Some("function f("));

    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "function f(\n");
}

#[test]
fn safe_batch_preflights_every_file_before_writing() {
    let dir = sandbox();
    std::fs::write(dir.path().join("broken.jl"), "function f(").unwrap();

    let output = run(dir.path(), &["format", "--safe", "input.jl", "broken.jl"]);

    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("broken.jl"),
        "the verification error should identify its file"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("input.jl")).unwrap(),
        UNFORMATTED,
        "a failed safe preflight must leave the whole batch untouched"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("broken.jl")).unwrap(),
        "function f("
    );
}

#[test]
fn safe_check_preserves_the_existing_diff_contract() {
    let dir = sandbox();

    let output = run(dir.path(), &["format", "--safe", "--check", "input.jl"]);

    assert!(!output.status.success(), "unformatted file should exit 1");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("would reformat"));
    assert!(stdout.contains("-y  =  2") && stdout.contains("+y = 2"));
}

#[test]
fn safe_check_emits_no_diff_when_verification_fails() {
    let dir = sandbox();
    std::fs::write(dir.path().join("broken.jl"), "function f(").unwrap();

    let output = run(
        dir.path(),
        &["format", "--safe", "--check", "input.jl", "broken.jl"],
    );

    assert!(!output.status.success());
    assert!(
        output.stdout.is_empty(),
        "no diff should be rendered for a batch that was not fully verified"
    );
}

#[test]
fn dash_cannot_be_mixed_with_paths() {
    let dir = sandbox();

    let output = run(dir.path(), &["format", "-", "input.jl"]);

    // Clap's own usage-error exit code, so the message reads like any other
    // argument mistake.
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("cannot be combined with other paths"),
        "expected the conflict error, got:\n{stderr}"
    );
    // The named file must be left alone.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("input.jl")).unwrap(),
        UNFORMATTED
    );
}

#[test]
fn check_rejects_stdin() {
    // `--check` reports on files it leaves on disk; before, a piped `--check`
    // with no paths silently formatted to stdout and exited 0 instead.
    let dir = sandbox();
    // Exceed the pipe buffer so rejection closes stdin before the write finishes.
    let input = UNFORMATTED.repeat(128 * 1024);

    for args in [&["format", "--check", "-"][..], &["format", "--check"][..]] {
        let output = run_stdin(dir.path(), args, Some(&input));
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(output.stdout.is_empty(), "args: {args:?}");
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("cannot read from stdin"),
            "args: {args:?}"
        );
    }
}

#[test]
fn lint_rejects_stdin_by_name() {
    // `lint` has no stdin pipeline, so `-` must not be walked as a file path.
    let dir = sandbox();

    let output = run(dir.path(), &["lint", "-"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("cannot read from stdin")
    );
}
