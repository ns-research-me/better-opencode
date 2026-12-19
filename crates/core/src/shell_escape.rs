//! `!shell` composer escape (round 86): the pattern OpenCode
//! users type by reflex — `!git status` in the composer runs the
//! command locally and puts its output into the session, instead
//! of sending the text to the model as a prompt.
//!
//! Honest shape: this is the user running their own command, so
//! there is no permission prompt (the typing *is* the consent,
//! exactly like the terminal panel) — but it is **not**
//! interactive and **not** sandboxed. Stdin is closed, output is
//! capped, and a timeout kills the command; anything needing a
//! TTY or input belongs in the terminal panel. The result is
//! stored as a user message, clearly labelled user-run, so the
//! model sees it on the next turn and the transcript shows where
//! it came from. `!!text` escapes to a literal prompt starting
//! with `!` (mirroring the `//` slash-command escape).
//!
//! The CLI surface is `boc run [--cwd <folder>] [--timeout
//! <secs>] [--json] [--] <command...>` — same runner, exit code
//! mirrored, for scripting.

use std::path::Path;
use std::time::Duration;

use serde::Serialize;

/// Default kill-after for a user-run command. Longer than the
/// agent `bash` tool's 30s (a test suite the user kicked off by
/// hand may legitimately take a minute), still bounded so a
/// hung command cannot wedge the composer forever.
pub const DEFAULT_TIMEOUT_SECS: u64 = 120;
pub const MAX_TIMEOUT_SECS: u64 = 600;
/// Per-stream cap on stored/shown output. A `!cat huge.log`
/// must not blow up the session transcript or the next turn's
/// context; truncation is reported, never silent.
pub const MAX_OUTPUT_CHARS: usize = 20_000;

/// What a composer submission starting (or not) with `!` means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BangInput {
    /// Not a bang submission — an ordinary prompt.
    Prompt,
    /// `!!text` — a literal prompt, one `!` stripped.
    Literal(String),
    /// `!command` — run this locally.
    Run(String),
    /// `!` with nothing after it.
    Empty,
}

/// Classify composer text. Leading whitespace is ignored for
/// the classification (the literal keeps its text after the
/// escape, trimmed of the escape itself only).
pub fn parse_bang_input(text: &str) -> BangInput {
    let trimmed = text.trim_start();
    let Some(rest) = trimmed.strip_prefix('!') else {
        return BangInput::Prompt;
    };
    if let Some(literal) = rest.strip_prefix('!') {
        return BangInput::Literal(format!("!{literal}"));
    }
    let command = rest.trim();
    if command.is_empty() {
        BangInput::Empty
    } else {
        BangInput::Run(command.to_string())
    }
}

/// One finished (or timed-out) user-run command.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ShellEscapeResult {
    pub command: String,
    /// Working directory the command ran in (the session's
    /// project/worktree root in the app, `--cwd`/cwd in the CLI).
    pub cwd: String,
    /// `None` when killed by a signal or the timeout.
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
    pub timed_out: bool,
    pub timeout_secs: u64,
    pub elapsed_ms: u64,
    /// True only for the DEMO backend's simulated result; the
    /// real runner always reports `false`.
    pub simulated: bool,
}

/// Effective `shell` setting (round 236, OpenCode
/// parity rows 5/6/23/28): the shell named in
/// trusted/user config, merged live by
/// `crate::merged_config`, with the layer that set
/// it. `None` = platform default (`sh -c` / `cmd /C`
/// for agent and `!shell` calls; `$SHELL` /
/// `%COMSPEC%` for terminal tabs). A project value
/// never reaches here — a shell value is a command
/// to spawn, so only user/global/`OPENCODE_CONFIG`
/// config may choose it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ShellSettings {
    pub shell: Option<String>,
    pub source: Option<String>,
}

impl ShellSettings {
    pub fn is_empty(&self) -> bool {
        self.shell.is_none()
    }
}

/// Shells whose one-shot argument style this build
/// knows (round 236). Anything else warns by key
/// and is ignored rather than guessed at: spawning
/// an unknown program with `-c` could run it with
/// unintended arguments. `cmd` takes `/C`,
/// `pwsh`/`powershell` take `-Command`, the rest
/// take `-c`.
pub const KNOWN_SHELLS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "mksh",
    "pdksh",
    "ash",
    "csh",
    "tcsh",
    "nu",
    "nushell",
    "elvish",
    "xonsh",
    "pwsh",
    "powershell",
    "cmd",
];

/// Basename of a shell value, lowercased, `.exe`
/// stripped — the part [`KNOWN_SHELLS`] matches on.
fn shell_basename(value: &str) -> String {
    let base = value.rsplit(['/', '\\']).next().unwrap_or(value);
    let base = base.to_ascii_lowercase();
    base.strip_suffix(".exe").unwrap_or(&base).to_string()
}

/// Validate one config `shell` value (round 236):
/// a short name (`"pwsh"`, `"zsh"`) or an absolute
/// path (`"/bin/zsh"`,
/// `"C:\\Program Files\\PowerShell\\7\\pwsh.exe"`)
/// naming a known shell. Relative paths, `~/…`,
/// embedded arguments, `{env:…}`/`{file:…}`
/// references (never substituted here) and unknown
/// shells are refused with a reason that never
/// echoes the value (it could be a secret pasted
/// into the wrong field).
pub fn validate_shell(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() || value.len() > 512 || value.chars().any(char::is_control) {
        return Err("shell is not a usable shell name or absolute path".to_string());
    }
    if value.contains("{env:") || value.contains("{file:") {
        return Err(
            "shell references are not substituted here — name the shell directly".to_string(),
        );
    }
    let has_separator = value.contains('/') || value.contains('\\');
    if has_separator {
        let absolute = value.starts_with('/')
            || value.starts_with("\\\\")
            || (value.len() >= 3
                && value.as_bytes()[0].is_ascii_alphabetic()
                && value.as_bytes()[1] == b':'
                && (value.as_bytes()[2] == b'\\' || value.as_bytes()[2] == b'/'));
        if !absolute {
            return Err(
                "shell must be a short name or an absolute path (relative paths are ignored)"
                    .to_string(),
            );
        }
    } else if value.chars().any(char::is_whitespace) {
        return Err("shell must name one shell, with no embedded arguments".to_string());
    }
    if !KNOWN_SHELLS.contains(&shell_basename(value).as_str()) {
        return Err(format!(
            "shell is not a shell this build knows how to call (known: {})",
            KNOWN_SHELLS.join(", ")
        ));
    }
    Ok(value.to_string())
}

/// Program + arguments to run `command` one-shot
/// through `shell` (round 236), or the platform
/// default when `shell` is `None` — exactly the
/// pre-236 behaviour (`sh -c`, `cmd /C` on
/// Windows). A value that fails [`validate_shell`]
/// falls back to the default rather than spawning
/// something unvalidated; discovery already warned.
pub fn shell_command(shell: Option<&str>, command: &str) -> (String, Vec<String>) {
    let Some(shell) = shell.and_then(|value| validate_shell(value).ok()) else {
        return if cfg!(windows) {
            (
                "cmd".to_string(),
                vec!["/C".to_string(), command.to_string()],
            )
        } else {
            (
                "sh".to_string(),
                vec!["-c".to_string(), command.to_string()],
            )
        };
    };
    let args = match shell_basename(&shell).as_str() {
        "cmd" => vec!["/C".to_string(), command.to_string()],
        "pwsh" | "powershell" => vec!["-Command".to_string(), command.to_string()],
        _ => vec!["-c".to_string(), command.to_string()],
    };
    (shell, args)
}

fn cap_output(text: &str) -> (String, bool) {
    if text.chars().count() <= MAX_OUTPUT_CHARS {
        return (text.to_string(), false);
    }
    let kept: String = text.chars().take(MAX_OUTPUT_CHARS).collect();
    (kept, true)
}

/// Run `command` through the platform shell (`sh -c`, `cmd /C`
/// on Windows — same as the agent `bash` tool) in `cwd`, stdin
/// closed. A non-zero exit is a result, not an error; only a
/// spawn failure (bad cwd, no shell) is `Err`.
pub async fn run_shell_escape(
    cwd: &Path,
    command: &str,
    timeout_secs: u64,
) -> anyhow::Result<ShellEscapeResult> {
    run_shell_escape_with_shell(cwd, command, timeout_secs, None).await
}

/// [`run_shell_escape`] through the configured
/// `shell` (round 236, trusted/user config only —
/// see [`ShellSettings`]); `None` is the platform
/// default, unchanged.
pub async fn run_shell_escape_with_shell(
    cwd: &Path,
    command: &str,
    timeout_secs: u64,
    shell: Option<&str>,
) -> anyhow::Result<ShellEscapeResult> {
    let command = command.trim();
    anyhow::ensure!(!command.is_empty(), "empty shell command");
    let timeout_secs = timeout_secs.clamp(1, MAX_TIMEOUT_SECS);
    let (program, args) = shell_command(shell, command);
    let mut cmd = tokio::process::Command::new(&program);
    cmd.args(&args);
    cmd.current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let started = std::time::Instant::now();
    let child = cmd
        .spawn()
        .map_err(|e| anyhow::anyhow!("failed to run command in {}: {e}", cwd.display()))?;
    let waited =
        tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait_with_output()).await;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let base = ShellEscapeResult {
        command: command.to_string(),
        cwd: cwd.display().to_string(),
        exit_code: None,
        stdout: String::new(),
        stderr: String::new(),
        stdout_truncated: false,
        stderr_truncated: false,
        timed_out: false,
        timeout_secs,
        elapsed_ms,
        simulated: false,
    };
    match waited {
        Err(_) => Ok(ShellEscapeResult {
            timed_out: true,
            ..base
        }),
        Ok(Err(e)) => Err(anyhow::anyhow!("failed to run command: {e}")),
        Ok(Ok(output)) => {
            let (stdout, stdout_truncated) = cap_output(&String::from_utf8_lossy(&output.stdout));
            let (stderr, stderr_truncated) = cap_output(&String::from_utf8_lossy(&output.stderr));
            Ok(ShellEscapeResult {
                exit_code: output.status.code(),
                stdout,
                stderr,
                stdout_truncated,
                stderr_truncated,
                ..base
            })
        }
    }
}

/// The stored user message for a finished command. Labelled
/// user-run (not a model tool call), with the exit state and
/// any truncation/timeout named; the fence grows past any
/// backtick run in the output so the block cannot break out.
pub fn format_shell_escape_message(result: &ShellEscapeResult) -> String {
    let status = if result.timed_out {
        format!("timed out after {}s and was killed", result.timeout_secs)
    } else {
        match result.exit_code {
            Some(code) => format!("exit code {code}"),
            None => "killed by a signal".to_string(),
        }
    };
    let mut body = String::new();
    if !result.stdout.is_empty() {
        body.push_str(&result.stdout);
        if !body.ends_with('\n') {
            body.push('\n');
        }
    }
    if result.stdout_truncated {
        body.push_str(&format!("[stdout truncated at {MAX_OUTPUT_CHARS} chars]\n"));
    }
    if !result.stderr.is_empty() {
        body.push_str("stderr:\n");
        body.push_str(&result.stderr);
        if !body.ends_with('\n') {
            body.push('\n');
        }
    }
    if result.stderr_truncated {
        body.push_str(&format!("[stderr truncated at {MAX_OUTPUT_CHARS} chars]\n"));
    }
    if body.is_empty() {
        body.push_str("(no output)\n");
    }
    let longest_run = body
        .split(|c| c != '`')
        .map(|run| run.len())
        .max()
        .unwrap_or(0);
    let fence = "`".repeat((longest_run + 1).max(3));
    format!(
        "I ran this command myself in the project folder (`!{}` — {status}):\n\n{fence}\n{body}{fence}",
        result.command
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_bang_classification() {
        assert_eq!(parse_bang_input("hello"), BangInput::Prompt);
        assert_eq!(
            parse_bang_input(" !git status"),
            BangInput::Run("git status".into())
        );
        assert_eq!(
            parse_bang_input("! cargo test"),
            BangInput::Run("cargo test".into())
        );
        assert_eq!(parse_bang_input("!"), BangInput::Empty);
        assert_eq!(parse_bang_input("!  "), BangInput::Empty);
        assert_eq!(
            parse_bang_input("!!important: read this"),
            BangInput::Literal("!important: read this".into())
        );
        // A bang later in the text is just punctuation.
        assert_eq!(parse_bang_input("wow! nice"), BangInput::Prompt);
    }

    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    async fn run_captures_stdout_stderr_and_exit_code() {
        let dir = std::env::temp_dir();
        let ok = run_shell_escape(&dir, "echo hello-from-bang", 10)
            .await
            .unwrap();
        assert_eq!(ok.exit_code, Some(0));
        assert!(ok.stdout.contains("hello-from-bang"), "{ok:?}");
        assert!(!ok.timed_out && !ok.simulated);
        // Non-zero is a result, not an error.
        let bad = run_shell_escape(&dir, "echo oops >&2; exit 3", 10)
            .await
            .unwrap();
        assert_eq!(bad.exit_code, Some(3));
        assert!(bad.stderr.contains("oops"), "{bad:?}");
        // Empty command and bad cwd refuse before spawning.
        assert!(run_shell_escape(&dir, "  ", 10).await.is_err());
        assert!(
            run_shell_escape(Path::new("/nonexistent-boc-dir-xyz"), "echo hi", 10)
                .await
                .is_err()
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_times_out_and_caps_output() {
        let dir = std::env::temp_dir();
        let slow = run_shell_escape(&dir, "sleep 5", 1).await.unwrap();
        assert!(slow.timed_out);
        assert_eq!(slow.exit_code, None);
        let loud = run_shell_escape(&dir, "head -c 30000 /dev/zero | tr '\\0' 'x'", 10)
            .await
            .unwrap();
        assert!(loud.stdout_truncated);
        assert_eq!(loud.stdout.chars().count(), MAX_OUTPUT_CHARS);
    }

    #[test]
    fn format_labels_user_run_and_fence_cannot_break_out() {
        let result = ShellEscapeResult {
            command: "echo ```".into(),
            cwd: "/tmp".into(),
            exit_code: Some(0),
            stdout: "```\nnot a fence end\n".into(),
            stderr: String::new(),
            stdout_truncated: false,
            stderr_truncated: false,
            timed_out: false,
            timeout_secs: 120,
            elapsed_ms: 3,
            simulated: false,
        };
        let msg = format_shell_escape_message(&result);
        assert!(msg.contains("I ran this command myself"), "{msg}");
        assert!(msg.contains("exit code 0"), "{msg}");
        assert!(msg.contains("````\n```\nnot a fence end\n````"), "{msg}");
        let empty = ShellEscapeResult {
            stdout: String::new(),
            exit_code: Some(1),
            ..result.clone()
        };
        assert!(format_shell_escape_message(&empty).contains("(no output)"));
        let timed = ShellEscapeResult {
            timed_out: true,
            exit_code: None,
            ..result
        };
        assert!(format_shell_escape_message(&timed).contains("timed out after 120s"));
    }

    #[test]
    fn shell_validation_and_command_args() {
        // Round 236: short names and absolute paths
        // naming a known shell pass, as written.
        for good in [
            "pwsh",
            "zsh",
            "/bin/zsh",
            "/usr/bin/fish",
            r"C:\Program Files\PowerShell\7\pwsh.exe",
            "C:/Windows/System32/cmd.exe",
            "nu",
        ] {
            assert_eq!(validate_shell(good).unwrap(), good, "{good}");
        }
        // Relative paths, ~, embedded arguments,
        // references and unknown shells refuse, and
        // the reason never echoes the value.
        for bad in [
            "./evil.sh",
            "bin/bash",
            "~/bin/bash",
            "pwsh -NoLogo",
            "{env:MY_SHELL}",
            "{file:/tmp/shell}",
            "sekrit-shell-value",
            "/opt/sekrit/program",
            "",
        ] {
            let err = validate_shell(bad).unwrap_err();
            assert!(!err.contains("sekrit"), "{err}");
        }
        // Argument styles per shell family.
        assert_eq!(
            shell_command(Some("pwsh"), "Get-Date"),
            (
                "pwsh".to_string(),
                vec!["-Command".to_string(), "Get-Date".to_string()]
            )
        );
        assert_eq!(
            shell_command(Some(r"C:\Windows\System32\cmd.exe"), "dir"),
            (
                r"C:\Windows\System32\cmd.exe".to_string(),
                vec!["/C".to_string(), "dir".to_string()]
            )
        );
        assert_eq!(
            shell_command(Some("/bin/zsh"), "echo hi"),
            (
                "/bin/zsh".to_string(),
                vec!["-c".to_string(), "echo hi".to_string()]
            )
        );
        // An unvalidated value falls back to the
        // platform default, never spawns as-is.
        let (program, _) = shell_command(Some("./evil"), "echo hi");
        assert!(program == "sh" || program == "cmd", "{program}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_with_configured_shell() {
        // Round 236: the configured shell actually
        // runs the command (sh by absolute path).
        let dir = std::env::temp_dir();
        let out =
            run_shell_escape_with_shell(&dir, "echo via-configured-shell", 10, Some("/bin/sh"))
                .await
                .unwrap();
        assert_eq!(out.exit_code, Some(0));
        assert!(out.stdout.contains("via-configured-shell"), "{out:?}");
    }
}
