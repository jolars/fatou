//! Process-level tests for config resolution order: project `fatou.toml`, then
//! `$FATOU_CONFIG`, then the global user config, then built-in defaults.
//!
//! These run the real binary (`CARGO_BIN_EXE_fatou`) with `$HOME`,
//! `$XDG_CONFIG_HOME`, and `%APPDATA%` pointed inside the test's temp dir, so a
//! developer's own global config can neither leak in nor be clobbered.

use std::io::BufReader;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use fatou::text::{LineIndex, PositionEncoding};
use lsp_server::{Message, Notification};
use lsp_types::TextEdit;
use serde_json::{Value, json};
use tempfile::TempDir;

/// A source line that fits in the default width of 92 but not in 40, so the
/// resolved `line-width` decides whether `format --check` reports a diff.
const WIDE_CALL: &str = "result = some_function(alpha, beta, gamma, delta, epsilon, zeta)\n";

#[test]
fn safe_format_config_preflights_files_and_checks() {
    let sandbox = Sandbox::new();
    std::fs::write(sandbox.path().join("fatou.toml"), "[format]\nsafe = true\n").unwrap();
    std::fs::write(sandbox.path().join("input.jl"), "x=1\n").unwrap();
    std::fs::write(sandbox.path().join("broken.jl"), "function f(").unwrap();

    for args in [
        vec!["format", "input.jl", "broken.jl"],
        vec!["format", "--check", "input.jl", "broken.jl"],
    ] {
        let output = sandbox.run(sandbox.path(), &[], &args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(
            stderr(&output).contains("safe formatting verification failed"),
            "{output:?}"
        );
        assert!(stderr(&output).contains("broken.jl"), "{output:?}");
        assert_eq!(
            std::fs::read_to_string(sandbox.path().join("input.jl")).unwrap(),
            "x=1\n"
        );
        assert_eq!(
            std::fs::read_to_string(sandbox.path().join("broken.jl")).unwrap(),
            "function f("
        );
    }

    let output = sandbox.run(sandbox.path(), &[], &["format", "input.jl"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(sandbox.path().join("input.jl")).unwrap(),
        "x = 1\n"
    );
}

#[test]
fn safe_format_config_is_inherited_and_can_be_disabled() {
    let sandbox = Sandbox::new();
    std::fs::write(sandbox.path().join("base.toml"), "[format]\nsafe = true\n").unwrap();
    std::fs::write(sandbox.path().join("fatou.toml"), "extend = 'base.toml'\n").unwrap();
    std::fs::write(sandbox.path().join("input.jl"), "function f(").unwrap();
    let output = sandbox.format_check(&[], &[]);
    assert!(
        stderr(&output).contains("input does not parse cleanly"),
        "{output:?}"
    );

    std::fs::write(
        sandbox.path().join("fatou.toml"),
        "extend = 'base.toml'\n[format]\nsafe = false\n",
    )
    .unwrap();
    let output = sandbox.format_check(&[], &[]);
    assert!(would_reformat(&output), "{output:?}");
    let output = sandbox.run(
        sandbox.path(),
        &[],
        &["format", "--safe", "--check", "input.jl"],
    );
    assert!(
        stderr(&output).contains("input does not parse cleanly"),
        "{output:?}"
    );
}

struct Sandbox {
    dir: TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let sandbox = Self {
            dir: TempDir::new().unwrap(),
        };
        std::fs::create_dir(sandbox.path().join(".git")).unwrap();
        std::fs::write(sandbox.path().join("input.jl"), WIDE_CALL).unwrap();
        sandbox
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Write a config file at `relative`, creating parent directories.
    fn write_config(&self, relative: &str, line_width: u32) -> std::path::PathBuf {
        let path = self.path().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("[format]\nline-width = {line_width}\n")).unwrap();
        path
    }

    /// Create a git repository at `relative` holding its own `input.jl`, and
    /// return its path. Only the `.git` marker matters, so no real repository
    /// is initialized.
    fn write_repo(&self, relative: &str) -> std::path::PathBuf {
        let repo = self.path().join(relative);
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join("input.jl"), WIDE_CALL).unwrap();
        repo
    }

    fn command(&self, cwd: &Path, env: &[(&str, &str)], args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fatou"));
        command
            .args(args)
            .current_dir(cwd)
            // Sandbox every candidate global-config location inside the temp
            // dir (`$XDG_CONFIG_HOME`, `$HOME/.config`, and the platform config
            // dir, which derives from `$HOME`/`%APPDATA%`).
            .env("XDG_CONFIG_HOME", self.path().join("xdg-config"))
            .env("HOME", self.path())
            .env("APPDATA", self.path())
            .env_remove("FATOU_CONFIG");
        for (key, value) in env {
            command.env(key, value);
        }
        command
    }

    /// Run fatou in `cwd` with the sandboxed environment, plus any extra env
    /// vars, and the given arguments.
    fn run(&self, cwd: &Path, env: &[(&str, &str)], args: &[&str]) -> Output {
        self.command(cwd, env, args).output().expect("run fatou")
    }

    /// Run `fatou format --check input.jl` at the sandbox root, with `args`
    /// passed ahead of the subcommand as global flags.
    fn format_check(&self, env: &[(&str, &str)], args: &[&str]) -> Output {
        self.format_check_in(self.path(), env, args)
    }

    /// [`format_check`](Self::format_check) from a chosen working directory.
    fn format_check_in(&self, cwd: &Path, env: &[(&str, &str)], args: &[&str]) -> Output {
        self.run(
            cwd,
            env,
            &[args, &["format", "--check", "input.jl"]].concat(),
        )
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// `format --check` exits non-zero exactly when the file would be reformatted,
/// which is how these tests observe the `line-width` that took effect.
fn would_reformat(output: &Output) -> bool {
    !output.status.success()
}

#[test]
fn defaults_apply_without_any_config() {
    let sandbox = Sandbox::new();

    let output = sandbox.format_check(&[], &[]);

    assert!(
        !would_reformat(&output),
        "the line fits the default width of 92; stderr: {}",
        stderr(&output)
    );
}

#[test]
fn global_config_applies_without_a_project_config() {
    let sandbox = Sandbox::new();
    sandbox.write_config("xdg-config/fatou/fatou.toml", 40);

    let output = sandbox.format_check(&[], &[]);

    assert!(
        would_reformat(&output),
        "the global width of 40 should force a break; stderr: {}",
        stderr(&output)
    );
}

/// The `~/.config` candidate is checked on every platform, not just where XDG
/// is the native convention.
#[test]
fn global_config_is_found_under_dot_config() {
    let sandbox = Sandbox::new();
    sandbox.write_config(".config/fatou/fatou.toml", 40);

    let output = sandbox.format_check(&[], &[]);

    assert!(
        would_reformat(&output),
        "`~/.config/fatou/fatou.toml` should apply; stderr: {}",
        stderr(&output)
    );
}

#[test]
fn project_config_wins_over_global() {
    let sandbox = Sandbox::new();
    sandbox.write_config("xdg-config/fatou/fatou.toml", 40);
    sandbox.write_config("fatou.toml", 120);

    let output = sandbox.format_check(&[], &[]);

    assert!(
        !would_reformat(&output),
        "the project width of 120 should win; stderr: {}",
        stderr(&output)
    );
}

#[test]
fn env_config_wins_over_global() {
    let sandbox = Sandbox::new();
    sandbox.write_config("xdg-config/fatou/fatou.toml", 40);
    let env = sandbox.write_config("elsewhere/synced.toml", 120);

    let output = sandbox.format_check(&[("FATOU_CONFIG", env.to_str().unwrap())], &[]);

    assert!(
        !would_reformat(&output),
        "the `$FATOU_CONFIG` width of 120 should win; stderr: {}",
        stderr(&output)
    );
}

#[test]
fn project_config_wins_over_env_without_merging() {
    let sandbox = Sandbox::new();
    sandbox.write_config("shared.toml", 40);
    std::fs::write(sandbox.path().join("fatou.toml"), "").unwrap();

    let output = sandbox.format_check(&[("FATOU_CONFIG", "shared.toml")], &[]);

    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn project_config_extends_a_shared_file() {
    let sandbox = Sandbox::new();
    sandbox.write_config("shared/base.toml", 40);
    std::fs::write(
        sandbox.path().join("fatou.toml"),
        "extend = \"shared/base.toml\"\n",
    )
    .unwrap();
    let output = sandbox.format_check(&[], &[]);
    assert!(would_reformat(&output), "{}", stderr(&output));

    std::fs::write(
        sandbox.path().join("fatou.toml"),
        "extend = \"shared/base.toml\"\n[format]\nline-width = 120\n",
    )
    .unwrap();
    let output = sandbox.format_check(&[], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn explicit_config_overrides_missing_env_config() {
    let sandbox = Sandbox::new();
    sandbox.write_config("explicit.toml", 120);
    sandbox.write_config("fatou.toml", 40);

    let output = sandbox.format_check(
        &[("FATOU_CONFIG", "missing.toml")],
        &["--config", "explicit.toml"],
    );

    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn no_config_ignores_missing_env_config() {
    let sandbox = Sandbox::new();
    sandbox.write_config("fatou.toml", 40);

    let output = sandbox.format_check(&[("FATOU_CONFIG", "missing.toml")], &["--no-config"]);

    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn empty_env_config_uses_global_config() {
    let sandbox = Sandbox::new();
    sandbox.write_config("xdg-config/fatou/fatou.toml", 40);

    let output = sandbox.format_check(&[("FATOU_CONFIG", "")], &[]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(String::from_utf8_lossy(&output.stdout).contains("would reformat"));
}

#[test]
fn relative_env_config_resolves_from_working_directory() {
    let sandbox = Sandbox::new();
    sandbox.write_config("synced/shared.toml", 40);
    let repo = sandbox.write_repo("project");

    let output = sandbox.format_check_in(&repo, &[("FATOU_CONFIG", "../synced/shared.toml")], &[]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(String::from_utf8_lossy(&output.stdout).contains("would reformat"));
}

#[test]
fn malformed_env_config_is_an_error() {
    let sandbox = Sandbox::new();
    sandbox.write_config("xdg-config/fatou/fatou.toml", 120);
    std::fs::write(sandbox.path().join("shared.toml"), "[format]\nindnt = 2\n").unwrap();

    let output = sandbox.format_check(&[("FATOU_CONFIG", "shared.toml")], &[]);

    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("shared.toml"),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains("indnt"), "{}", stderr(&output));
}

#[test]
fn no_config_ignores_the_global_config() {
    let sandbox = Sandbox::new();
    sandbox.write_config("xdg-config/fatou/fatou.toml", 40);

    let output = sandbox.format_check(&[], &["--no-config"]);

    assert!(
        !would_reformat(&output),
        "`--no-config` should fall back to the defaults; stderr: {}",
        stderr(&output)
    );
}

/// A dangling `$FATOU_CONFIG` is a hard error, not a silent fall-through that
/// would hide a typo'd path indefinitely.
#[test]
fn dangling_env_config_is_an_error() {
    let sandbox = Sandbox::new();
    let missing = sandbox.path().join("nope.toml");

    let output = sandbox.format_check(&[("FATOU_CONFIG", missing.to_str().unwrap())], &[]);

    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("nope.toml"),
        "the error should name the file; stderr: {}",
        stderr(&output)
    );
}

/// A `fatou.toml` above a repository belongs to an unrelated tree, so the walk
/// stops at the repository root rather than inheriting it.
#[test]
fn discovery_stops_at_the_repository_root() {
    let sandbox = Sandbox::new();
    sandbox.write_config("fatou.toml", 40);
    let repo = sandbox.write_repo("repo");

    let output = sandbox.format_check_in(&repo, &[], &[]);

    assert!(
        !would_reformat(&output),
        "the config above the repo should not apply; stderr: {}",
        stderr(&output)
    );
}

/// The boundary directory is searched before the walk stops, so the usual
/// layout (`fatou.toml` beside `.git`) still resolves.
#[test]
fn config_at_the_repository_root_applies() {
    let sandbox = Sandbox::new();
    let repo = sandbox.write_repo("repo");
    sandbox.write_config("repo/fatou.toml", 40);

    let output = sandbox.format_check_in(&repo, &[], &[]);

    assert!(
        would_reformat(&output),
        "a config beside `.git` should apply; stderr: {}",
        stderr(&output)
    );
}

/// The boundary stops project discovery, not resolution: the global config is
/// still the fallback inside a repository. This is the intended replacement for
/// a config parked above the repo.
#[test]
fn global_config_applies_inside_a_repository() {
    let sandbox = Sandbox::new();
    sandbox.write_config("xdg-config/fatou/fatou.toml", 40);
    let repo = sandbox.write_repo("repo");

    let output = sandbox.format_check_in(&repo, &[], &[]);

    assert!(
        would_reformat(&output),
        "the global width of 40 should apply inside the repo; stderr: {}",
        stderr(&output)
    );
}

/// Relative excludes in a global config have no project directory to anchor at,
/// so they resolve against the working directory instead.
#[test]
fn global_config_excludes_resolve_against_the_working_directory() {
    let sandbox = Sandbox::new();
    let global = sandbox.path().join("xdg-config/fatou/fatou.toml");
    std::fs::create_dir_all(global.parent().unwrap()).unwrap();
    std::fs::write(&global, "exclude = [\"vendor/\"]\n").unwrap();
    std::fs::create_dir_all(sandbox.path().join("vendor")).unwrap();
    std::fs::write(sandbox.path().join("vendor/bad.jl"), "x=1\n").unwrap();

    let output = sandbox.run(sandbox.path(), &[], &["format", "--check", "."]);

    assert!(
        output.status.success(),
        "`vendor/` should be pruned relative to the working directory; stderr: {}",
        stderr(&output)
    );
}

#[test]
fn env_config_excludes_resolve_against_the_working_directory() {
    let sandbox = Sandbox::new();
    let config = sandbox.write_config("synced/shared.toml", 120);
    std::fs::write(&config, "exclude = [\"vendor/\"]\n").unwrap();
    std::fs::create_dir(sandbox.path().join("vendor")).unwrap();
    std::fs::write(sandbox.path().join("vendor/bad.jl"), "x=1\n").unwrap();

    let output = sandbox.run(
        sandbox.path(),
        &[("FATOU_CONFIG", config.to_str().unwrap())],
        &["format", "--check", "."],
    );

    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn nested_format_config_applies_to_files_walks_globs_and_lsp() {
    let sandbox = Sandbox::new();
    sandbox.write_config("fatou.toml", 120);
    sandbox.write_config("nested/fatou.toml", 40);
    let root = sandbox.path();
    std::fs::write(root.join("nested/input.jl"), WIDE_CALL).unwrap();
    for (cwd, input) in [
        (root, "nested/input.jl"),
        (root, "."),
        (root, "**/*.jl"),
        (&root.join("nested"), "input.jl"),
    ] {
        let output = sandbox.run(cwd, &[], &["format", "--check", input]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter(|line| line.starts_with("would reformat "))
                .count(),
            1,
        );
    }

    let output = sandbox.run(
        root,
        &[],
        &["--config", "fatou.toml", "format", "--check", "."],
    );
    assert!(output.status.success(), "{output:?}");
    let output = sandbox.run(root, &[], &["--no-config", "format", "--check", "."]);
    assert!(output.status.success(), "{output:?}");

    let output = sandbox.run(root, &[], &["format", "."]);
    assert!(output.status.success(), "{output:?}");
    let formatted = std::fs::read_to_string(root.join("nested/input.jl")).unwrap();
    assert_eq!(
        formatted,
        lsp_format_path(&sandbox, "", "nested/input.jl", WIDE_CALL).0,
    );
    assert_ne!(formatted, WIDE_CALL);
    assert_eq!(
        std::fs::read_to_string(root.join("input.jl")).unwrap(),
        WIDE_CALL
    );
}

#[test]
fn glob_from_a_repo_does_not_load_config_above_it() {
    let sandbox = Sandbox::new();
    let repo = sandbox.write_repo("repo");
    std::fs::write(sandbox.path().join("fatou.toml"), "[broken").unwrap();
    let output = sandbox.run(&repo, &[], &["format", "--check", "**/*.jl"]);
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn nested_safe_config_preflights_the_whole_format_batch() {
    let sandbox = Sandbox::new();
    let root = sandbox.path();
    std::fs::create_dir(root.join("nested")).unwrap();
    std::fs::write(root.join("nested/fatou.toml"), "[format]\nsafe = true\n").unwrap();
    std::fs::write(root.join("input.jl"), "x=1\n").unwrap();
    std::fs::write(root.join("nested/broken.jl"), "function f(").unwrap();
    let output = sandbox.run(root, &[], &["format", "."]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(stderr(&output).contains("safe formatting verification failed"));
    assert_eq!(
        std::fs::read_to_string(root.join("input.jl")).unwrap(),
        "x=1\n"
    );
}

#[test]
fn traversal_uses_local_excludes_after_the_parent_admits_a_directory() {
    let sandbox = Sandbox::new();
    let root = sandbox.path();
    std::fs::create_dir(root.join("nested")).unwrap();
    std::fs::create_dir(root.join("pruned")).unwrap();
    std::fs::write(root.join("fatou.toml"), "exclude = ['/pruned/']\n").unwrap();
    std::fs::write(root.join("nested/fatou.toml"), "exclude = ['/skip.jl']\n").unwrap();
    std::fs::write(root.join("pruned/fatou.toml"), "[broken").unwrap();
    for path in ["nested/keep.jl", "nested/skip.jl", "pruned/input.jl"] {
        std::fs::write(root.join(path), "x=1\n").unwrap();
    }
    let output = sandbox.run(root, &[], &["format", "."]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(root.join("nested/keep.jl")).unwrap(),
        "x = 1\n"
    );
    for path in ["nested/skip.jl", "pruned/input.jl"] {
        assert_eq!(std::fs::read_to_string(root.join(path)).unwrap(), "x=1\n");
    }
    let output = sandbox.run(root, &[], &["format", "--check", "nested/skip.jl"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let output = sandbox.run(
        root,
        &[],
        &["format", "--check", "--force-exclude", "nested/skip.jl"],
    );
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn stdin_filepath_anchors_config_without_reading_the_file() {
    let sandbox = Sandbox::new();
    let root = sandbox.path();
    sandbox.write_config("fatou.toml", 120);
    sandbox.write_config("nested/fatou.toml", 40);

    for (args, unchanged) in [
        (&["format", "-"][..], true),
        (
            &["format", "--stdin-file-path", "nested/new/unsaved.jl", "-"][..],
            false,
        ),
    ] {
        let input = std::fs::File::open(root.join("input.jl")).unwrap();
        let output = sandbox
            .command(root, &[], args)
            .stdin(input)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout == WIDE_CALL.as_bytes(), unchanged);
        assert!(!root.join("nested/new/unsaved.jl").exists());
    }
}

#[test]
fn parse_uses_named_stdin_for_config_discovery() {
    let sandbox = Sandbox::new();
    let root = sandbox.path();
    std::fs::create_dir(root.join("nested")).unwrap();
    std::fs::write(root.join("fatou.toml"), "[").unwrap();
    let config = root.join("nested").join("fatou.toml");
    // Parse consumes project settings without compiling format and lint excludes.
    std::fs::write(&config, "exclude = ['[z-a]']\n").unwrap();

    let args = [
        "parse",
        "--verify",
        "--stdin-file-path",
        "nested/unsaved.jl",
        "-",
    ];
    let command = || {
        sandbox
            .command(root, &[], &args)
            .stdin(std::fs::File::open(root.join("input.jl")).unwrap())
            .output()
            .unwrap()
    };
    let output = command();
    assert!(output.status.success(), "{output:?}");
    std::fs::write(&config, "[").unwrap();
    let output = command();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(
        stderr(&output).contains(&config.display().to_string()),
        "{output:?}"
    );
}

#[test]
fn lint_and_fix_use_each_files_config() {
    let sandbox = Sandbox::new();
    let root = sandbox.path();
    std::fs::create_dir(root.join("nested")).unwrap();
    std::fs::write(
        root.join("fatou.toml"),
        "[lint]\nselect = ['assignment-in-condition']\n",
    )
    .unwrap();
    std::fs::write(root.join("nested/fatou.toml"), "[lint]\nselect = []\n").unwrap();
    let text = "if a = 1\n    a\nend\n";
    for path in ["input.jl", "nested/input.jl"] {
        std::fs::write(root.join(path), text).unwrap();
    }
    let output = sandbox.run(root, &[], &["lint", "--output=json", "."]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let diagnostics: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["rule"], "assignment-in-condition");
    let output = sandbox.run(root, &[], &["lint", "--fix", "."]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(root.join("input.jl")).unwrap(),
        text.replace(" = ", " == ")
    );
    assert_eq!(
        std::fs::read_to_string(root.join("nested/input.jl")).unwrap(),
        text
    );
}

struct LspProcess {
    child: Child,
    messages: Receiver<Message>,
    notifications: Vec<Notification>,
}

impl LspProcess {
    fn start(mut command: Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start language server");
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (sender, messages) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(Some(message)) = Message::read(&mut stdout) {
                if sender.send(message).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            messages,
            notifications: Vec::new(),
        }
    }

    fn send(&mut self, message: Value) {
        serde_json::from_value::<Message>(message)
            .unwrap()
            .write(self.child.stdin.as_mut().unwrap())
            .unwrap();
    }

    fn response(&mut self, id: i32) -> Value {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match self
                .messages
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("language server response")
            {
                Message::Response(response) if response.id == id.into() => {
                    return response.response_result.unwrap();
                }
                Message::Notification(notification) => self.notifications.push(notification),
                _ => {}
            }
        }
    }
}

impl Drop for LspProcess {
    fn drop(&mut self) {
        // Reap the child even when a protocol assertion fails.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn script_uri(path: &Path) -> String {
    let path = path.to_str().unwrap().replace('\\', "/");
    let slash = if path.starts_with('/') { "" } else { "/" };
    let mut uri = format!("file://{slash}");
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                uri.push(byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

#[test]
fn script_entry_paths_are_relative_to_the_config_and_duplicates_are_ignored() {
    let sandbox = Sandbox::new();
    std::fs::create_dir(sandbox.path().join("scripts")).unwrap();
    std::fs::write(sandbox.path().join("fatou.toml"), "[project]\nentry-points = [\"scripts/main.jl\", \"scripts/./main.jl\"]\n[lint]\nselect = [\"undefined-name\"]\n").unwrap();
    std::fs::write(
        sandbox.path().join("scripts/main.jl"),
        "include(\"helper.jl\")\n",
    )
    .unwrap();
    std::fs::write(sandbox.path().join("scripts/helper.jl"), "f() = typo\n").unwrap();
    let output = sandbox.run(
        &sandbox.path().join("scripts"),
        &[],
        &["lint", "--output", "json", "helper.jl"],
    );
    let diagnostics: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(diagnostics.len(), 1, "{}", stderr(&output));
    assert_eq!(
        diagnostics[0]["message"]["body"]
            .as_str()
            .unwrap()
            .matches("main.jl")
            .count(),
        1
    );
}

#[test]
fn script_entry_configuration_rejects_unknown_keys_and_missing_entries() {
    let sandbox = Sandbox::new();
    for (config, message) in [
        ("[project]\nentry-point = []\n", "entry-point"),
        ("[project]\nentry-points = \"main.jl\"\n", "sequence"),
        (
            "[project]\nentry-points = [\"missing.jl\"]\n",
            "cannot read script entry point",
        ),
        (
            "[project]\nextend-entry-points = ['missing.jl']\n",
            "cannot read script entry point",
        ),
        (
            "[project]\nentry-points = ['scripts/[bad']\n",
            "invalid glob pattern",
        ),
        (
            "[project]\nextend-entry-points = ['scripts/[bad']\n",
            "invalid glob pattern",
        ),
    ] {
        std::fs::write(sandbox.path().join("fatou.toml"), config).unwrap();
        let output = sandbox.run(sandbox.path(), &[], &["lint", "input.jl"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
    }
}

fn wait_script_refresh(server: &mut LspProcess) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let message = server
            .messages
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("script diagnostic refresh");
        if let Message::Request(request) = message
            && request.method == "workspace/diagnostic/refresh"
        {
            server.send(json!({"jsonrpc":"2.0", "id":request.id, "result":null}));
            return;
        }
    }
}

#[test]
fn lsp_script_entry_refreshes_pull_diagnostics_after_include_edits() {
    let sandbox = Sandbox::new();
    let path = sandbox.path();
    std::fs::write(
        path.join("fatou.toml"),
        "[project]\nentry-points = [\"main.jl\"]\n[lint]\nselect = [\"undefined-name\"]\n",
    )
    .unwrap();
    let initial = "include(\"a.jl\")\ninclude(\"worker.jl\")\n";
    std::fs::write(path.join("main.jl"), initial).unwrap();
    std::fs::write(path.join("a.jl"), "provided = 1\n").unwrap();
    std::fs::write(path.join("b.jl"), "typo = 1\n").unwrap();
    let text = "f() = provided + typo\n";
    std::fs::write(path.join("worker.jl"), text).unwrap();
    let worker = script_uri(&path.join("worker.jl"));
    let entry = script_uri(&path.join("main.jl"));
    let mut server = LspProcess::start(sandbox.command(path, &[], &["lsp"]));
    server.send(
        json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{"capabilities":{
        "textDocument":{"diagnostic":{}}, "workspace":{"diagnostic":{"refreshSupport":true}}}}}),
    );
    server.response(1);
    server.send(json!({"jsonrpc":"2.0", "method":"initialized", "params":{}}));
    server.send(
        json!({"jsonrpc":"2.0", "method":"textDocument/didOpen", "params":{"textDocument":{
        "uri":worker, "languageId":"julia", "version":1, "text":text}}}),
    );
    wait_script_refresh(&mut server);
    server.send(json!({"jsonrpc":"2.0", "id":2, "method":"textDocument/diagnostic", "params":{"textDocument":{"uri":worker}}}));
    let first = server.response(2);
    assert_eq!(first["items"].as_array().unwrap().len(), 1, "{first}");
    assert!(
        first["items"][0]["message"]
            .as_str()
            .unwrap()
            .contains("`typo`")
    );
    server.send(
        json!({"jsonrpc":"2.0", "method":"textDocument/didOpen", "params":{"textDocument":{
        "uri":entry, "languageId":"julia", "version":1, "text":initial.replace("a.jl", "b.jl")}}}),
    );
    wait_script_refresh(&mut server);
    server.send(json!({"jsonrpc":"2.0", "id":3, "method":"textDocument/diagnostic", "params":{"textDocument":{"uri":worker}, "previousResultId":first["resultId"]}}));
    let second = server.response(3);
    assert_eq!(second["items"].as_array().unwrap().len(), 1, "{second}");
    assert!(
        second["items"][0]["message"]
            .as_str()
            .unwrap()
            .contains("`provided`")
    );
}

fn lsp_format(sandbox: &Sandbox, env_config: &str) -> (String, Vec<Notification>) {
    lsp_format_path(
        sandbox,
        env_config,
        "input.jl",
        "function f(x)\nreturn x\nend\n",
    )
}

fn lsp_format_path(
    sandbox: &Sandbox,
    env_config: &str,
    path: &str,
    source: &str,
) -> (String, Vec<Notification>) {
    let mut server = LspProcess::start(sandbox.command(
        sandbox.path(),
        &[("FATOU_CONFIG", env_config)],
        &["lsp"],
    ));
    let uri = script_uri(&sandbox.path().join(path));
    server.send(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"capabilities": {}, "processId": null,
            "initializationOptions": {"format": {"indent-width": 8}}}}));
    server.response(1);
    server.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
    server.send(json!({"jsonrpc": "2.0", "method": "textDocument/didOpen",
        "params": {"textDocument": {"uri": uri, "languageId": "julia",
            "version": 1, "text": source}}}));
    server.send(
        json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/formatting",
        "params": {"textDocument": {"uri": uri},
            "options": {"tabSize": 4, "insertSpaces": true}}}),
    );
    let mut edits: Vec<TextEdit> = serde_json::from_value(server.response(2)).unwrap();
    let line_index = LineIndex::new(source);
    let mut formatted = source.to_string();
    edits.sort_by_key(|edit| edit.range.start);
    for edit in edits.into_iter().rev() {
        let start = line_index.position_to_byte(edit.range.start, PositionEncoding::Utf16);
        let end = line_index.position_to_byte(edit.range.end, PositionEncoding::Utf16);
        formatted.replace_range(start..end, &edit.new_text);
    }
    server.send(json!({"jsonrpc": "2.0", "id": 3, "method": "shutdown", "params": null}));
    server.response(3);
    server.send(json!({"jsonrpc": "2.0", "method": "exit", "params": null}));
    (formatted, std::mem::take(&mut server.notifications))
}

#[test]
fn lsp_uses_env_config_before_global_and_client_settings() {
    let sandbox = Sandbox::new();
    sandbox.write_config("xdg-config/fatou/fatou.toml", 120);
    let config = sandbox.path().join("shared.toml");
    std::fs::write(&config, "[format]\nindent-width = 2\n").unwrap();

    let (formatted, _) = lsp_format(&sandbox, config.to_str().unwrap());

    assert_eq!(formatted, "function f(x)\n  return x\nend\n");
}

#[test]
fn lsp_project_config_shadows_env_without_merging() {
    let sandbox = Sandbox::new();
    std::fs::write(
        sandbox.path().join("shared.toml"),
        "[format]\nindent-width = 2\n",
    )
    .unwrap();
    std::fs::write(sandbox.path().join("fatou.toml"), "").unwrap();

    let (formatted, _) = lsp_format(&sandbox, "shared.toml");

    assert_eq!(formatted, "function f(x)\n    return x\nend\n");
}

#[test]
fn lsp_empty_env_config_uses_global_config() {
    let sandbox = Sandbox::new();
    let config = sandbox.write_config("xdg-config/fatou/fatou.toml", 120);
    std::fs::write(config, "[format]\nindent-width = 2\n").unwrap();

    let (formatted, _) = lsp_format(&sandbox, "");

    assert_eq!(formatted, "function f(x)\n  return x\nend\n");
}

#[test]
fn lsp_invalid_env_config_warns_and_uses_client_settings() {
    for contents in [None, Some("[format]\nindnt = 2\n")] {
        let sandbox = Sandbox::new();
        sandbox.write_config("xdg-config/fatou/fatou.toml", 120);
        if let Some(contents) = contents {
            std::fs::write(sandbox.path().join("shared.toml"), contents).unwrap();
        }

        let (formatted, notifications) = lsp_format(&sandbox, "shared.toml");

        assert_eq!(formatted, "function f(x)\n        return x\nend\n");
        let warnings: Vec<_> = notifications
            .iter()
            .filter(|note| note.method == "window/logMessage" && note.params["type"] == 2)
            .collect();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].params["message"]
                .as_str()
                .unwrap()
                .contains("shared.toml")
        );
    }
}

// --- lint configuration --------------------------------------------------

#[test]
fn version_compat_runtime_target_is_independent_of_syntax_edition() {
    let sandbox = Sandbox::new();
    std::fs::write(sandbox.path().join("input.jl"), "x +%= 1\n").unwrap();
    std::fs::write(
        sandbox.path().join("fatou.toml"),
        "[lint]\nselect = ['julia-version-compat']\n",
    )
    .unwrap();

    for (compat, edition, expected) in [
        (Some("1.13"), "1.14", Some("julia-version-compat")),
        (Some("1.14"), "1.13", Some("parse-error")),
        (None, "1.14", None),
    ] {
        let mut project = format!("[syntax]\njulia_version = '{edition}'\n");
        if let Some(compat) = compat {
            project.push_str(&format!("[compat]\njulia = '{compat}'\n"));
        }
        std::fs::write(sandbox.path().join("Project.toml"), project).unwrap();
        let output = sandbox.run(
            sandbox.path(),
            &[],
            &["lint", "--output", "json", "input.jl"],
        );
        assert_eq!(
            output.status.code(),
            Some(if expected.is_none() { 0 } else { 1 }),
            "{output:?}"
        );
        let diagnostics: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            diagnostics.len(),
            usize::from(expected.is_some()),
            "{diagnostics:?}"
        );
        if let Some(rule) = expected {
            assert_eq!(diagnostics[0]["rule"], rule);
        }
    }
}

/// Write `fatou.toml` and a Julia file at the sandbox root, then
/// `fatou lint` that file.
fn lint_with_config(sandbox: &Sandbox, config: &str, source: &str) -> Output {
    std::fs::write(sandbox.path().join("fatou.toml"), config).unwrap();
    std::fs::write(sandbox.path().join("lint.jl"), source).unwrap();
    sandbox.run(sandbox.path(), &[], &["lint", "lint.jl"])
}

#[test]
fn cli_extend_select_adds_rules_and_ignore_takes_precedence() {
    let sandbox = Sandbox::new();
    let source = "function f(x)\n    unused = x\n    return missing_name\nend\n";
    for (settings, expected) in [
        ("", vec!["unused-binding"]),
        ("extend-select = []", vec!["unused-binding"]),
        (
            "extend-select = [\"undefined-name\"]",
            vec!["undefined-name", "unused-binding"],
        ),
        (
            "select = [\"unused-binding\"]\nextend-select = [\"undefined-name\", \"unused-binding\", \"undefined-name\"]",
            vec!["undefined-name", "unused-binding"],
        ),
        (
            "select = []\nextend-select = [\"undefined-name\"]",
            vec!["undefined-name"],
        ),
        (
            "extend-select = [\"undefined-name\"]\nignore = [\"undefined-name\"]",
            vec!["unused-binding"],
        ),
        (
            "extend-select = [\"undefined-name\"]\nignore = [\"unused-binding\"]",
            vec!["undefined-name"],
        ),
    ] {
        std::fs::write(
            sandbox.path().join("fatou.toml"),
            format!("[lint]\n{settings}\n"),
        )
        .unwrap();
        std::fs::write(sandbox.path().join("lint.jl"), source).unwrap();
        let output = sandbox.run(
            sandbox.path(),
            &[],
            &["lint", "--output", "json", "lint.jl"],
        );
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        let diagnostics: Vec<Value> = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{settings}: {error}: {}", stderr(&output)));
        let mut rules: Vec<_> = diagnostics
            .iter()
            .map(|diagnostic| diagnostic["rule"].as_str().unwrap())
            .collect();
        rules.sort_unstable();
        assert_eq!(rules, expected, "{settings}");
    }
}

#[test]
fn cli_extend_select_warns_once_for_unknown_rules() {
    let sandbox = Sandbox::new();
    let output = lint_with_config(
        &sandbox,
        "[lint]\nextend-select = [\"future-rule\", \"future-rule\"]\nignore = [\"future-rule\"]\n",
        "f(x) = x\n",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stderr(&output)
            .matches("unknown rule `future-rule`")
            .count(),
        1
    );
}

const EXITS: &str = "function cleanup()\n    exit(1)\nend\n";

#[test]
fn cli_reports_a_builtin_discouraged_function_by_default() {
    let sandbox = Sandbox::new();

    let output = lint_with_config(&sandbox, "", EXITS);

    assert!(
        stderr(&output).contains("`exit` is discouraged"),
        "stderr: {}",
        stderr(&output)
    );
}

#[test]
fn cli_lint_rules_table_extends_the_deny_list() {
    let sandbox = Sandbox::new();

    let output = lint_with_config(
        &sandbox,
        "[lint.rules.discouraged-function]\nextend-functions = { sleep = \"use a timer\" }\n",
        "function f()\n    sleep(1)\n    exit(1)\nend\n",
    );

    let stderr = stderr(&output);
    assert!(
        stderr.contains("`sleep` is discouraged: use a timer"),
        "{stderr}"
    );
    assert!(
        stderr.contains("`exit` is discouraged"),
        "extend keeps the built-ins: {stderr}"
    );
}

#[test]
fn cli_lint_rules_empty_functions_table_silences_the_rule() {
    let sandbox = Sandbox::new();

    let output = lint_with_config(
        &sandbox,
        "[lint.rules.discouraged-function]\nfunctions = {}\n",
        EXITS,
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));
}

#[test]
fn cli_unknown_rule_table_is_a_config_parse_error() {
    let sandbox = Sandbox::new();

    let output = lint_with_config(&sandbox, "[lint.rules.discouraged-funktion]\n", EXITS);

    assert!(!output.status.success());
    let stderr = stderr(&output);
    assert!(
        stderr.contains("discouraged-funktion"),
        "the typo should be named: {stderr}"
    );
}

#[test]
fn conventional_script_roots_enable_undefined_names_and_respect_override() {
    let sandbox = Sandbox::new();
    std::fs::write(sandbox.path().join("Project.toml"), "").unwrap();
    for entry in [
        "test/runtests.jl",
        "docs/make.jl",
        "deps/build.jl",
        "benchmark/benchmarks.jl",
    ] {
        let path = sandbox.path().join(entry);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "f() = misspelled_name\n").unwrap();
        let output = sandbox.run(sandbox.path(), &[], &["lint", "--output", "json", entry]);
        let diagnostics: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            diagnostics.iter().any(|d| d["rule"] == "undefined-name"),
            !entry.starts_with("benchmark/"),
            "{}",
            stderr(&output)
        );
    }
    std::fs::write(
        sandbox.path().join("fatou.toml"),
        "[project]\nentry-points = []\n",
    )
    .unwrap();
    let output = sandbox.run(
        sandbox.path(),
        &[],
        &["lint", "--output", "json", "test/runtests.jl"],
    );
    let diagnostics: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!diagnostics.iter().any(|d| d["rule"] == "undefined-name"));
}

#[test]
fn entry_point_globs_replace_or_extend_defaults() {
    let sandbox = Sandbox::new();
    std::fs::write(sandbox.path().join("Project.toml"), "").unwrap();
    for entry in [
        "test/runtests.jl",
        "scripts/main.jl",
        "scripts/nested/other.jl",
    ] {
        let path = sandbox.path().join(entry);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "f() = misspelled_name\n").unwrap();
    }
    for (config, expected) in [
        ("[project]\nextend-entry-points = ['scripts/**/*.jl']\n", 3),
        ("[project]\nentry-points = ['scripts/**/*.jl']\n", 2),
        (
            "[project]\nentry-points = []\nextend-entry-points = ['scripts/**/*.jl']\n",
            2,
        ),
        ("[project]\nextend-entry-points = ['missing/**/*.jl']\n", 1),
        (
            "[project]\nentry-points = ['scripts/**/*.jl', 'scripts/main.jl']\n",
            2,
        ),
    ] {
        std::fs::write(sandbox.path().join("fatou.toml"), config).unwrap();
        let output = sandbox.run(sandbox.path(), &[], &["lint", "--output", "json", "."]);
        let diagnostics: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
        let count = diagnostics
            .iter()
            .filter(|d| d["rule"] == "undefined-name")
            .count();
        assert_eq!(count, expected, "{config}: {}", stderr(&output));
    }
}
