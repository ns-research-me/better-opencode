//! Interactive terminal sessions over a PTY (portable-pty).
//!
//! A reader thread forwards PTY output chunks over a channel;
//! [`TerminalSession::read_available`] drains whatever has arrived
//! without blocking, and [`TerminalSession::read_timeout`] waits a
//! bounded time for output. All methods take `&self` (interior
//! mutability) so a session can be shared between UI and agent code.
//!
//! [`TerminalManager`] owns the terminal *tabs*: up to
//! [`MAX_TERMINAL_TABS`] independent PTYs, each with a stable id,
//! title, shell and cwd, addressed individually for write/resize/
//! close. Tabs are in-memory for the app run — closing the app kills
//! every shell (the UI says so); output history lives in the UI per
//! tab, not here. An exited tab stays listed (marked not alive)
//! until closed, so its last output remains readable.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};

pub const DEFAULT_COLS: u16 = 120;
pub const DEFAULT_ROWS: u16 = 32;

/// The user's default shell: `$SHELL` on Unix, `%COMSPEC%` on Windows,
/// with sane fallbacks.
pub fn default_shell() -> String {
    #[cfg(windows)]
    {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
    }
    #[cfg(not(windows))]
    {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())
    }
}

/// One PTY-backed process (usually an interactive shell).
pub struct TerminalSession {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    output: Mutex<Receiver<Vec<u8>>>,
}

impl TerminalSession {
    /// Spawn the default shell (or `shell` if given) in `cwd`.
    pub fn spawn_shell(
        shell: Option<&str>,
        cwd: impl AsRef<Path>,
        cols: u16,
        rows: u16,
    ) -> Result<Self> {
        let shell = shell.map(str::to_string).unwrap_or_else(default_shell);
        Self::spawn_command(&shell, &[], cwd, cols, rows)
    }

    /// Spawn the default shell in `cwd` at the default size.
    pub fn spawn_default(cwd: impl AsRef<Path>) -> Result<Self> {
        Self::spawn_shell(None, cwd, DEFAULT_COLS, DEFAULT_ROWS)
    }

    /// Spawn an arbitrary program attached to a fresh PTY in `cwd`.
    pub fn spawn_command(
        program: &str,
        args: &[&str],
        cwd: impl AsRef<Path>,
        cols: u16,
        rows: u16,
    ) -> Result<Self> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("opening PTY")?;

        let mut cmd = CommandBuilder::new(program);
        cmd.args(args);
        cmd.cwd(cwd.as_ref());
        cmd.env("TERM", "xterm-256color");
        let child = pair
            .slave
            .spawn_command(cmd)
            .with_context(|| format!("spawning {program} in PTY"))?;
        // Drop our slave handle so EOF propagates when the child exits.
        drop(pair.slave);

        let writer = pair.master.take_writer().context("taking PTY writer")?;
        let mut reader = pair
            .master
            .try_clone_reader()
            .context("cloning PTY reader")?;
        let (tx, output) = channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            child: Mutex::new(child),
            output: Mutex::new(output),
        })
    }

    /// Write raw input (keystrokes, a command line, …) to the PTY.
    pub fn write_input(&self, input: &str) -> Result<()> {
        let mut writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        writer
            .write_all(input.as_bytes())
            .context("writing to PTY")?;
        writer.flush().context("flushing PTY input")?;
        Ok(())
    }

    /// Drain all output received so far, without blocking.
    /// Lossy UTF-8: escape sequences pass through untouched.
    pub fn read_available(&self) -> String {
        let rx = self.output.lock().unwrap_or_else(|e| e.into_inner());
        let mut bytes = Vec::new();
        while let Ok(chunk) = rx.try_recv() {
            bytes.extend_from_slice(&chunk);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// Wait up to `timeout` for the first chunk of output, then drain
    /// everything else already queued. Returns "" on timeout.
    pub fn read_timeout(&self, timeout: Duration) -> String {
        let rx = self.output.lock().unwrap_or_else(|e| e.into_inner());
        let mut bytes = Vec::new();
        if let Ok(chunk) = rx.recv_timeout(timeout) {
            bytes.extend_from_slice(&chunk);
            while let Ok(chunk) = rx.try_recv() {
                bytes.extend_from_slice(&chunk);
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// Read until `needle` appears in the accumulated output or
    /// `timeout` elapses; returns everything read either way.
    /// (Primarily a convenience for tests and scripted sessions.)
    pub fn read_until(&self, needle: &str, timeout: Duration) -> String {
        let deadline = Instant::now() + timeout;
        let mut acc = String::new();
        loop {
            acc.push_str(&self.read_available());
            if acc.contains(needle) || Instant::now() >= deadline {
                return acc;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Resize the PTY (sends SIGWINCH on Unix).
    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let master = self.master.lock().unwrap_or_else(|e| e.into_inner());
        master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("resizing PTY")?;
        Ok(())
    }

    /// True while the child process is still running.
    pub fn is_alive(&self) -> bool {
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        matches!(child.try_wait(), Ok(None))
    }

    /// Kill the child process and wait for it to exit.
    pub fn kill(&self) -> Result<()> {
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        // Killing an already-exited child is fine.
        let _ = child.kill();
        let _ = child.wait();
        Ok(())
    }
}

impl std::fmt::Debug for TerminalSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalSession")
            .field("alive", &self.is_alive())
            .finish()
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let _ = self.kill();
    }
}

/// Most terminal tabs open at once. Each is a real shell process;
/// the cap keeps a runaway UI from forking unboundedly.
pub const MAX_TERMINAL_TABS: usize = 8;

/// Display state of one terminal tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalTabInfo {
    pub id: String,
    pub title: String,
    pub shell: String,
    pub cwd: String,
    pub alive: bool,
    pub cols: u16,
    pub rows: u16,
}

struct ManagedTab {
    info: TerminalTabInfo,
    session: Arc<TerminalSession>,
}

/// The set of open terminal tabs. Interior-mutable and shareable
/// (`Arc<TerminalManager>` in the shell); ids are monotonic for the
/// life of the manager and never reused, so a late output event for
/// a closed tab cannot land on a new tab.
pub struct TerminalManager {
    tabs: Mutex<Vec<ManagedTab>>,
    next_id: Mutex<u64>,
}

impl Default for TerminalManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalManager {
    pub fn new() -> Self {
        Self {
            tabs: Mutex::new(Vec::new()),
            next_id: Mutex::new(1),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<ManagedTab>> {
        self.tabs.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn register(
        &self,
        session: TerminalSession,
        shell: String,
        cwd: &Path,
        cols: u16,
        rows: u16,
        title: Option<&str>,
    ) -> Result<(TerminalTabInfo, Arc<TerminalSession>)> {
        let mut tabs = self.lock();
        if tabs.len() >= MAX_TERMINAL_TABS {
            // The just-spawned shell must not leak.
            let _ = session.kill();
            anyhow::bail!("terminal tab limit reached ({MAX_TERMINAL_TABS}) — close a tab first");
        }
        let number = {
            let mut next = self.next_id.lock().unwrap_or_else(|e| e.into_inner());
            let n = *next;
            *next += 1;
            n
        };
        let session = Arc::new(session);
        let info = TerminalTabInfo {
            id: format!("term-{number}"),
            title: title
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(|t| t.chars().take(40).collect())
                .unwrap_or_else(|| format!("Terminal {number}")),
            shell,
            cwd: cwd.to_string_lossy().into_owned(),
            alive: true,
            cols,
            rows,
        };
        tabs.push(ManagedTab {
            info: info.clone(),
            session: session.clone(),
        });
        Ok((info, session))
    }

    /// Open a new tab running the default shell (or `shell`) in
    /// `cwd`. Returns the tab info and the session handle (the shell
    /// pumps its output to the UI).
    pub fn spawn_shell(
        &self,
        shell: Option<&str>,
        cwd: impl AsRef<Path>,
        cols: u16,
        rows: u16,
        title: Option<&str>,
    ) -> Result<(TerminalTabInfo, Arc<TerminalSession>)> {
        // Check the cap before spawning so a refused tab starts no
        // process at all (register re-checks under the same lock
        // discipline for concurrent spawns).
        if self.lock().len() >= MAX_TERMINAL_TABS {
            anyhow::bail!("terminal tab limit reached ({MAX_TERMINAL_TABS}) — close a tab first");
        }
        let shell_name = shell.map(str::to_string).unwrap_or_else(default_shell);
        let session = TerminalSession::spawn_shell(Some(&shell_name), cwd.as_ref(), cols, rows)?;
        self.register(session, shell_name, cwd.as_ref(), cols, rows, title)
    }

    /// Open a new tab running an arbitrary program (tests, and a
    /// future "run this command in a tab").
    pub fn spawn_command(
        &self,
        program: &str,
        args: &[&str],
        cwd: impl AsRef<Path>,
        cols: u16,
        rows: u16,
        title: Option<&str>,
    ) -> Result<(TerminalTabInfo, Arc<TerminalSession>)> {
        if self.lock().len() >= MAX_TERMINAL_TABS {
            anyhow::bail!("terminal tab limit reached ({MAX_TERMINAL_TABS}) — close a tab first");
        }
        let session = TerminalSession::spawn_command(program, args, cwd.as_ref(), cols, rows)?;
        self.register(
            session,
            program.to_string(),
            cwd.as_ref(),
            cols,
            rows,
            title,
        )
    }

    /// All tabs in open order, with `alive` refreshed.
    pub fn list(&self) -> Vec<TerminalTabInfo> {
        let mut tabs = self.lock();
        for tab in tabs.iter_mut() {
            tab.info.alive = tab.session.is_alive();
        }
        tabs.iter().map(|t| t.info.clone()).collect()
    }

    pub fn get(&self, id: &str) -> Option<Arc<TerminalSession>> {
        self.lock()
            .iter()
            .find(|t| t.info.id == id)
            .map(|t| t.session.clone())
    }

    fn session_or_err(&self, id: &str) -> Result<Arc<TerminalSession>> {
        self.get(id)
            .ok_or_else(|| anyhow::anyhow!("no such terminal tab: {id}"))
    }

    pub fn write_input(&self, id: &str, data: &str) -> Result<()> {
        self.session_or_err(id)?.write_input(data)
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<()> {
        let session = self.session_or_err(id)?;
        session.resize(cols, rows)?;
        if let Some(tab) = self.lock().iter_mut().find(|t| t.info.id == id) {
            tab.info.cols = cols;
            tab.info.rows = rows;
        }
        Ok(())
    }

    /// Rename a tab (trimmed, capped at 40 chars, non-empty).
    pub fn rename(&self, id: &str, title: &str) -> Result<TerminalTabInfo> {
        let title: String = title.trim().chars().take(40).collect();
        if title.is_empty() {
            anyhow::bail!("terminal tab title must not be empty");
        }
        let mut tabs = self.lock();
        let tab = tabs
            .iter_mut()
            .find(|t| t.info.id == id)
            .ok_or_else(|| anyhow::anyhow!("no such terminal tab: {id}"))?;
        tab.info.title = title;
        tab.info.alive = tab.session.is_alive();
        Ok(tab.info.clone())
    }

    /// Close a tab: remove it and kill its shell. `false` when the
    /// id is unknown (already closed — closing twice is not an error
    /// the UI needs to surface).
    pub fn close(&self, id: &str) -> Result<bool> {
        let removed = {
            let mut tabs = self.lock();
            tabs.iter()
                .position(|t| t.info.id == id)
                .map(|pos| tabs.remove(pos))
        };
        match removed {
            Some(tab) => {
                tab.session.kill()?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Kill every tab (app shutdown).
    pub fn close_all(&self) {
        let tabs: Vec<ManagedTab> = std::mem::take(&mut *self.lock());
        for tab in tabs {
            let _ = tab.session.kill();
        }
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn spawn_printf_and_read_output() {
        let dir = std::env::temp_dir();
        let term = TerminalSession::spawn_command(
            "/bin/sh",
            &["-c", "printf 'hello-pty\\n'"],
            &dir,
            80,
            24,
        )
        .unwrap();
        let out = term.read_until("hello-pty", Duration::from_secs(10));
        assert!(out.contains("hello-pty"), "output was: {out:?}");
    }

    #[cfg(unix)]
    #[test]
    fn interactive_shell_echo_and_cwd() {
        let dir = std::env::temp_dir().join(format!("boc-term-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let term = TerminalSession::spawn_shell(Some("/bin/sh"), &dir, 80, 24).unwrap();
        assert!(term.is_alive());

        term.write_input("echo sum-$((1+2))\n").unwrap();
        let out = term.read_until("sum-3", Duration::from_secs(10));
        assert!(out.contains("sum-3"), "output was: {out:?}");

        term.resize(100, 40).unwrap();
        term.write_input("pwd\n").unwrap();
        let out = term.read_until(
            &dir.file_name().unwrap().to_string_lossy(),
            Duration::from_secs(10),
        );
        assert!(
            out.contains(&*dir.file_name().unwrap().to_string_lossy()),
            "pwd output was: {out:?}"
        );

        term.kill().unwrap();
        assert!(!term.is_alive());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn read_timeout_returns_empty_when_silent() {
        let term = TerminalSession::spawn_command(
            "/bin/sh",
            &["-c", "sleep 5"],
            std::env::temp_dir(),
            80,
            24,
        )
        .unwrap();
        // Let any startup noise drain, then expect silence.
        std::thread::sleep(Duration::from_millis(200));
        let _ = term.read_available();
        let started = Instant::now();
        let out = term.read_timeout(Duration::from_millis(300));
        assert_eq!(out, "");
        assert!(started.elapsed() >= Duration::from_millis(250));
        term.kill().unwrap();
    }

    #[test]
    fn default_shell_is_nonempty() {
        assert!(!default_shell().is_empty());
    }
    #[cfg(unix)]
    #[test]
    fn manager_tabs_are_independent() {
        let dir = std::env::temp_dir();
        let manager = TerminalManager::new();
        let (a, sess_a) = manager
            .spawn_shell(Some("/bin/sh"), &dir, 80, 24, None)
            .unwrap();
        let (b, sess_b) = manager
            .spawn_shell(Some("/bin/sh"), &dir, 80, 24, Some("tests"))
            .unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(b.title, "tests");
        assert_eq!(manager.len(), 2);

        // Input to one tab does not appear in the other.
        manager
            .write_input(&a.id, "echo only-in-a-$((2+2))\n")
            .unwrap();
        let out_a = sess_a.read_until("only-in-a-4", Duration::from_secs(10));
        assert!(out_a.contains("only-in-a-4"), "{out_a:?}");
        manager
            .write_input(&b.id, "echo only-in-b-$((3+3))\n")
            .unwrap();
        let out_b = sess_b.read_until("only-in-b-6", Duration::from_secs(10));
        assert!(out_b.contains("only-in-b-6"), "{out_b:?}");
        assert!(!out_b.contains("only-in-a"), "{out_b:?}");

        // Resize + rename are per-tab and reflected in list().
        manager.resize(&a.id, 100, 40).unwrap();
        let renamed = manager.rename(&a.id, "  build  ").unwrap();
        assert_eq!(renamed.title, "build");
        let listed = manager.list();
        assert_eq!(listed[0].cols, 100);
        assert!(listed.iter().all(|t| t.alive));
        assert!(manager.rename(&a.id, "   ").is_err());
        assert!(manager.write_input("term-999", "x").is_err());

        // Closing one leaves the other running; ids are not reused.
        assert!(manager.close(&a.id).unwrap());
        assert!(
            !manager.close(&a.id).unwrap(),
            "double close is false, not an error"
        );
        assert!(sess_b.is_alive());
        let (c, _) = manager
            .spawn_shell(Some("/bin/sh"), &dir, 80, 24, None)
            .unwrap();
        assert_ne!(c.id, a.id);
        manager.close_all();
        assert!(manager.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn manager_caps_tabs_and_keeps_exited_tabs_listed() {
        let dir = std::env::temp_dir();
        let manager = TerminalManager::new();
        // A tab whose program exits stays listed, marked not alive.
        let (done, sess) = manager
            .spawn_command("/bin/sh", &["-c", "printf 'bye\\n'"], &dir, 80, 24, None)
            .unwrap();
        let _ = sess.read_until("bye", Duration::from_secs(10));
        for _ in 0..50 {
            if !sess.is_alive() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let listed = manager.list();
        assert_eq!(listed.len(), 1);
        assert!(!listed[0].alive, "exited tab listed as not alive");
        assert!(manager.close(&done.id).unwrap());

        for _ in 0..MAX_TERMINAL_TABS {
            manager
                .spawn_command("/bin/sh", &["-c", "sleep 5"], &dir, 80, 24, None)
                .unwrap();
        }
        let err = manager
            .spawn_command("/bin/sh", &["-c", "sleep 5"], &dir, 80, 24, None)
            .unwrap_err();
        assert!(err.to_string().contains("tab limit"), "{err}");
        manager.close_all();
    }
}
