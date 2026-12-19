//! Round 372: `boc tui` — the full terminal UI (parity row 36).
//!
//! A familiar coding-agent TUI layout (sessions sidebar,
//! transcript, composer, status bar) in the approved near-black
//! theme, with this app's own name and look. The state machine,
//! key handling and frame renderer are pure and headless-tested;
//! the runner owns the terminal (raw mode + alternate screen via
//! crossterm, restored on quit, error and panic) and the turn
//! process.
//!
//! A turn is NOT reimplemented here: submitting spawns this same
//! binary as `boc chat --json --session <id> …` with
//! `BOC_TUI_BRIDGE=1`, so providers, merged config, agents,
//! permissions, MCP, custom tools, compaction and the
//! Experiential Labs guards are exactly the one-shot CLI's. The
//! bridge only changes how a human is reached: the `question`
//! tool is registered (stdin is a pipe, not a terminal) and
//! permission/question prompts travel as JSONL request lines on
//! stdout, answered by one line each on the child's stdin — the
//! same `y`/`a`/`n` and number-or-custom answers the CLI prompt
//! already parses. Sessions/transcript are read and created
//! through core's [`SessionStore`], the same database the desktop
//! shell and CLI share.
//!
//! Round 378 adds the prompt queue: submitting while a turn runs
//! queues the prompt (cap 10, in-memory only), bound to the
//! session, mode, agent and model captured at queue time, and a
//! clean finish drains it FIFO through the same turn child. A
//! stopped/failed turn holds the queue (`/queue send-next`
//! resumes explicitly) instead of auto-running the next prompt
//! after the user said stop or into the same failure.
//!
//! Round 380 adds `@` autocomplete in the composer: typing `@`
//! at a mention position (the same positions core's mention
//! parser accepts — start, whitespace or opening punctuation,
//! never inside an email or `@@`) opens a menu of invocable
//! subagents first (the desktop `@` menu order), then project
//! files from core's `list_project_files_with_watcher` (sorted,
//! gitignore/`watcher.ignore`/build-dir aware, symlinks never
//! listed, capped at 2000, refreshed at startup and after each
//! turn). Picking only inserts the `@name`/`@path` text (quoted
//! when the path needs it, or shares an agent's name) — the
//! turn itself expands mentions exactly as `boc chat` does.
//! Nothing is read, run or sent by the menu.
//!
//! Round 391 adds the image/file attach picker (Ctrl+F or
//! `/attach`): the same project-file snapshot, filterable,
//! Enter toggles a file into the pending attachments for the
//! next prompt (cap 16, the `chat --file` cap). Pending
//! attachments are captured into the submitted/queued request
//! exactly like mode/agent/model and ride to the turn child as
//! `--file=<path>`, so core's attach validation (turn-root
//! confinement, text caps, image sniffing/limits, refusal
//! before storage or contact) is the one-shot CLI's — the
//! picker itself reads nothing. The picker refuses when the
//! open session is bound to a different folder than the launch
//! folder the snapshot lists, so a launch-relative path can
//! never attach a same-named file from the session's folder.
//!
//! Round 392 adds the MCP resource picker (Ctrl+R or
//! `/resources`): MCP resources are deliberately NOT in
//! the `@` menu, because listing them means connecting
//! to (and for stdio, spawning) every enabled server —
//! that must never happen on startup or on typing `@`.
//! The picker is the explicit ask: only then does the
//! runner spawn `boc mcp resources --json --timeout 15`
//! (list calls only, disabled/policy/problem servers
//! skipped uncontacted, nothing read), and Enter inserts
//! the `@server:uri` text into the composer, sending
//! nothing — the turn fetches it exactly like a typed
//! mention, live-list validated. Rows whose URI cannot
//! round-trip through the mention parser are named not
//! attachable and refuse insertion.
//!
//! Honest limits: one turn at a time (queued prompts wait),
//! cancelling a turn stops the turn process (the stored
//! transcript is whatever the turn had already persisted),
//! MCP resources are not in the `@` menu (the explicit
//! Ctrl+R picker above is the listing path; typed
//! `@server:uri` mentions still work in the turn), the attach picker lists
//! only the launch folder's snapshot (no typed/outside paths,
//! no clipboard-image paste),
//! no per-hunk diff accept in the diff view (read-only; use
//! `boc diff apply`), mouse support is wheel-scroll only, and
//! the model/agent pickers are lists, not fuzzy palettes.

use boc_core::agents::{discover_agents, effective_agents, AgentKind};
use boc_core::mentions::{list_project_files_with_watcher, parse_resource_mentions};
use boc_core::paths::canonical_sessions_db_path;
use boc_core::provider::{models_for, resolved_providers};
use boc_core::sessions::SessionStore;
use boc_core::tools::WatcherSettings;
use boc_core::types::{Message, Role};
use boc_core::MAX_ATTACHED_FILES;
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};

/// Environment flag the TUI sets on its `boc chat --json` child.
/// Read in `main.rs` (`question_available` + quiet prompts).
pub const TUI_BRIDGE_ENV: &str = "BOC_TUI_BRIDGE";

pub const TUI_USAGE: &str =
    "usage: boc tui [--session <id>] [--model <provider/model>] [--agent <name>] [--plan]";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TuiArgs {
    pub session: Option<String>,
    pub model: Option<String>,
    pub agent: Option<String>,
    pub plan: bool,
}

/// Strict parse, like every other command: unknown flags,
/// duplicates and flag-as-value are refused by name before the
/// terminal is touched.
pub fn parse_tui_args(args: &[String]) -> anyhow::Result<TuiArgs> {
    let mut out = TuiArgs::default();
    let mut i = 1; // args[0] == "tui"
    while i < args.len() {
        let arg = &args[i];
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let mut take_value = |slot: &mut Option<String>, name: &str| -> anyhow::Result<()> {
            if slot.is_some() {
                anyhow::bail!("{name} given twice — {TUI_USAGE}");
            }
            let value = match &inline {
                Some(v) if !v.is_empty() => v.clone(),
                Some(_) => anyhow::bail!("{name} needs a value — {TUI_USAGE}"),
                None => {
                    i += 1;
                    match args.get(i) {
                        Some(v) if !v.starts_with("--") => v.clone(),
                        _ => anyhow::bail!("{name} needs a value — {TUI_USAGE}"),
                    }
                }
            };
            *slot = Some(value);
            Ok(())
        };
        match flag.as_str() {
            "--session" => take_value(&mut out.session, "--session")?,
            "--model" => take_value(&mut out.model, "--model")?,
            "--agent" => take_value(&mut out.agent, "--agent")?,
            "--plan" => {
                if inline.is_some() {
                    anyhow::bail!("--plan takes no value — {TUI_USAGE}");
                }
                if out.plan {
                    anyhow::bail!("--plan given twice — {TUI_USAGE}");
                }
                out.plan = true;
            }
            other => anyhow::bail!("unknown flag {other:?} for boc tui — {TUI_USAGE}"),
        }
        i += 1;
    }
    Ok(out)
}

/// The non-TTY refusal, named before anything is opened or
/// created: a piped `boc tui` must never spray escape codes into
/// a file or block on a terminal that is not there.
pub fn non_tty_refusal(stdin_tty: bool, stdout_tty: bool) -> Option<String> {
    if stdin_tty && stdout_tty {
        return None;
    }
    let which = match (stdin_tty, stdout_tty) {
        (false, false) => "stdin and stdout are not terminals",
        (false, true) => "stdin is not a terminal",
        (true, false) => "stdout is not a terminal",
        (true, true) => unreachable!(),
    };
    Some(format!(
        "boc tui needs an interactive terminal ({which}) — \
         use `boc chat` for scripted turns, or run `boc tui` in a terminal"
    ))
}

// ---------------------------------------------------------------------
// State
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Build,
    Plan,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Build => "Build",
            Mode::Plan => "Plan",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub id: String,
    pub title: String,
    pub message_count: i64,
    pub pinned: bool,
    pub project_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    User,
    Assistant,
    Tool,
    Error,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: EntryKind,
    pub text: String,
}

impl Entry {
    fn label(&self) -> &'static str {
        match self.kind {
            EntryKind::User => "you",
            EntryKind::Assistant => "boc",
            EntryKind::Tool => "tool",
            EntryKind::Error => "error",
            EntryKind::Note => "·",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub header: String,
    pub question: String,
    pub options: Vec<(String, String)>,
    pub multiple: bool,
    pub custom: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overlay {
    Help,
    Status,
    Diff {
        scroll: usize,
    },
    Models {
        filter: String,
        selected: usize,
    },
    Agents {
        selected: usize,
    },
    /// Round 391 attach picker: type to filter the
    /// project-file snapshot, Enter toggles the selected
    /// file in the pending attachments and stays open for
    /// more, Esc closes.
    Attach {
        filter: String,
        selected: usize,
    },
    /// Round 392 MCP resource picker: opened only by the
    /// explicit Ctrl+R / `/resources` ask, which is what
    /// connects enabled servers to list (never startup,
    /// never `@` typing). Enter inserts `@server:uri`
    /// text and closes; Esc closes.
    Resources {
        filter: String,
        selected: usize,
    },
    Queue,
    Permission {
        tool: String,
        arguments: String,
    },
    Question {
        questions: Vec<Question>,
        index: usize,
        input: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Chat,
    Sessions,
}

/// Round 378: queued prompts are capped like the desktop queue
/// (round 91) — a runaway paste-and-Enter loop cannot line up
/// unbounded billed turns behind the running one.
pub const MAX_QUEUED_PROMPTS: usize = 10;

/// Round 380: `@` autocomplete menu caps, mirroring the
/// desktop `@` menu (agents first, then files).
pub const MAX_MENTION_AGENTS: usize = 4;
pub const MAX_MENTION_FILES: usize = 8;
/// Project-file snapshot cap for the menu, the same 2000 the
/// desktop shell lists for its `@` autocomplete.
pub const MAX_PROJECT_FILES: usize = 2000;

/// One `@` menu row: an invocable subagent or a project file.
/// Picking inserts text only; the turn expands it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MentionItem {
    Agent { name: String, description: String },
    File { path: String },
}

/// Round 392: picker rows across all servers are capped
/// (core already caps each server's list); the note names
/// any truncation instead of silently dropping rows.
pub const MAX_RESOURCE_ROWS: usize = 500;

/// One MCP resource/template row from the explicit
/// `boc mcp resources` listing. Server-supplied text,
/// cleaned for display; `attachable` is re-verified here
/// against core's mention parser, never trusted from
/// the listing alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceItem {
    pub server: String,
    pub uri: String,
    pub name: String,
    pub description: String,
    pub template: bool,
    pub attachable: bool,
}

/// The open `@` menu: the byte offset of the `@`, the query
/// typed after it up to the cursor, and the selected row.
/// Items are recomputed from the query, never stored stale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionMenu {
    pub start: usize,
    pub query: String,
    pub selected: usize,
}

/// One turn request, immediate or queued. The session, mode,
/// agent and model are captured when the prompt is submitted or
/// queued: changing Tab/agent/model while a turn runs affects
/// only prompts queued after the change, never one already
/// waiting — a prompt queued in Plan (read-only) must not drain
/// in Build because the toggle moved meanwhile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedPrompt {
    pub prompt: String,
    pub session_id: Option<String>,
    pub mode: Mode,
    pub agent: String,
    pub model: Option<(String, String)>,
    /// Round 391: pending `--file` attachments captured at
    /// submit/queue time, bound to the same session as the
    /// prompt — a queued prompt drains with its files even
    /// if the picker was used for a later prompt meanwhile.
    pub attachments: Vec<String>,
    /// True once popped from the queue (drain or send-next), so
    /// a spawn failure requeues it instead of dropping it.
    pub from_queue: bool,
}

/// What the runner must do after a key: the pure state machine
/// never touches the terminal, disk or a process itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    None,
    Quit,
    Submit(QueuedPrompt),
    NewSession,
    OpenSession(String),
    LoadDiff,
    /// Round 392: the user explicitly asked for the MCP
    /// resource listing — the runner spawns
    /// `boc mcp resources --json --timeout 15`.
    LoadResources,
    Answer(String),
    CancelTurn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    AltEnter,
    Tab,
    BackTab,
    Esc,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Ctrl(char),
    F(u8),
}

pub struct App {
    pub cwd_label: String,
    pub sessions: Vec<SessionRow>,
    pub session_cursor: usize,
    pub current_session: Option<String>,
    pub current_title: String,
    pub entries: Vec<Entry>,
    /// Index of the assistant entry currently streaming, if any.
    pub streaming: Option<usize>,
    pub composer: String,
    /// Cursor as a byte index into `composer` (char-boundary safe).
    pub cursor: usize,
    pub history: Vec<String>,
    pub history_pos: Option<usize>,
    pub mode: Mode,
    /// `"default"` = pass no `--agent` (config `default_agent`
    /// governs, exactly like `boc chat` without the flag).
    pub agent: String,
    pub agents: Vec<String>,
    /// `(provider, model)`; `None` until a default or a pick.
    pub model: Option<(String, String)>,
    pub models: Vec<(String, String)>,
    pub focus: Focus,
    pub overlay: Option<Overlay>,
    /// Round 380 `@` autocomplete: the project-file snapshot
    /// (runner-loaded, refreshed after each turn) and the
    /// invocable subagents (`@name` rows, agents first).
    pub project_files: Vec<String>,
    pub mention_agents: Vec<(String, String)>,
    pub mention: Option<MentionMenu>,
    /// An Esc-dismissed menu stays closed for that exact
    /// token (start + whole token text, so moving the cursor
    /// inside it does not reopen); editing the token
    /// reopens it, like the desktop menu.
    pub mention_dismissed: Option<(usize, String)>,
    /// Round 391: files staged for the next prompt (picker /
    /// `/attach`), in pick order, cap [`MAX_ATTACHED_FILES`].
    /// Captured into the request on submit/queue and cleared;
    /// switching sessions drops them (named in the status),
    /// because they are launch-folder-relative paths.
    pub attachments: Vec<String>,
    /// Canonical launch folder (runner-set; empty in pure
    /// tests until set) and the open session's bound folder,
    /// for the attach-picker root guard.
    pub launch_dir: String,
    pub current_project: Option<String>,
    /// Round 392: rows from the last explicit MCP
    /// resource listing, its summary note (skipped /
    /// failed servers named), and whether a listing the
    /// user asked for is still running. Empty until the
    /// first Ctrl+R — nothing connects before that.
    pub resources: Vec<ResourceItem>,
    pub resources_note: String,
    pub resources_loading: bool,
    pub running: bool,
    /// Round 378 prompt queue (FIFO, in-memory only — quitting
    /// drops it, like prompt history).
    pub queue: Vec<QueuedPrompt>,
    /// A stopped/failed turn (or a head queued for another
    /// session) holds the queue: nothing auto-sends until
    /// `/queue send-next` resumes it explicitly.
    pub queue_held: bool,
    pub status: String,
    /// Transcript lines scrolled up from the bottom.
    pub scroll_up: usize,
    pub diff_text: String,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

impl App {
    pub fn new(cwd_label: String) -> Self {
        App {
            cwd_label,
            sessions: Vec::new(),
            session_cursor: 0,
            current_session: None,
            current_title: "New session".to_string(),
            entries: Vec::new(),
            streaming: None,
            composer: String::new(),
            cursor: 0,
            history: Vec::new(),
            history_pos: None,
            mode: Mode::Build,
            agent: "default".to_string(),
            agents: vec![
                "default".to_string(),
                "build".to_string(),
                "plan".to_string(),
            ],
            model: None,
            models: Vec::new(),
            focus: Focus::Chat,
            overlay: None,
            project_files: Vec::new(),
            mention_agents: Vec::new(),
            mention: None,
            mention_dismissed: None,
            attachments: Vec::new(),
            launch_dir: String::new(),
            current_project: None,
            resources: Vec::new(),
            resources_note: String::new(),
            resources_loading: false,
            running: false,
            queue: Vec::new(),
            queue_held: false,
            status: "Enter sends · Tab Build/Plan · F1 help".to_string(),
            scroll_up: 0,
            diff_text: String::new(),
            prompt_tokens: 0,
            completion_tokens: 0,
        }
    }

    pub fn model_label(&self) -> String {
        match &self.model {
            Some((provider, model)) => format!("{provider}/{model}"),
            None => "no model (Ctrl+O)".to_string(),
        }
    }

    fn note(&mut self, text: impl Into<String>) {
        self.entries.push(Entry {
            kind: EntryKind::Note,
            text: text.into(),
        });
        self.scroll_up = 0;
    }

    // -- composer editing -------------------------------------------
    fn insert_text(&mut self, text: &str) {
        let clean: String = text.chars().filter(|c| *c != '\r').collect();
        self.composer.insert_str(self.cursor, &clean);
        self.cursor += clean.len();
        self.history_pos = None;
        self.refresh_mention();
    }

    fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let prev = prev_boundary(&self.composer, self.cursor);
        self.composer.drain(prev..self.cursor);
        self.cursor = prev;
        self.refresh_mention();
    }

    fn delete(&mut self) {
        if self.cursor < self.composer.len() {
            let next = next_boundary(&self.composer, self.cursor);
            self.composer.drain(self.cursor..next);
            self.refresh_mention();
        }
    }

    fn word_left(&mut self) {
        let mut i = self.cursor;
        while i > 0 {
            let p = prev_boundary(&self.composer, i);
            if !self.composer[p..i].chars().all(char::is_whitespace) {
                break;
            }
            i = p;
        }
        while i > 0 {
            let p = prev_boundary(&self.composer, i);
            if self.composer[p..i].chars().all(char::is_whitespace) {
                break;
            }
            i = p;
        }
        self.cursor = i;
    }

    // -- `@` autocomplete (round 380) -------------------------------
    /// Replace the project-file snapshot. Paths that cannot be
    /// represented as a mention token (control characters or a
    /// quote — the quoted form has no escaping), or that are
    /// not plain project-relative paths, never reach the menu:
    /// discovery is not access control, but a menu row must
    /// insert exactly the file it names.
    pub fn set_project_files(&mut self, files: Vec<String>) {
        self.project_files = files
            .into_iter()
            .filter(|path| {
                !path.is_empty()
                    && !path.starts_with('/')
                    && !path.starts_with('\\')
                    && !path
                        .split(['/', '\\'])
                        .any(|part| part == ".." || part.is_empty())
                    && !path.chars().any(|c| c.is_control() || c == '"')
            })
            .take(MAX_PROJECT_FILES)
            .collect();
        self.refresh_mention();
    }

    /// The `@token` at the cursor, as `(start, query, end)`:
    /// `start` is the `@`, `query` the path characters typed
    /// after it up to the cursor, `end` past any path
    /// characters after the cursor (picking replaces the
    /// whole token, never leaving a suffix behind). Mirrors
    /// core's mention parser: `@` only counts at the start or
    /// after whitespace/opening punctuation, so an email or
    /// `@@` opens nothing, and a quoted `@"…"` is typed by
    /// hand (no menu inside quotes, like the desktop).
    fn mention_token_at_cursor(&self) -> Option<(usize, String, usize)> {
        let upto = &self.composer[..self.cursor];
        let at = upto.rfind('@')?;
        let query = &upto[at + 1..];
        if !query.chars().all(is_mention_path_char) {
            return None;
        }
        let prev_ok = at == 0
            || self.composer[..at].chars().last().is_some_and(|c| {
                c.is_whitespace() || matches!(c, '(' | '[' | '{' | '"' | '\'' | '`' | '<')
            });
        if !prev_ok {
            return None;
        }
        let mut end = self.cursor;
        for (offset, c) in self.composer[self.cursor..].char_indices() {
            if !is_mention_path_char(c) {
                break;
            }
            end = self.cursor + offset + c.len_utf8();
        }
        Some((at, query.to_string(), end))
    }

    /// Menu rows for a query, desktop order and ranking:
    /// invocable agents first (name contains the query,
    /// prefix matches first, then name; cap 4), then project
    /// files (path contains the query; basename-prefix, then
    /// path-prefix, then substring; shorter, then lexical;
    /// cap 8). Case-insensitive throughout.
    pub fn mention_items(&self, query: &str) -> Vec<MentionItem> {
        let q = query.to_lowercase();
        let mut agents: Vec<&(String, String)> = self
            .mention_agents
            .iter()
            .filter(|(name, _)| q.is_empty() || name.to_lowercase().contains(&q))
            .collect();
        agents.sort_by(|a, b| {
            let rank = |name: &String| {
                if name.to_lowercase().starts_with(&q) {
                    0
                } else {
                    1
                }
            };
            rank(&a.0).cmp(&rank(&b.0)).then_with(|| a.0.cmp(&b.0))
        });
        let mut items: Vec<MentionItem> = agents
            .into_iter()
            .take(MAX_MENTION_AGENTS)
            .map(|(name, description)| MentionItem::Agent {
                name: name.clone(),
                description: description.clone(),
            })
            .collect();
        let mut files: Vec<&String> = self
            .project_files
            .iter()
            .filter(|path| q.is_empty() || path.to_lowercase().contains(&q))
            .collect();
        files.sort_by(|a, b| {
            let rank = |path: &String| {
                let lower = path.to_lowercase();
                let base = lower.rsplit('/').next().unwrap_or(&lower);
                if base.starts_with(&q) {
                    0
                } else if lower.starts_with(&q) {
                    1
                } else {
                    2
                }
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.chars().count().cmp(&b.chars().count()))
                .then_with(|| a.cmp(b))
        });
        items.extend(
            files
                .into_iter()
                .take(MAX_MENTION_FILES)
                .map(|path| MentionItem::File { path: path.clone() }),
        );
        items
    }

    /// Re-derive the menu from the composer/cursor after any
    /// edit or cursor move. A changed query resets the
    /// selection; the same token keeps it (arrow navigation
    /// does not call this). An Esc-dismissed token stays
    /// closed until its query changes.
    fn refresh_mention(&mut self) {
        if self.focus != Focus::Chat {
            self.mention = None;
            return;
        }
        let Some((start, query, end)) = self.mention_token_at_cursor() else {
            self.mention = None;
            self.mention_dismissed = None;
            return;
        };
        if self.mention_dismissed.as_ref()
            == Some(&(start, self.composer[start + 1..end].to_string()))
        {
            self.mention = None;
            return;
        }
        self.mention_dismissed = None;
        let selected = match &self.mention {
            Some(menu) if menu.start == start && menu.query == query => menu.selected,
            _ => 0,
        };
        self.mention = Some(MentionMenu {
            start,
            query,
            selected,
        });
    }

    /// Close the menu for the current token (Esc). The
    /// composer text is untouched and nothing is sent; a
    /// running turn is NOT stopped by this Esc.
    fn dismiss_mention(&mut self) {
        if let Some(menu) = self.mention.take() {
            self.mention_dismissed = Some(match self.mention_token_at_cursor() {
                Some((start, _query, end)) => (start, self.composer[start + 1..end].to_string()),
                None => (menu.start, menu.query),
            });
        }
    }

    /// Insert the selected row, replacing the whole token,
    /// plus a trailing space. Files that need it use the
    /// quoted form: any character outside the bare path set
    /// (spaces included), a trailing sentence punctuation the
    /// parser would strip, or a name an agent also answers
    /// to (quoted is always a file, never an invocation —
    /// the round-220 escape hatch). Returns false when the
    /// menu has no row to pick.
    fn pick_mention(&mut self) -> bool {
        let Some(menu) = self.mention.clone() else {
            return false;
        };
        let items = self.mention_items(&menu.query);
        let Some(item) = items.get(menu.selected) else {
            return false;
        };
        let Some((start, _query, end)) = self.mention_token_at_cursor() else {
            self.mention = None;
            return false;
        };
        let inserted = match item {
            MentionItem::Agent { name, .. } => format!("@{name} "),
            MentionItem::File { path } => {
                let agent_named = self
                    .mention_agents
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case(path));
                let bare_ok = !agent_named
                    && path.chars().all(is_mention_path_char)
                    && !path.ends_with(['.', ',', ';', ':', '!', '?']);
                if bare_ok {
                    format!("@{path} ")
                } else {
                    format!("@\"{path}\" ")
                }
            }
        };
        self.composer.replace_range(start..end, &inserted);
        self.cursor = start + inserted.len();
        self.history_pos = None;
        self.mention = None;
        self.mention_dismissed = None;
        true
    }

    // -- attach picker (round 391) --------------------------------
    /// Picker rows for a filter: the project-file snapshot in
    /// the `@` menu's file ranking (basename-prefix, then
    /// path-prefix, then substring; shorter, then lexical),
    /// uncapped — the overlay windows them.
    pub fn attach_items(&self, filter: &str) -> Vec<String> {
        let q = filter.to_lowercase();
        let mut files: Vec<&String> = self
            .project_files
            .iter()
            .filter(|path| q.is_empty() || path.to_lowercase().contains(&q))
            .collect();
        files.sort_by(|a, b| {
            let rank = |path: &String| {
                let lower = path.to_lowercase();
                let base = lower.rsplit('/').next().unwrap_or(&lower);
                if base.starts_with(&q) {
                    0
                } else if lower.starts_with(&q) {
                    1
                } else {
                    2
                }
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.chars().count().cmp(&b.chars().count()))
                .then_with(|| a.cmp(b))
        });
        files.into_iter().cloned().collect()
    }

    /// The picker lists launch-folder-relative paths, and the
    /// turn child resolves `--file` against the session's
    /// bound folder when it has one. Those roots must be the
    /// same folder (or the session unbound/new, when the turn
    /// root is the launch folder), or a picked path could
    /// attach a same-named file from another folder.
    fn attach_root_ok(&self) -> bool {
        match &self.current_project {
            None => true,
            Some(bound) => *bound == self.launch_dir,
        }
    }

    fn open_attach_picker(&mut self) {
        if !self.attach_root_ok() {
            self.status = "attach picker lists this launch folder, but the open session is bound to another folder — nothing attached; reopen the TUI there, or type an @path mention".to_string();
            return;
        }
        self.dismiss_mention();
        self.focus = Focus::Chat;
        self.overlay = Some(Overlay::Attach {
            filter: String::new(),
            selected: 0,
        });
    }

    /// Toggle one picked file in the pending attachments.
    /// Nothing is read here: the turn child's `--file`
    /// validation (confinement, caps, image sniffing) is
    /// authoritative and refuses before storage/contact.
    fn toggle_attach(&mut self, path: &str) {
        if let Some(pos) = self.attachments.iter().position(|a| a == path) {
            self.attachments.remove(pos);
            self.status = format!(
                "detached {path} ({}/{MAX_ATTACHED_FILES} attached)",
                self.attachments.len()
            );
        } else if self.attachments.len() >= MAX_ATTACHED_FILES {
            self.status = format!(
                "attachment cap reached ({MAX_ATTACHED_FILES}) — detach one first; {path} not attached"
            );
        } else {
            self.attachments.push(path.to_string());
            self.status = format!(
                "attached {path} ({}/{MAX_ATTACHED_FILES}) — Enter toggles more, Esc done; sends with your next prompt",
                self.attachments.len()
            );
        }
    }

    fn attach_summary(&self) -> String {
        if self.attachments.is_empty() {
            "nothing attached — Ctrl+F or /attach picks project files for your next prompt"
                .to_string()
        } else {
            format!(
                "attached ({}/{MAX_ATTACHED_FILES}): {} — /attach remove <n> · /attach clear",
                self.attachments.len(),
                self.attachments.join(", ")
            )
        }
    }

    /// `/attach [status|report|clear|remove <n>]`, bare opens
    /// the picker — the desktop slash shape. Acts immediately
    /// mid-turn (unlike the desktop picker): TUI queue entries
    /// capture attachments, so staging mid-turn binds to the
    /// next queued prompt, never the running turn. Unknown
    /// verbs and bad indexes refuse with the composer kept
    /// and the typed words not echoed.
    fn attach_command(&mut self, prompt: &str) -> Action {
        const USAGE: &str =
            "usage: /attach [status|clear|remove <n>] — bare /attach opens the picker; nothing changed";
        let words: Vec<&str> = prompt.split_whitespace().collect();
        match words[1..] {
            [] => {
                if !self.attach_root_ok() {
                    // Keep the typed command; the refusal names why.
                    self.open_attach_picker();
                    return Action::None;
                }
                self.clear_composer();
                self.open_attach_picker();
                Action::None
            }
            ["status"] | ["report"] => {
                self.clear_composer();
                self.status = truncate(&self.attach_summary(), 160);
                Action::None
            }
            ["clear"] => {
                let count = self.attachments.len();
                self.attachments.clear();
                self.clear_composer();
                self.status = if count == 0 {
                    "nothing was attached".to_string()
                } else {
                    format!("attachments cleared ({count} dropped; nothing was sent)")
                };
                Action::None
            }
            ["remove", n] => {
                let index = n
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=self.attachments.len()).contains(n))
                    .map(|n| n - 1);
                match index {
                    Some(i) => {
                        let removed = self.attachments.remove(i);
                        self.clear_composer();
                        self.status = format!(
                            "detached {removed} ({}/{MAX_ATTACHED_FILES} attached)",
                            self.attachments.len()
                        );
                        Action::None
                    }
                    None => {
                        self.status = format!(
                            "no attachment there — {} attached; your text stays",
                            self.attachments.len()
                        );
                        Action::None
                    }
                }
            }
            _ => {
                self.status = USAGE.to_string();
                Action::None
            }
        }
    }

    // -- MCP resource picker (round 392) ---------------------------
    /// The explicit ask. Opens the picker and, unless a
    /// listing is already running, asks the runner to
    /// spawn `boc mcp resources` — the only moment
    /// enabled servers are connected/spawned to list.
    /// Mid-turn is fine: inserting binds to the composer
    /// (the next queued prompt), never the running turn.
    fn open_resource_picker(&mut self) -> Action {
        self.mention = None;
        self.overlay = Some(Overlay::Resources {
            filter: String::new(),
            selected: 0,
        });
        if self.resources_loading {
            self.status =
                "MCP resource listing already running — Esc closes, it keeps loading".to_string();
            return Action::None;
        }
        self.resources_loading = true;
        self.status =
            "listing MCP resources — connecting enabled servers because you asked (list only, nothing read)…"
                .to_string();
        Action::LoadResources
    }

    /// Picker rows for a filter: server, name, URI or
    /// description contains it (case-insensitive), in
    /// listing order (server by server).
    pub fn resource_items(&self, filter: &str) -> Vec<ResourceItem> {
        let needle = filter.to_lowercase();
        self.resources
            .iter()
            .filter(|item| {
                needle.is_empty()
                    || item.server.to_lowercase().contains(&needle)
                    || item.name.to_lowercase().contains(&needle)
                    || item.uri.to_lowercase().contains(&needle)
                    || item.description.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect()
    }

    /// Apply one `boc mcp resources --json` listing.
    /// Pure and defensive: unknown shapes become a named
    /// note, server text is cleaned for display, rows
    /// cap at [`MAX_RESOURCE_ROWS`] with truncation
    /// named, and attachability is re-verified against
    /// core's mention parser. Skipped/failed servers are
    /// named in the note, never hidden.
    pub fn apply_resources_json(&mut self, text: &str) {
        self.resources_loading = false;
        let clean = |raw: &str, max: usize| -> String {
            let cleaned: String = raw
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            truncate(cleaned.trim(), max)
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            self.resources_note =
                "resource listing failed: unreadable output from `boc mcp resources` — nothing was read; Ctrl+R retries"
                    .to_string();
            self.status = truncate(&self.resources_note, 160);
            return;
        };
        let mut rows: Vec<ResourceItem> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let mut truncated = false;
        let servers = value
            .get("servers")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        if servers.is_empty() {
            notes.push("no MCP servers installed — `boc mcp` lists the catalog".to_string());
        }
        for server in &servers {
            let id = clean(
                server
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
                128,
            );
            if id.is_empty() {
                continue;
            }
            match server
                .get("status")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
            {
                "ok" => {
                    if server
                        .get("supports_resources")
                        .and_then(serde_json::Value::as_bool)
                        != Some(true)
                    {
                        notes.push(format!("{id}: no resources advertised"));
                    }
                    if let Some(error) = server.get("error").and_then(serde_json::Value::as_str) {
                        notes.push(format!("{id}: {}", clean(error, 160)));
                    }
                }
                "skipped_disabled" => notes.push(format!("{id}: disabled, not contacted")),
                "skipped_policy" => notes.push(format!("{id}: policy-denied, not contacted")),
                "problem" => notes.push(format!("{id}: problem entry, not contacted")),
                _ => notes.push(format!("{id}: listing failed")),
            }
            for (key, template) in [("resources", false), ("resource_templates", true)] {
                let Some(entries) = server.get(key).and_then(serde_json::Value::as_array) else {
                    continue;
                };
                for entry in entries {
                    let uri_key = if template { "uri_template" } else { "uri" };
                    let Some(uri) = entry.get(uri_key).and_then(serde_json::Value::as_str) else {
                        continue;
                    };
                    if uri.chars().count() > 2048
                        || uri.chars().any(|c| c.is_control() || c.is_whitespace())
                    {
                        continue;
                    }
                    if rows.len() >= MAX_RESOURCE_ROWS {
                        truncated = true;
                        continue;
                    }
                    let mentions = parse_resource_mentions(&format!("@{id}:{uri}"));
                    let attachable = entry.get("attachable").and_then(serde_json::Value::as_bool)
                        == Some(true)
                        && mentions.len() == 1
                        && mentions[0].server_id == id
                        && mentions[0].uri == uri;
                    rows.push(ResourceItem {
                        server: id.clone(),
                        uri: uri.to_string(),
                        name: clean(
                            entry
                                .get("name")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or(uri),
                            160,
                        ),
                        description: clean(
                            entry
                                .get("description")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or(""),
                            240,
                        ),
                        template,
                        attachable,
                    });
                }
            }
        }
        if truncated {
            notes.push(format!(
                "list truncated at {MAX_RESOURCE_ROWS} rows — filter, or `boc mcp resources <id>`"
            ));
        }
        let count = rows.len();
        self.resources = rows;
        self.resources_note = notes.join(" · ");
        self.status = if count == 0 {
            truncate(
                &format!(
                    "no MCP resources listed{}",
                    if self.resources_note.is_empty() {
                        String::new()
                    } else {
                        format!(" — {}", self.resources_note)
                    }
                ),
                160,
            )
        } else {
            format!(
                "{count} MCP resource row(s) listed — Enter inserts @server:uri, sends nothing{}",
                if self.resources_note.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", truncate(&self.resources_note, 80))
                }
            )
        };
    }

    pub fn apply_resources_error(&mut self, message: &str) {
        self.resources_loading = false;
        self.resources_note = format!(
            "resource listing failed: {} — nothing was read; Ctrl+R retries",
            truncate(message, 120)
        );
        self.status = truncate(&self.resources_note, 160);
    }

    /// Insert one picked row as `@server:uri ` text at
    /// the cursor and close. Sends, reads and connects
    /// nothing — the turn fetches it like a typed
    /// mention. A not-attachable row refuses and the
    /// picker stays open.
    fn insert_resource(&mut self, item: &ResourceItem) -> bool {
        if !item.attachable {
            self.status = format!(
                "{}:{} cannot be written as an @mention — reachable via the read_resource tool in a turn; nothing inserted",
                item.server,
                truncate(&item.uri, 80)
            );
            return false;
        }
        let token = format!("{}:{}", item.server, item.uri);
        let needs_space = self.cursor > 0
            && !self.composer[..self.cursor]
                .chars()
                .last()
                .is_some_and(|c| {
                    c.is_whitespace() || matches!(c, '(' | '[' | '{' | '"' | '\'' | '<')
                });
        let insert = format!("{}@{token} ", if needs_space { " " } else { "" });
        let at = self.cursor + usize::from(needs_space);
        self.insert_text(&insert);
        // The inserted token must send on Enter, not open
        // the `@` menu over itself.
        self.mention = None;
        self.mention_dismissed = Some((at, token.clone()));
        self.status = if item.template {
            format!("inserted @{token} — fill in the {{…}} values before sending; nothing sent yet")
        } else {
            format!("inserted @{token} — sends with your prompt; nothing read yet")
        };
        true
    }

    // -- key handling -------------------------------------------------
    pub fn handle_key(&mut self, key: Key) -> Action {
        if let Some(overlay) = self.overlay.take() {
            return self.handle_overlay_key(overlay, key);
        }
        // Round 380: an open `@` menu takes Esc/Tab/Enter/↑/↓
        // before the generic keys — Esc closes the menu only
        // (it does not stop a running turn), Tab picks instead
        // of toggling Build/Plan, ↑/↓ choose instead of walking
        // prompt history. Enter with no matching row falls
        // through and sends the prompt as typed (a hand-typed
        // `@path` still expands, or reports missing, in the
        // turn); Tab with no row is a no-op, never a mode flip
        // mid-token. Mid-turn the menu works for queueing,
        // exactly like typing the next prompt.
        if self.focus == Focus::Chat && self.mention.is_some() {
            match key {
                Key::Esc => {
                    self.dismiss_mention();
                    return Action::None;
                }
                Key::Tab => {
                    self.pick_mention();
                    return Action::None;
                }
                Key::Enter => {
                    if self.pick_mention() {
                        return Action::None;
                    }
                }
                Key::Up | Key::Down => {
                    let count = self
                        .mention
                        .as_ref()
                        .map(|menu| self.mention_items(&menu.query).len())
                        .unwrap_or(0);
                    if count > 0 {
                        if let Some(menu) = &mut self.mention {
                            menu.selected = if key == Key::Up {
                                (menu.selected + count - 1) % count
                            } else {
                                (menu.selected + 1) % count
                            };
                        }
                    }
                    return Action::None;
                }
                _ => {}
            }
        }
        match key {
            Key::Ctrl('q') => return Action::Quit,
            Key::Ctrl('c') => {
                if self.running {
                    return Action::CancelTurn;
                }
                if !self.composer.is_empty() {
                    self.clear_composer();
                    return Action::None;
                }
                return Action::Quit;
            }
            Key::Esc => {
                if self.running {
                    return Action::CancelTurn;
                }
                self.focus = Focus::Chat;
                return Action::None;
            }
            Key::F(1) => {
                self.overlay = Some(Overlay::Help);
                return Action::None;
            }
            Key::Ctrl('n') => return Action::NewSession,
            Key::Ctrl('l') => {
                self.focus = match self.focus {
                    Focus::Chat => Focus::Sessions,
                    Focus::Sessions => Focus::Chat,
                };
                if self.focus == Focus::Sessions {
                    if let Some(pos) = self
                        .sessions
                        .iter()
                        .position(|s| Some(&s.id) == self.current_session.as_ref())
                    {
                        self.session_cursor = pos;
                    }
                }
                return Action::None;
            }
            Key::Ctrl('o') => {
                let selected = self
                    .model
                    .as_ref()
                    .and_then(|m| self.models.iter().position(|x| x == m))
                    .unwrap_or(0);
                self.overlay = Some(Overlay::Models {
                    filter: String::new(),
                    selected,
                });
                return Action::None;
            }
            Key::Ctrl('g') => {
                let selected = self
                    .agents
                    .iter()
                    .position(|a| a == &self.agent)
                    .unwrap_or(0);
                self.overlay = Some(Overlay::Agents { selected });
                return Action::None;
            }
            Key::Ctrl('d') => return Action::LoadDiff,
            Key::Ctrl('f') => {
                self.open_attach_picker();
                return Action::None;
            }
            Key::Ctrl('r') => {
                return self.open_resource_picker();
            }
            Key::Tab => {
                self.mode = match self.mode {
                    Mode::Build => Mode::Plan,
                    Mode::Plan => Mode::Build,
                };
                self.status = format!(
                    "{} mode{}",
                    self.mode.label(),
                    if self.mode == Mode::Plan {
                        " — read-only, no edits"
                    } else {
                        ""
                    }
                );
                return Action::None;
            }
            Key::BackTab => {
                // Shift+Tab cycles the agent picker list in place.
                if !self.agents.is_empty() {
                    let pos = self
                        .agents
                        .iter()
                        .position(|a| a == &self.agent)
                        .unwrap_or(0);
                    self.agent = self.agents[(pos + 1) % self.agents.len()].clone();
                    self.status = format!("agent: {}", self.agent);
                }
                return Action::None;
            }
            Key::PageUp => {
                self.scroll_up = self.scroll_up.saturating_add(10);
                return Action::None;
            }
            Key::PageDown => {
                self.scroll_up = self.scroll_up.saturating_sub(10);
                return Action::None;
            }
            _ => {}
        }

        if self.focus == Focus::Sessions {
            match key {
                Key::Up | Key::Char('k') => {
                    self.session_cursor = self.session_cursor.saturating_sub(1);
                }
                Key::Down | Key::Char('j') => {
                    if self.session_cursor + 1 < self.sessions.len() {
                        self.session_cursor += 1;
                    }
                }
                Key::Enter => {
                    if let Some(row) = self.sessions.get(self.session_cursor) {
                        let id = row.id.clone();
                        self.focus = Focus::Chat;
                        return Action::OpenSession(id);
                    }
                }
                Key::Char('n') => return Action::NewSession,
                _ => {}
            }
            return Action::None;
        }

        match key {
            Key::Char(c) => self.insert_text(&c.to_string()),
            Key::AltEnter => self.insert_text("\n"),
            Key::Backspace => self.backspace(),
            Key::Delete => self.delete(),
            Key::Left => self.cursor = prev_boundary(&self.composer, self.cursor),
            Key::Right => self.cursor = next_boundary(&self.composer, self.cursor),
            Key::Home | Key::Ctrl('a') => self.cursor = 0,
            Key::End | Key::Ctrl('e') => self.cursor = self.composer.len(),
            Key::Ctrl('u') => {
                self.composer.drain(..self.cursor);
                self.cursor = 0;
            }
            Key::Ctrl('k') => self.composer.truncate(self.cursor),
            Key::Ctrl('w') => {
                let end = self.cursor;
                self.word_left();
                self.composer.drain(self.cursor..end);
            }
            Key::Up => self.history_step(true),
            Key::Down => self.history_step(false),
            Key::Enter => return self.submit(),
            _ => {}
        }
        // Cursor moves and line kills re-derive the `@` menu
        // (history recall dismisses it inside history_step, so
        // Enter still sends a recalled prompt ending in a
        // mention; editing the token reopens it).
        if !matches!(key, Key::Up | Key::Down) {
            self.refresh_mention();
        }
        Action::None
    }

    fn history_step(&mut self, older: bool) {
        if self.history.is_empty() {
            return;
        }
        let pos = match (self.history_pos, older) {
            (None, true) => self.history.len() - 1,
            (None, false) => return,
            (Some(0), true) => 0,
            (Some(p), true) => p - 1,
            (Some(p), false) if p + 1 < self.history.len() => p + 1,
            (Some(_), false) => {
                self.history_pos = None;
                self.composer.clear();
                self.cursor = 0;
                self.mention = None;
                self.mention_dismissed = None;
                return;
            }
        };
        self.history_pos = Some(pos);
        self.composer = self.history[pos].clone();
        self.cursor = self.composer.len();
        // Round 380: a recalled prompt ending in an `@token`
        // must send on Enter, not pick — menu stays dismissed
        // for that token until it is edited.
        self.mention = None;
        self.mention_dismissed = self
            .mention_token_at_cursor()
            .map(|(start, _q, end)| (start, self.composer[start + 1..end].to_string()));
    }

    fn submit(&mut self) -> Action {
        let prompt = self.composer.trim().to_string();
        if prompt.is_empty() {
            return Action::None;
        }
        // Built-in slash commands are intercepted; anything else
        // starting with `/` goes to the turn untouched, where
        // custom commands (.opencode/commands) expand exactly as
        // in `boc chat`. `/queue` management (round 378) acts
        // immediately, including mid-turn — it is local
        // bookkeeping about the queue and must not queue behind
        // the turn it manages.
        if prompt == "/queue" || prompt.starts_with("/queue ") || prompt.starts_with("/queue\t") {
            return self.queue_command(&prompt);
        }
        if prompt == "/attach" || prompt.starts_with("/attach ") || prompt.starts_with("/attach\t")
        {
            return self.attach_command(&prompt);
        }
        if prompt == "/resources"
            || prompt.starts_with("/resources ")
            || prompt.starts_with("/resources\t")
        {
            if prompt != "/resources" {
                self.status =
                    "usage: /resources — bare only, opens the MCP resource picker; nothing changed"
                        .to_string();
                return Action::None;
            }
            self.clear_composer();
            return self.open_resource_picker();
        }
        match prompt.as_str() {
            "/help" => {
                self.clear_composer();
                self.overlay = Some(Overlay::Help);
                return Action::None;
            }
            "/new" => {
                self.clear_composer();
                return Action::NewSession;
            }
            "/model" => {
                self.clear_composer();
                return self.handle_key(Key::Ctrl('o'));
            }
            "/agent" => {
                self.clear_composer();
                return self.handle_key(Key::Ctrl('g'));
            }
            "/diff" => {
                self.clear_composer();
                return Action::LoadDiff;
            }
            "/status" => {
                self.clear_composer();
                self.overlay = Some(Overlay::Status);
                return Action::None;
            }
            "/sessions" => {
                self.clear_composer();
                return self.handle_key(Key::Ctrl('l'));
            }
            "/plan" => {
                self.clear_composer();
                self.mode = Mode::Plan;
                self.status = "Plan mode — read-only, no edits".to_string();
                return Action::None;
            }
            "/build" => {
                self.clear_composer();
                self.mode = Mode::Build;
                self.status = "Build mode".to_string();
                return Action::None;
            }
            "/quit" | "/exit" => return Action::Quit,
            _ => {}
        }
        if self.model.is_none() {
            self.status = "pick a model first (Ctrl+O) — nothing sent or queued".to_string();
            self.overlay = Some(Overlay::Models {
                filter: String::new(),
                selected: 0,
            });
            return Action::None;
        }
        let request = QueuedPrompt {
            prompt: prompt.clone(),
            session_id: self.current_session.clone(),
            mode: self.mode,
            agent: self.agent.clone(),
            model: self.model.clone(),
            attachments: self.attachments.clone(),
            from_queue: false,
        };
        if self.running {
            if self.queue.len() >= MAX_QUEUED_PROMPTS {
                self.status = format!(
                    "queue is full ({MAX_QUEUED_PROMPTS}) — let some send or /queue remove one; your text stays"
                );
                return Action::None;
            }
            self.clear_composer();
            self.attachments.clear();
            self.history.push(prompt);
            let attached = request.attachments.len();
            self.queue.push(request);
            self.status = format!(
                "queued ({}) · {} · {}{} — sends when this turn finishes; /queue manages",
                self.queue.len(),
                self.mode.label(),
                self.agent,
                if attached > 0 {
                    format!(" · {attached} attached")
                } else {
                    String::new()
                }
            );
            return Action::None;
        }
        self.clear_composer();
        self.attachments.clear();
        self.history.push(prompt);
        let held_note = self.queue_held && !self.queue.is_empty();
        self.start_request(&request);
        if held_note {
            self.status = format!("{} · held queue unchanged (/queue)", self.status);
        }
        Action::Submit(request)
    }

    /// Mark a request as the running turn: indicators show the
    /// captured mode/agent/model (not whatever the pickers were
    /// moved to since queueing) and the user entry lands in the
    /// transcript only now, in real order.
    fn start_request(&mut self, request: &QueuedPrompt) {
        self.mode = request.mode;
        self.agent = request.agent.clone();
        self.model = request.model.clone();
        self.entries.push(Entry {
            kind: EntryKind::User,
            text: request_entry_text(request),
        });
        self.scroll_up = 0;
        self.running = true;
        self.status = if self.queue.is_empty() {
            "running… (Esc stops; Enter queues the next prompt)".to_string()
        } else {
            format!("running… ({} still queued; Esc stops)", self.queue.len())
        };
    }

    /// After a clean finish: pop and start the head queued
    /// prompt, unless the queue is held or its head was queued
    /// for another session (then it holds instead of landing in
    /// the wrong transcript).
    pub fn take_next_queued(&mut self) -> Option<QueuedPrompt> {
        if self.running || self.queue_held || self.queue.is_empty() {
            return None;
        }
        if let Some(head_session) = &self.queue[0].session_id {
            if Some(head_session) != self.current_session.as_ref() {
                self.queue_held = true;
                self.status =
                    "queued prompt held — it was queued for another session; switch back and /queue send-next, or /queue remove 1"
                        .to_string();
                return None;
            }
        }
        let mut request = self.queue.remove(0);
        request.from_queue = true;
        self.start_request(&request);
        Some(request)
    }

    /// A stopped/failed turn holds the queue (desktop round-91
    /// rule): auto-running the next prompt after the user said
    /// stop, or into the same failure, would be wrong.
    pub fn hold_queue(&mut self, reason: &str) {
        self.running = false;
        self.streaming = None;
        if self.queue.is_empty() {
            self.queue_held = false;
            self.status = reason.to_string();
        } else {
            self.queue_held = true;
            self.status = format!(
                "{reason} — {} queued prompt{} held; /queue send-next resumes, /queue clear drops",
                self.queue.len(),
                if self.queue.len() == 1 { "" } else { "s" }
            );
        }
    }

    /// The runner could not spawn a drained request: put it back
    /// at the head and hold, so nothing is silently lost or
    /// reordered behind later prompts.
    pub fn requeue_front(&mut self, request: QueuedPrompt) {
        self.queue.insert(0, request);
        self.hold_queue("queued turn failed to start");
    }

    /// `/queue [status|clear|remove <n>|edit <n>|send-next]`,
    /// strict like every other surface: unknown verbs and bad
    /// indexes refuse with the composer kept and the typed words
    /// not echoed back.
    fn queue_command(&mut self, prompt: &str) -> Action {
        const USAGE: &str =
            "usage: /queue [status|clear|remove <n>|edit <n>|send-next] — nothing changed";
        let words: Vec<&str> = prompt.split_whitespace().collect();
        let index = |word: Option<&&str>| -> Option<usize> {
            let n: usize = word?.parse().ok()?;
            (1..=self.queue.len()).contains(&n).then_some(n - 1)
        };
        match words[1..] {
            [] | ["status"] => {
                self.clear_composer();
                self.overlay = Some(Overlay::Queue);
                Action::None
            }
            ["clear"] => {
                let count = self.queue.len();
                self.queue.clear();
                self.queue_held = false;
                self.clear_composer();
                self.status = if count == 0 {
                    "queue already empty".to_string()
                } else {
                    format!("queue cleared ({count} dropped; ↑ history can still recall them)")
                };
                Action::None
            }
            ["remove", n] => match index(Some(&n)) {
                Some(i) => {
                    self.queue.remove(i);
                    if self.queue.is_empty() {
                        self.queue_held = false;
                    }
                    self.clear_composer();
                    self.status = format!(
                        "queued prompt {} removed — {} left (↑ history can still recall it)",
                        i + 1,
                        self.queue.len()
                    );
                    Action::None
                }
                None => {
                    self.status = format!(
                        "no queued prompt there — the queue has {}; your text stays",
                        self.queue.len()
                    );
                    Action::None
                }
            },
            ["edit", n] => match index(Some(&n)) {
                Some(i) => {
                    let entry = self.queue.remove(i);
                    if self.queue.is_empty() {
                        self.queue_held = false;
                    }
                    let other_session =
                        entry.session_id.is_some() && entry.session_id != self.current_session;
                    // Restore the captured mode/agent/model with
                    // the text, so editing a Plan-queued prompt
                    // cannot silently become a Build prompt.
                    self.mode = entry.mode;
                    self.agent = entry.agent;
                    self.model = entry.model;
                    // The queued prompt's files come back with
                    // it, merged with anything staged since
                    // (deduplicated, cap named if it bites).
                    let mut merged = entry.attachments;
                    let mut dropped = 0usize;
                    for path in std::mem::take(&mut self.attachments) {
                        if merged.contains(&path) {
                            continue;
                        }
                        if merged.len() >= MAX_ATTACHED_FILES {
                            dropped += 1;
                        } else {
                            merged.push(path);
                        }
                    }
                    self.attachments = merged;
                    self.composer = entry.prompt;
                    self.cursor = self.composer.len();
                    self.history_pos = None;
                    // Like history recall: Enter re-queues/sends
                    // the restored prompt, it does not pick.
                    self.mention = None;
                    self.mention_dismissed = self
                        .mention_token_at_cursor()
                        .map(|(start, _q, end)| (start, self.composer[start + 1..end].to_string()));
                    self.status = if other_session {
                        "queued prompt back in the composer — it was queued for another session, Enter sends it here"
                            .to_string()
                    } else if dropped > 0 {
                        format!(
                            "queued prompt back in the composer (mode/agent/model/files restored; {dropped} staged file(s) over the {MAX_ATTACHED_FILES} cap dropped)"
                        )
                    } else {
                        "queued prompt back in the composer (captured mode/agent/model/files restored)"
                            .to_string()
                    };
                    Action::None
                }
                None => {
                    self.status = format!(
                        "no queued prompt there — the queue has {}; your text stays",
                        self.queue.len()
                    );
                    Action::None
                }
            },
            ["send-next"] => {
                if self.running {
                    self.status =
                        "/queue send-next waits for this turn — it starts the next one; your text stays"
                            .to_string();
                    return Action::None;
                }
                if self.queue.is_empty() {
                    self.clear_composer();
                    self.status = "queue is empty — nothing to send".to_string();
                    return Action::None;
                }
                // Explicit resume: the rest of the queue drains
                // after this turn's clean finish, as before.
                self.queue_held = false;
                match self.take_next_queued() {
                    Some(request) => {
                        self.clear_composer();
                        Action::Submit(request)
                    }
                    None => {
                        // Head belongs to another session;
                        // take_next_queued already held + named it.
                        Action::None
                    }
                }
            }
            _ => {
                self.status = USAGE.to_string();
                Action::None
            }
        }
    }

    fn clear_composer(&mut self) {
        self.composer.clear();
        self.cursor = 0;
        self.history_pos = None;
        self.mention = None;
        self.mention_dismissed = None;
    }

    fn handle_overlay_key(&mut self, overlay: Overlay, key: Key) -> Action {
        match overlay {
            Overlay::Help | Overlay::Status | Overlay::Queue => {
                if !matches!(key, Key::Esc | Key::Enter | Key::Char('q')) {
                    self.overlay = Some(overlay);
                }
                Action::None
            }
            Overlay::Diff { mut scroll } => match key {
                Key::Esc | Key::Char('q') => Action::None,
                Key::Up | Key::Char('k') => {
                    scroll = scroll.saturating_sub(1);
                    self.overlay = Some(Overlay::Diff { scroll });
                    Action::None
                }
                Key::Down | Key::Char('j') => {
                    scroll += 1;
                    self.overlay = Some(Overlay::Diff { scroll });
                    Action::None
                }
                Key::PageUp => {
                    scroll = scroll.saturating_sub(10);
                    self.overlay = Some(Overlay::Diff { scroll });
                    Action::None
                }
                Key::PageDown => {
                    scroll += 10;
                    self.overlay = Some(Overlay::Diff { scroll });
                    Action::None
                }
                Key::Char('r') => Action::LoadDiff,
                _ => {
                    self.overlay = Some(Overlay::Diff { scroll });
                    Action::None
                }
            },
            Overlay::Models {
                mut filter,
                mut selected,
            } => {
                let filtered = self.filtered_models(&filter);
                match key {
                    Key::Esc => Action::None,
                    Key::Up => {
                        selected = selected.saturating_sub(1);
                        self.overlay = Some(Overlay::Models { filter, selected });
                        Action::None
                    }
                    Key::Down => {
                        if selected + 1 < filtered.len() {
                            selected += 1;
                        }
                        self.overlay = Some(Overlay::Models { filter, selected });
                        Action::None
                    }
                    Key::Backspace => {
                        filter.pop();
                        selected = 0;
                        self.overlay = Some(Overlay::Models { filter, selected });
                        Action::None
                    }
                    Key::Char(c) => {
                        filter.push(c);
                        selected = 0;
                        self.overlay = Some(Overlay::Models { filter, selected });
                        Action::None
                    }
                    Key::Enter => {
                        if let Some(model) = filtered.get(selected) {
                            self.model = Some(model.clone());
                            self.status = format!("model: {}", self.model_label());
                        }
                        Action::None
                    }
                    _ => {
                        self.overlay = Some(Overlay::Models { filter, selected });
                        Action::None
                    }
                }
            }
            Overlay::Agents { mut selected } => match key {
                Key::Esc => Action::None,
                Key::Up | Key::Char('k') => {
                    selected = selected.saturating_sub(1);
                    self.overlay = Some(Overlay::Agents { selected });
                    Action::None
                }
                Key::Down | Key::Char('j') => {
                    if selected + 1 < self.agents.len() {
                        selected += 1;
                    }
                    self.overlay = Some(Overlay::Agents { selected });
                    Action::None
                }
                Key::Enter => {
                    if let Some(agent) = self.agents.get(selected) {
                        self.agent = agent.clone();
                        self.status = format!("agent: {}", self.agent);
                    }
                    Action::None
                }
                _ => {
                    self.overlay = Some(Overlay::Agents { selected });
                    Action::None
                }
            },
            Overlay::Attach {
                mut filter,
                mut selected,
            } => {
                let filtered = self.attach_items(&filter);
                match key {
                    Key::Esc | Key::Ctrl('f') => {
                        self.status = truncate(&self.attach_summary(), 160);
                        Action::None
                    }
                    Key::Up => {
                        selected = selected.saturating_sub(1);
                        self.overlay = Some(Overlay::Attach { filter, selected });
                        Action::None
                    }
                    Key::Down => {
                        if selected + 1 < filtered.len() {
                            selected += 1;
                        }
                        self.overlay = Some(Overlay::Attach { filter, selected });
                        Action::None
                    }
                    Key::Backspace => {
                        filter.pop();
                        selected = 0;
                        self.overlay = Some(Overlay::Attach { filter, selected });
                        Action::None
                    }
                    Key::Char(c) => {
                        filter.push(c);
                        selected = 0;
                        self.overlay = Some(Overlay::Attach { filter, selected });
                        Action::None
                    }
                    Key::Enter => {
                        if let Some(path) = filtered.get(selected).cloned() {
                            self.toggle_attach(&path);
                        }
                        // Stay open: attaching several files is
                        // the point; Esc closes.
                        self.overlay = Some(Overlay::Attach { filter, selected });
                        Action::None
                    }
                    _ => {
                        self.overlay = Some(Overlay::Attach { filter, selected });
                        Action::None
                    }
                }
            }
            Overlay::Resources {
                mut filter,
                mut selected,
            } => {
                let filtered = self.resource_items(&filter);
                match key {
                    Key::Esc => {
                        self.status = if self.resources_loading {
                            "resource picker closed — the listing you asked for keeps running"
                                .to_string()
                        } else {
                            "resource picker closed — nothing inserted or sent".to_string()
                        };
                        Action::None
                    }
                    Key::Ctrl('r') => self.open_resource_picker(),
                    Key::Up => {
                        selected = selected.saturating_sub(1);
                        self.overlay = Some(Overlay::Resources { filter, selected });
                        Action::None
                    }
                    Key::Down => {
                        if selected + 1 < filtered.len() {
                            selected += 1;
                        }
                        self.overlay = Some(Overlay::Resources { filter, selected });
                        Action::None
                    }
                    Key::Backspace => {
                        filter.pop();
                        selected = 0;
                        self.overlay = Some(Overlay::Resources { filter, selected });
                        Action::None
                    }
                    Key::Char(c) => {
                        filter.push(c);
                        selected = 0;
                        self.overlay = Some(Overlay::Resources { filter, selected });
                        Action::None
                    }
                    Key::Enter => {
                        if let Some(item) = filtered.get(selected).cloned() {
                            if self.insert_resource(&item) {
                                return Action::None;
                            }
                        } else if self.resources_loading {
                            self.status =
                                "still listing MCP resources — wait, or Esc closes".to_string();
                        }
                        self.overlay = Some(Overlay::Resources { filter, selected });
                        Action::None
                    }
                    _ => {
                        self.overlay = Some(Overlay::Resources { filter, selected });
                        Action::None
                    }
                }
            }
            Overlay::Permission { tool, arguments } => match key {
                Key::Char('y') | Key::Char('Y') => {
                    self.note(format!("permission: allowed {tool} once"));
                    Action::Answer("y".to_string())
                }
                Key::Char('a') | Key::Char('A') => {
                    self.note(format!("permission: always allow {tool}"));
                    Action::Answer("a".to_string())
                }
                Key::Char('n') | Key::Char('N') | Key::Esc => {
                    self.note(format!("permission: denied {tool}"));
                    Action::Answer("n".to_string())
                }
                _ => {
                    self.overlay = Some(Overlay::Permission { tool, arguments });
                    Action::None
                }
            },
            Overlay::Question {
                questions,
                index,
                mut input,
            } => match key {
                Key::Esc => {
                    // Empty line dismisses, exactly like the CLI
                    // prompt; the model is told no answer was given.
                    self.note("question dismissed");
                    Action::Answer(String::new())
                }
                Key::Backspace => {
                    input.pop();
                    self.overlay = Some(Overlay::Question {
                        questions,
                        index,
                        input,
                    });
                    Action::None
                }
                Key::Char(c) => {
                    input.push(c);
                    self.overlay = Some(Overlay::Question {
                        questions,
                        index,
                        input,
                    });
                    Action::None
                }
                Key::Enter => {
                    let answer = input.trim().to_string();
                    if answer.is_empty() {
                        self.note("question dismissed");
                        return Action::Answer(String::new());
                    }
                    if index + 1 < questions.len() {
                        self.overlay = Some(Overlay::Question {
                            questions,
                            index: index + 1,
                            input: String::new(),
                        });
                    }
                    Action::Answer(answer)
                }
                _ => {
                    self.overlay = Some(Overlay::Question {
                        questions,
                        index,
                        input,
                    });
                    Action::None
                }
            },
        }
    }

    pub fn filtered_models(&self, filter: &str) -> Vec<(String, String)> {
        let needle = filter.to_lowercase();
        self.models
            .iter()
            .filter(|(p, m)| format!("{p}/{m}").to_lowercase().contains(&needle))
            .cloned()
            .collect()
    }

    /// Apply one JSONL line from the turn child (`boc chat
    /// --json`). Unknown lines are ignored; stderr is handled by
    /// the runner as status text.
    pub fn apply_event_line(&mut self, line: &str) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            return;
        };
        let kind = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let data = value
            .get("data")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        match kind {
            "text_delta" | "text" => {
                if let Some(text) = data.as_str() {
                    match self.streaming {
                        Some(idx) if idx < self.entries.len() => {
                            self.entries[idx].text.push_str(text);
                        }
                        _ => {
                            self.entries.push(Entry {
                                kind: EntryKind::Assistant,
                                text: text.to_string(),
                            });
                            self.streaming = Some(self.entries.len() - 1);
                        }
                    }
                }
            }
            "reasoning_delta" => {
                self.status = "thinking… (Esc stops)".to_string();
            }
            "tool_call" => {
                self.streaming = None;
                let name = data.get("name").and_then(|v| v.as_str()).unwrap_or("tool");
                let args = data
                    .get("arguments")
                    .map(|a| truncate(&a.to_string(), 110))
                    .unwrap_or_default();
                self.entries.push(Entry {
                    kind: EntryKind::Tool,
                    text: format!("{name} {args}"),
                });
            }
            "tool_result" => {
                let name = data.get("name").and_then(|v| v.as_str()).unwrap_or("tool");
                let is_error = data
                    .get("is_error")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let output = data.get("output").and_then(|v| v.as_str()).unwrap_or("");
                let first = output.lines().next().unwrap_or("");
                self.entries.push(Entry {
                    kind: if is_error {
                        EntryKind::Error
                    } else {
                        EntryKind::Tool
                    },
                    text: format!(
                        "{name} {} {}",
                        if is_error { "✗" } else { "✓" },
                        truncate(first, 110)
                    ),
                });
            }
            "usage" => {
                self.prompt_tokens += data
                    .get("prompt_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                self.completion_tokens += data
                    .get("completion_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
            }
            "permission_request" => {
                let tool = data
                    .get("tool")
                    .and_then(|v| v.as_str())
                    .unwrap_or("tool")
                    .to_string();
                let arguments = data
                    .get("arguments")
                    .map(|a| truncate(&a.to_string(), 300))
                    .unwrap_or_default();
                // The overlay takes the keys; an open `@` menu
                // closes (desktop rule) and stays dismissed
                // for that token until it is edited — picking
                // must never answer a permission prompt.
                self.dismiss_mention();
                self.overlay = Some(Overlay::Permission { tool, arguments });
                self.status = "permission needed — y once · a always · n deny".to_string();
            }
            "question_request" => {
                let questions = parse_questions(&data);
                if !questions.is_empty() {
                    self.dismiss_mention();
                    self.overlay = Some(Overlay::Question {
                        questions,
                        index: 0,
                        input: String::new(),
                    });
                    self.status = "the agent asked a question".to_string();
                }
            }
            "error" => {
                self.streaming = None;
                let text = data.as_str().unwrap_or("turn failed").to_string();
                self.entries.push(Entry {
                    kind: EntryKind::Error,
                    text,
                });
            }
            "cancelled" => {
                self.streaming = None;
                self.note("turn stopped");
            }
            "done" => {
                self.streaming = None;
            }
            "session" => {
                if let Some(id) = data.get("id").and_then(|v| v.as_str()) {
                    self.current_session = Some(id.to_string());
                }
            }
            _ => {}
        }
    }

    /// Replace the transcript from stored messages (opening a
    /// session, or after a turn so the stored truth wins over
    /// streamed fragments).
    pub fn load_messages(&mut self, messages: &[Message]) {
        self.entries.clear();
        self.streaming = None;
        for message in messages {
            match message.role {
                Role::System => {}
                Role::User => self.entries.push(Entry {
                    kind: EntryKind::User,
                    text: message.content.clone(),
                }),
                Role::Assistant => {
                    for call in &message.tool_calls {
                        self.entries.push(Entry {
                            kind: EntryKind::Tool,
                            text: format!(
                                "{} {}",
                                call.name,
                                truncate(&call.arguments.to_string(), 110)
                            ),
                        });
                    }
                    if !message.content.trim().is_empty() {
                        self.entries.push(Entry {
                            kind: EntryKind::Assistant,
                            text: message.content.clone(),
                        });
                    }
                }
                Role::Tool => {
                    let first = message.content.lines().next().unwrap_or("");
                    self.entries.push(Entry {
                        kind: EntryKind::Tool,
                        text: truncate(first, 140),
                    });
                }
            }
        }
        self.scroll_up = 0;
    }
}

/// The transcript text for a starting request: the prompt as
/// typed, plus the attached file names (the stored prompt
/// stays as typed; text attachments join the model-facing
/// prompt in the child, images are stored with the message).
fn request_entry_text(request: &QueuedPrompt) -> String {
    if request.attachments.is_empty() {
        request.prompt.clone()
    } else {
        format!(
            "{}\n[attached: {}]",
            request.prompt,
            request.attachments.join(", ")
        )
    }
}

fn parse_questions(data: &serde_json::Value) -> Vec<Question> {
    let Some(list) = data.get("questions").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    list.iter()
        .map(|q| Question {
            header: q
                .get("header")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            question: q
                .get("question")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            options: q
                .get("options")
                .and_then(|v| v.as_array())
                .map(|opts| {
                    opts.iter()
                        .map(|o| {
                            (
                                o.get("label")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                o.get("description")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
            multiple: q.get("multiple").and_then(|v| v.as_bool()).unwrap_or(false),
            custom: q.get("custom").and_then(|v| v.as_bool()).unwrap_or(true),
        })
        .collect()
}

/// Bare mention-token characters, the same set core's
/// mention parser accepts (`mentions::is_path_char`).
fn is_mention_path_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '~' | '+')
}

fn prev_boundary(s: &str, i: usize) -> usize {
    let mut j = i.saturating_sub(1);
    while j > 0 && !s.is_char_boundary(j) {
        j -= 1;
    }
    j
}

fn next_boundary(s: &str, i: usize) -> usize {
    let mut j = (i + 1).min(s.len());
    while j < s.len() && !s.is_char_boundary(j) {
        j += 1;
    }
    j
}

pub fn truncate(s: &str, max_chars: usize) -> String {
    let flat: String = s.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    if flat.chars().count() <= max_chars {
        flat
    } else {
        let cut: String = flat.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

/// Wrap one logical line to `width` columns (char-count based;
/// wide glyphs may overhang a column — stated limit).
pub fn wrap_line(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![String::new()];
    }
    let mut out = Vec::new();
    for logical in text.split('\n') {
        if logical.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut rest = logical;
        while rest.chars().count() > width {
            let cut = rest
                .char_indices()
                .take(width + 1)
                .filter(|(_, c)| *c == ' ')
                .last()
                .map(|(i, _)| i)
                .filter(|i| *i > 0);
            match cut {
                Some(i) => {
                    out.push(rest[..i].to_string());
                    rest = rest[i + 1..].trim_start_matches(' ');
                }
                None => {
                    let idx = rest
                        .char_indices()
                        .nth(width)
                        .map(|(i, _)| i)
                        .unwrap_or(rest.len());
                    out.push(rest[..idx].to_string());
                    rest = &rest[idx..];
                }
            }
        }
        out.push(rest.to_string());
    }
    out
}

fn fit(line: &str, width: usize) -> String {
    let mut s: String = line.chars().take(width).collect();
    while s.chars().count() < width {
        s.push(' ');
    }
    s
}

// ---------------------------------------------------------------------
// Rendering (pure: state + size -> frame lines + cursor)
// ---------------------------------------------------------------------

pub struct Frame {
    pub lines: Vec<String>,
    pub cursor: Option<(u16, u16)>,
}

const HELP_LINES: &[&str] = &[
    "Better OpenCode TUI — keys",
    "",
    "Enter            send / queue       Alt+Enter   newline",
    "Tab              Build / Plan       Shift+Tab   next agent",
    "Ctrl+O           model picker       Ctrl+G      agent picker",
    "Ctrl+L           sessions list      Ctrl+N      new session",
    "Ctrl+D           diff (read-only)   Ctrl+F      attach picker",
    "Ctrl+R           MCP resources      F1          this help",
    "PgUp / PgDn      scroll transcript  ↑ / ↓       prompt history",
    "Esc              stop turn / close  Ctrl+C      clear, else quit",
    "Ctrl+Q           quit               Ctrl+A/E/U/K/W  edit line",
    "",
    "Slash: /help /new /model /agent /diff /status /sessions",
    "       /plan /build /queue /attach /resources /quit — other",
    "       /commands run as",
    "       custom commands, exactly like `boc chat`.",
    "",
    "@        file/agent autocomplete — ↑/↓ choose,",
    "         Enter/Tab insert the @path/@name, Esc closes",
    "         (picking only inserts text; the turn expands it)",
    "",
    "Attach:  Ctrl+F / /attach — type to filter project files,",
    "         Enter toggles one for your next prompt (max 16,",
    "         text or image by content), Esc closes.",
    "         /attach [status|clear|remove <n>] manages them; a",
    "         queued prompt keeps its files. Files ride as",
    "         `chat --file`, confined to the project folder.",
    "",
    "Resources: Ctrl+R / /resources — the explicit ask that",
    "         connects enabled MCP servers to list resources",
    "         (never on startup or @ typing; list only,",
    "         nothing read). Enter inserts @server:uri text;",
    "         the turn fetches it like a typed mention.",
    "",
    "Queue: Enter while a turn runs queues the prompt (max 10,",
    "bound to its session/mode/agent/model). A clean finish",
    "sends the next; a stopped/failed turn holds the queue.",
    "/queue [status|clear|remove <n>|edit <n>|send-next]",
    "",
    "Permission prompts: y once · a always · n deny.",
    "Questions: type an option number (commas for several)",
    "or your own answer, Enter sends, Esc dismisses.",
    "",
    "Turns run through `boc chat --json`: same providers,",
    "config, agents, permissions, MCP and custom tools.",
];

pub fn render(app: &App, width: usize, height: usize) -> Frame {
    if width < 40 || height < 10 {
        let mut lines = vec![fit("Better OpenCode TUI", width)];
        lines.push(fit(
            &format!("terminal too small ({width}x{height}) — need at least 40x10"),
            width,
        ));
        while lines.len() < height {
            lines.push(fit("", width));
        }
        return Frame {
            lines,
            cursor: None,
        };
    }
    let sidebar_w = if width >= 92 { 30 } else { 0 };
    let main_w = width - sidebar_w;
    let body_h = height - 5; // header, separator, 2 composer, status

    let mut lines: Vec<String> = Vec::with_capacity(height);
    let running = if app.running { " ● running" } else { "" };
    let attached = if app.attachments.is_empty() {
        String::new()
    } else {
        format!(" · attached {}", app.attachments.len())
    };
    let queued = if app.queue.is_empty() {
        String::new()
    } else if app.queue_held {
        format!(" · queued {} (held)", app.queue.len())
    } else {
        format!(" · queued {}", app.queue.len())
    };
    lines.push(fit(
        &format!(
            " Better OpenCode · TUI   {}   {} · {} · {}{}{}{}",
            app.cwd_label,
            app.mode.label(),
            app.agent,
            app.model_label(),
            running,
            queued,
            attached
        ),
        width,
    ));

    // Body: sidebar + transcript, or an overlay over both.
    let mut body: Vec<String> = if let Some(overlay) = &app.overlay {
        overlay_lines(app, overlay, width, body_h)
    } else {
        let transcript = transcript_lines(app, main_w.saturating_sub(2));
        let start = transcript
            .len()
            .saturating_sub(body_h + app.scroll_up.min(transcript.len()));
        let mut rows = Vec::with_capacity(body_h);
        for row in 0..body_h {
            let main = transcript
                .get(start + row)
                .map(|s| fit(&format!(" {s}"), main_w))
                .unwrap_or_else(|| fit("", main_w));
            if sidebar_w > 0 {
                rows.push(format!(
                    "{}{}",
                    fit(&sidebar_line(app, row), sidebar_w),
                    main
                ));
            } else {
                rows.push(main);
            }
        }
        rows
    };
    // Round 380: the `@` menu floats over the bottom body
    // rows, directly above the composer; the composer and
    // cursor stay visible and typing keeps filtering.
    if app.overlay.is_none() && app.focus == Focus::Chat {
        if let Some(menu) = &app.mention {
            let popup = mention_lines(app, menu, width, body_h);
            let start = body.len().saturating_sub(popup.len());
            for (offset, line) in popup.into_iter().enumerate() {
                if let Some(row) = body.get_mut(start + offset) {
                    *row = line;
                }
            }
        }
    }
    lines.extend(body.into_iter().map(|l| fit(&l, width)));

    lines.push(fit(&"─".repeat(width), width));

    // Composer: two visible rows, scrolled to the cursor.
    let composer_w = width.saturating_sub(4).max(1);
    let wrapped = wrap_line(&app.composer, composer_w);
    let cursor_line = composer_cursor_line(app, composer_w);
    let first = cursor_line
        .saturating_sub(1)
        .min(wrapped.len().saturating_sub(2));
    for row in 0..2 {
        let text = wrapped.get(first + row).cloned().unwrap_or_default();
        let prefix = if row == 0 && first == 0 { " > " } else { "   " };
        let shown = if app.composer.is_empty() && row == 0 {
            if app.running {
                "Queue the next prompt…  (/queue manages)".to_string()
            } else {
                "Ask anything…  (@ files/agents · Ctrl+F attach · Ctrl+R resources · /help)"
                    .to_string()
            }
        } else {
            text
        };
        lines.push(fit(&format!("{prefix}{shown}"), width));
    }

    let tokens = if app.prompt_tokens + app.completion_tokens > 0 {
        format!(" · {}+{} tok", app.prompt_tokens, app.completion_tokens)
    } else {
        String::new()
    };
    lines.push(fit(
        &format!(
            " {} · {} · {}{}{}   {}",
            app.mode.label(),
            app.agent,
            app.model_label(),
            tokens,
            queued,
            app.status
        ),
        width,
    ));

    // Cursor inside the composer (hidden while an overlay that
    // takes typed input is closed over it — pickers/questions
    // show their own input line and keep the cursor there).
    let cursor = if app.overlay.is_none() && app.focus == Focus::Chat {
        let col_in_line = composer_cursor_col(app, composer_w);
        let x = (3 + col_in_line).min(width.saturating_sub(1));
        let y = height - 4 + (cursor_line - first).min(1);
        Some((x as u16, y as u16))
    } else {
        None
    };
    Frame { lines, cursor }
}

fn composer_cursor_line(app: &App, width: usize) -> usize {
    wrap_line(&app.composer[..app.cursor], width)
        .len()
        .saturating_sub(1)
}

fn composer_cursor_col(app: &App, width: usize) -> usize {
    wrap_line(&app.composer[..app.cursor], width)
        .last()
        .map(|l| l.chars().count())
        .unwrap_or(0)
}

fn sidebar_line(app: &App, row: usize) -> String {
    match row {
        0 => " Sessions".to_string(),
        1 => " ────────".to_string(),
        _ => {
            let idx = row - 2;
            // Keep the cursor visible with a simple window.
            let start = app.session_cursor.saturating_sub(8);
            match app.sessions.get(start + idx) {
                Some(s) => {
                    let marker = if Some(&s.id) == app.current_session.as_ref() {
                        "●"
                    } else if app.focus == Focus::Sessions && start + idx == app.session_cursor {
                        "›"
                    } else {
                        " "
                    };
                    let pin = if s.pinned { "📌" } else { "" };
                    format!(
                        " {marker} {}{pin} ({})",
                        truncate(&s.title, 20),
                        s.message_count
                    )
                }
                None => {
                    if idx == 0 && app.sessions.is_empty() {
                        " (none yet)".to_string()
                    } else {
                        String::new()
                    }
                }
            }
        }
    }
}

fn transcript_lines(app: &App, width: usize) -> Vec<String> {
    if app.entries.is_empty() {
        return vec![
            String::new(),
            "  Better OpenCode".to_string(),
            String::new(),
            format!("  Session: {}", app.current_title),
            format!("  Model:   {}", app.model_label()),
            format!("  Agent:   {} · {} mode", app.agent, app.mode.label()),
            String::new(),
            "  Type a prompt and press Enter. Tab switches".to_string(),
            "  Build/Plan, Ctrl+O picks a model, F1 shows keys.".to_string(),
        ];
    }
    let mut out = Vec::new();
    for entry in &app.entries {
        let label = entry.label();
        let indent = " ".repeat(label.chars().count() + 2);
        let text_w = width.saturating_sub(label.chars().count() + 2).max(8);
        for (i, part) in wrap_line(&entry.text, text_w).into_iter().enumerate() {
            if i == 0 {
                out.push(format!("{label}: {part}"));
            } else {
                out.push(format!("{indent}{part}"));
            }
        }
        out.push(String::new());
    }
    out
}

/// Round 380 `@` menu rows: a header plus agent rows then
/// file rows, windowed to the body height with the selected
/// row kept visible on small terminals. Agent descriptions
/// are config-supplied text — control characters are
/// flattened so a description cannot paint escape codes.
fn mention_lines(app: &App, menu: &MentionMenu, width: usize, body_h: usize) -> Vec<String> {
    let items = app.mention_items(&menu.query);
    let mut lines = vec![fit(
        " @ mention — ↑/↓ choose · Enter/Tab insert · Esc close",
        width,
    )];
    if items.is_empty() {
        lines.push(fit(
            &format!(
                "   no agent or project file matches @{} — Enter sends as typed",
                menu.query
            ),
            width,
        ));
        return lines;
    }
    let available = body_h.saturating_sub(1).max(1);
    let start = if items.len() > available && menu.selected >= available {
        menu.selected + 1 - available
    } else {
        0
    };
    for (i, item) in items.iter().enumerate().skip(start).take(available) {
        let marker = if i == menu.selected { "›" } else { " " };
        let row = match item {
            MentionItem::Agent { name, description } => {
                let clean: String = description
                    .chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect();
                if clean.trim().is_empty() {
                    format!(" {marker} @{name}  agent")
                } else {
                    format!(" {marker} @{name}  agent — {}", truncate(clean.trim(), 72))
                }
            }
            MentionItem::File { path } => format!(" {marker} @{path}  file"),
        };
        lines.push(fit(&row, width));
    }
    lines
}

fn overlay_lines(app: &App, overlay: &Overlay, width: usize, height: usize) -> Vec<String> {
    let inner = width.saturating_sub(4).max(10);
    let mut content: Vec<String> = Vec::new();
    match overlay {
        Overlay::Help => content.extend(HELP_LINES.iter().map(|s| s.to_string())),
        Overlay::Status => {
            content.push("Status".to_string());
            content.push(String::new());
            content.push(format!("folder:   {}", app.cwd_label));
            content.push(format!(
                "session:  {} ({})",
                app.current_title,
                app.current_session.as_deref().unwrap_or("not created yet")
            ));
            content.push(format!("model:    {}", app.model_label()));
            content.push(format!(
                "agent:    {} · {} mode",
                app.agent,
                app.mode.label()
            ));
            content.push(format!(
                "tokens:   {} prompt + {} completion (this TUI run)",
                app.prompt_tokens, app.completion_tokens
            ));
            content.push(format!(
                "sessions: {} in the shared library",
                app.sessions.len()
            ));
            content.push(format!(
                "turn:     {}",
                if app.running { "running" } else { "idle" }
            ));
            content.push(format!(
                "attached: {}",
                if app.attachments.is_empty() {
                    "none (Ctrl+F picks)".to_string()
                } else {
                    app.attachments.join(", ")
                }
            ));
            content.push(format!(
                "queue:    {} queued{} (/queue manages)",
                app.queue.len(),
                if app.queue_held { " (held)" } else { "" }
            ));
            content.push(String::new());
            content.push("Esc closes.".to_string());
        }
        Overlay::Queue => {
            content.push(format!(
                "Queued prompts ({}/{MAX_QUEUED_PROMPTS}){}",
                app.queue.len(),
                if app.queue_held { " — held" } else { "" }
            ));
            content.push(String::new());
            if app.queue.is_empty() {
                content.push(
                    "Nothing queued. Enter while a turn runs queues the next prompt.".to_string(),
                );
            } else {
                content.push(
                    if app.queue_held {
                        "Held — the last turn stopped or failed (or the head is for another session), so these did not auto-send."
                    } else if app.running {
                        "Sending one by one when the current turn finishes cleanly."
                    } else {
                        "Waiting — /queue send-next starts the head prompt."
                    }
                    .to_string(),
                );
                content.push(String::new());
                for (i, entry) in app.queue.iter().enumerate() {
                    let model = entry
                        .model
                        .as_ref()
                        .map(|(p, m)| format!("{p}/{m}"))
                        .unwrap_or_else(|| "no model".to_string());
                    let other =
                        if entry.session_id.is_some() && entry.session_id != app.current_session {
                            " · other session"
                        } else {
                            ""
                        };
                    let attached = if entry.attachments.is_empty() {
                        String::new()
                    } else {
                        format!(" · attached {}", entry.attachments.join(", "))
                    };
                    content.push(format!(
                        "{}. [{} · {} · {}{}{}] {}",
                        i + 1,
                        entry.mode.label(),
                        entry.agent,
                        model,
                        other,
                        attached,
                        truncate(
                            &entry.prompt.replace('\n', " "),
                            inner.saturating_sub(40).max(10)
                        )
                    ));
                }
            }
            content.push(String::new());
            content.push(
                "/queue clear · /queue remove <n> · /queue edit <n> · /queue send-next".to_string(),
            );
            content.push("Esc closes. The queue is in-memory only.".to_string());
        }
        Overlay::Diff { scroll } => {
            content
                .push("Diff — git status + diff (read-only; r refreshes, Esc closes)".to_string());
            content.push(String::new());
            let all: Vec<&str> = app.diff_text.lines().collect();
            for line in all.iter().skip(*scroll).take(height.saturating_sub(2)) {
                content.push(truncate(line, inner));
            }
            if all.is_empty() {
                content.push("(no diff loaded)".to_string());
            }
        }
        Overlay::Models { filter, selected } => {
            content.push(format!("Pick a model — type to filter: {filter}"));
            content.push(String::new());
            let filtered = app.filtered_models(filter);
            if filtered.is_empty() {
                content
                    .push("no models match (configure a provider first: boc models)".to_string());
            }
            let start = selected.saturating_sub(8);
            for (i, (provider, model)) in filtered.iter().enumerate().skip(start) {
                if content.len() >= height {
                    break;
                }
                let marker = if i == *selected { "›" } else { " " };
                let current = if app.model.as_ref() == Some(&(provider.clone(), model.clone())) {
                    " ●"
                } else {
                    ""
                };
                content.push(format!("{marker} {provider}/{model}{current}"));
            }
            content.push(String::new());
            content.push("↑/↓ choose · Enter selects · Esc closes".to_string());
        }
        Overlay::Agents { selected } => {
            content.push("Pick an agent".to_string());
            content.push(String::new());
            for (i, agent) in app.agents.iter().enumerate() {
                let marker = if i == *selected { "›" } else { " " };
                let current = if *agent == app.agent { " ●" } else { "" };
                let note = if agent == "default" {
                    " (config default_agent, like boc chat without --agent)"
                } else {
                    ""
                };
                content.push(format!("{marker} {agent}{current}{note}"));
            }
            content.push(String::new());
            content.push("↑/↓ choose · Enter selects · Esc closes".to_string());
        }
        Overlay::Attach { filter, selected } => {
            content.push(format!(
                "Attach a project file — type to filter: {filter}  ({}/{MAX_ATTACHED_FILES} attached)",
                app.attachments.len()
            ));
            content.push(String::new());
            let filtered = app.attach_items(filter);
            if filtered.is_empty() {
                content.push(
                    "no project file matches (the list is this folder's snapshot; @path mentions still work)"
                        .to_string(),
                );
            }
            let start = selected.saturating_sub(8);
            for (i, path) in filtered.iter().enumerate().skip(start) {
                if content.len() + 2 >= height {
                    break;
                }
                let marker = if i == *selected { "›" } else { " " };
                let staged = if app.attachments.contains(path) {
                    " ● attached"
                } else {
                    ""
                };
                // Extension is a hint only — the turn child
                // decides text vs image by content.
                let lower = path.to_lowercase();
                let kind = if [".png", ".jpg", ".jpeg", ".gif", ".webp"]
                    .iter()
                    .any(|ext| lower.ends_with(ext))
                {
                    "image?"
                } else {
                    "file"
                };
                content.push(format!("{marker} {path}  {kind}{staged}"));
            }
            content.push(String::new());
            content.push(
                "↑/↓ choose · Enter attaches/detaches (stays open) · Esc closes · sends with your next prompt"
                    .to_string(),
            );
        }
        Overlay::Resources { filter, selected } => {
            content.push(format!(
                "MCP resources — type to filter: {filter}  ({} listed{})",
                app.resources.len(),
                if app.resources_loading {
                    ", listing…"
                } else {
                    ""
                }
            ));
            content.push(String::new());
            if app.resources_loading && app.resources.is_empty() {
                content.push(
                    "connecting enabled servers because you asked — list only, nothing is read…"
                        .to_string(),
                );
            }
            let filtered = app.resource_items(filter);
            if !app.resources_loading && filtered.is_empty() {
                content.push(
                    "no MCP resource matches (Ctrl+R re-lists; a typed @server:uri mention still works)"
                        .to_string(),
                );
            }
            let start = selected.saturating_sub(8);
            for (i, item) in filtered.iter().enumerate().skip(start) {
                if content.len() + 3 >= height {
                    break;
                }
                let marker = if i == *selected { "›" } else { " " };
                let kind = if item.template {
                    "template"
                } else if item.attachable {
                    "resource"
                } else {
                    "not attachable"
                };
                content.push(format!(
                    "{marker} @{}:{}  {kind} — {}",
                    item.server,
                    item.uri,
                    truncate(&item.name, 60)
                ));
            }
            if !app.resources_note.is_empty() {
                content.push(String::new());
                content.push(truncate(&app.resources_note, inner));
            }
            content.push(String::new());
            content.push(
                "↑/↓ choose · Enter inserts @server:uri (sends nothing) · Ctrl+R re-lists · Esc closes"
                    .to_string(),
            );
        }
        Overlay::Permission { tool, arguments } => {
            content.push(format!("Permission — allow tool `{tool}`?"));
            content.push(String::new());
            for part in wrap_line(arguments, inner) {
                content.push(part);
            }
            content.push(String::new());
            content.push("[y] allow once   [a] always allow   [n] deny".to_string());
        }
        Overlay::Question {
            questions,
            index,
            input,
        } => {
            if let Some(q) = questions.get(*index) {
                content.push(format!(
                    "Question {}/{} — {}",
                    index + 1,
                    questions.len(),
                    q.header
                ));
                content.push(String::new());
                for part in wrap_line(&q.question, inner) {
                    content.push(part);
                }
                content.push(String::new());
                for (i, (label, desc)) in q.options.iter().enumerate() {
                    if desc.is_empty() {
                        content.push(format!("  {}. {label}", i + 1));
                    } else {
                        content.push(format!("  {}. {label} — {desc}", i + 1));
                    }
                }
                content.push(String::new());
                content.push(format!(
                    "Answer{}: {input}▌",
                    if q.multiple {
                        "s (numbers separated by commas)"
                    } else if q.custom {
                        " (number, or type your own)"
                    } else {
                        " (number)"
                    }
                ));
                content.push("Enter sends · Esc dismisses".to_string());
            }
        }
    }
    let mut rows: Vec<String> = content
        .into_iter()
        .take(height)
        .map(|l| fit(&format!("  {l}"), width))
        .collect();
    while rows.len() < height {
        rows.push(fit("", width));
    }
    rows
}

// ---------------------------------------------------------------------
// Turn child
// ---------------------------------------------------------------------

/// The exact `boc chat` argv for one TUI turn from the current
/// picker state. Pure, so the bridge contract is testable
/// without a terminal or provider; the runner spawns captured
/// requests through `chat_args_for`.
#[cfg(test)]
pub fn chat_args(app: &App, session_id: &str, prompt: &str) -> Vec<String> {
    chat_args_for(
        &QueuedPrompt {
            prompt: prompt.to_string(),
            session_id: Some(session_id.to_string()),
            mode: app.mode,
            agent: app.agent.clone(),
            model: app.model.clone(),
            attachments: app.attachments.clone(),
            from_queue: false,
        },
        session_id,
    )
}

/// The argv for a captured request (round 378): a queued prompt
/// drains with the mode/agent/model it was queued under, even if
/// the pickers moved while it waited.
pub fn chat_args_for(request: &QueuedPrompt, session_id: &str) -> Vec<String> {
    let mut args = vec![
        "chat".to_string(),
        "--json".to_string(),
        "--session".to_string(),
        session_id.to_string(),
    ];
    if request.mode == Mode::Plan {
        args.push("--plan".to_string());
    }
    if request.agent != "default" {
        args.push("--agent".to_string());
        args.push(request.agent.clone());
    }
    // Round 391: captured attachments ride as `--file=<path>`
    // (inline form, so a path starting with dashes stays a
    // value); core validation in the child is authoritative.
    for path in &request.attachments {
        args.push(format!("--file={path}"));
    }
    if let Some((provider, model)) = &request.model {
        args.push(provider.clone());
        args.push(model.clone());
    }
    args.push(request.prompt.clone());
    args
}

enum ChildMsg {
    Stdout(String),
    Stderr(String),
}

struct Turn {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<ChildMsg>,
}

fn spawn_turn(request: &QueuedPrompt, session_id: &str, cwd: &Path) -> anyhow::Result<Turn> {
    let exe = std::env::current_exe()?;
    let mut child = Command::new(exe)
        .args(chat_args_for(request, session_id))
        .current_dir(cwd)
        .env(TUI_BRIDGE_ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (tx, rx) = channel();
    if let Some(mut out) = child.stdout.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = String::new();
            let mut chunk = [0u8; 4096];
            loop {
                match out.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
                        while let Some(pos) = buf.find('\n') {
                            let line: String = buf.drain(..=pos).collect();
                            if tx
                                .send(ChildMsg::Stdout(line.trim_end().to_string()))
                                .is_err()
                            {
                                return;
                            }
                        }
                    }
                }
            }
            if !buf.trim().is_empty() {
                let _ = tx.send(ChildMsg::Stdout(buf.trim().to_string()));
            }
        });
    }
    if let Some(mut err) = child.stderr.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = String::new();
            let mut chunk = [0u8; 4096];
            loop {
                match err.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
                        while let Some(pos) = buf.find('\n') {
                            let line: String = buf.drain(..=pos).collect();
                            if tx
                                .send(ChildMsg::Stderr(line.trim_end().to_string()))
                                .is_err()
                            {
                                return;
                            }
                        }
                    }
                }
            }
        });
    }
    let stdin = child.stdin.take();
    Ok(Turn { child, stdin, rx })
}

/// `git status --short` + `git diff --stat` + `git diff`, capped.
/// Read-only, argv-fixed, no shell.
pub fn load_diff(cwd: &Path) -> String {
    let run = |args: &[&str]| -> Option<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(cwd)
            .args(args)
            .output()
            .ok()?;
        if out.status.success() {
            Some(String::from_utf8_lossy(&out.stdout).to_string())
        } else {
            None
        }
    };
    let Some(status) = run(&["status", "--short"]) else {
        return "not a git repository (or git is not installed) — nothing to diff here.\n\
                The desktop diff view and `boc diff` still work on files."
            .to_string();
    };
    let mut text = String::new();
    text.push_str(if status.trim().is_empty() {
        "working tree clean\n"
    } else {
        &status
    });
    if let Some(stat) = run(&["diff", "--stat"]) {
        if !stat.trim().is_empty() {
            text.push('\n');
            text.push_str(&stat);
        }
    }
    if let Some(diff) = run(&["diff"]) {
        if !diff.trim().is_empty() {
            text.push('\n');
            text.push_str(&diff);
        }
    }
    if text.len() > 64 * 1024 {
        text.truncate(64 * 1024);
        text.push_str("\n… diff truncated at 64 KiB in the TUI (use `git diff` for the rest)\n");
    }
    text
}

// ---------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> anyhow::Result<Self> {
        crossterm::terminal::enable_raw_mode()?;
        let mut out = std::io::stdout();
        crossterm::execute!(
            out,
            crossterm::terminal::EnterAlternateScreen,
            crossterm::event::EnableBracketedPaste,
            crossterm::event::EnableMouseCapture,
            crossterm::cursor::Hide
        )?;
        Ok(TerminalGuard)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

fn restore_terminal() {
    let mut out = std::io::stdout();
    let _ = crossterm::execute!(
        out,
        crossterm::event::DisableMouseCapture,
        crossterm::event::DisableBracketedPaste,
        crossterm::terminal::LeaveAlternateScreen,
        crossterm::cursor::Show
    );
    let _ = crossterm::terminal::disable_raw_mode();
}

fn paint(app: &App, frame: &Frame) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    // Near-black theme (approved round 197): bg #0a0a0b,
    // sidebar/status #050506 family, plain light text.
    let mut buf = String::from("\x1b[H");
    let height = frame.lines.len();
    for (row, line) in frame.lines.iter().enumerate() {
        let style = if row == 0 {
            "\x1b[1m\x1b[38;2;230;237;243m\x1b[48;2;5;5;6m"
        } else if row + 1 == height {
            "\x1b[38;2;154;167;180m\x1b[48;2;5;5;6m"
        } else if app.mention.is_some() && line.starts_with(" › @") {
            // Selected `@` menu row (round 380): same
            // near-black family, one step lighter.
            "\x1b[1m\x1b[38;2;230;237;243m\x1b[48;2;28;28;31m"
        } else if matches!(app.overlay, Some(Overlay::Diff { .. }))
            && line.trim_start().starts_with('+')
            && !line.trim_start().starts_with("+++")
        {
            "\x1b[38;2;126;231;135m\x1b[48;2;10;10;11m"
        } else if matches!(app.overlay, Some(Overlay::Diff { .. }))
            && line.trim_start().starts_with('-')
            && !line.trim_start().starts_with("---")
        {
            "\x1b[38;2;255;123;114m\x1b[48;2;10;10;11m"
        } else {
            "\x1b[38;2;230;237;243m\x1b[48;2;10;10;11m"
        };
        buf.push_str(style);
        buf.push_str(line);
        buf.push_str("\x1b[0m");
        if row + 1 < height {
            buf.push_str("\r\n");
        }
    }
    match frame.cursor {
        Some((x, y)) => buf.push_str(&format!("\x1b[{};{}H\x1b[?25h", y + 1, x + 1)),
        None => buf.push_str("\x1b[?25l"),
    }
    out.write_all(buf.as_bytes())?;
    out.flush()
}

fn open_store(cfg_dir: &Path) -> anyhow::Result<SessionStore> {
    SessionStore::open(canonical_sessions_db_path(cfg_dir))
}

fn refresh_sessions(app: &mut App, cfg_dir: &Path) {
    if let Ok(store) = open_store(cfg_dir) {
        if let Ok(entries) = store.list_with_message_counts() {
            app.sessions = entries
                .into_iter()
                .filter(|e| !e.session.is_archived() && !e.session.is_child())
                .map(|e| {
                    let pinned = e.session.is_pinned();
                    SessionRow {
                        id: e.session.id,
                        title: e.session.title,
                        message_count: e.message_count,
                        pinned,
                        project_path: e.session.project_path,
                    }
                })
                .collect();
        }
    }
}

fn open_session(app: &mut App, cfg_dir: &Path, id: &str) {
    match open_store(cfg_dir) {
        Ok(store) => match store.get(id) {
            Ok(Some(session)) => {
                app.current_title = session.title.clone();
                app.current_session = Some(session.id.clone());
                // Round 391 attach root guard: remember the
                // bound folder canonicalised, like launch_dir.
                app.current_project = session.project_path.as_ref().map(|path| {
                    std::fs::canonicalize(path)
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|_| path.clone())
                });
                match store.list_messages(&session.id) {
                    Ok(messages) => app.load_messages(&messages),
                    Err(e) => app.status = format!("could not load messages: {e}"),
                }
                app.status = format!("opened {}", truncate(&session.title, 48));
            }
            Ok(None) => app.status = format!("session {id} not found"),
            Err(e) => app.status = format!("could not open session: {e}"),
        },
        Err(e) => app.status = format!("could not open sessions database: {e}"),
    }
}

pub fn run(cfg_dir: &Path, args: &[String]) -> anyhow::Result<()> {
    let parsed = parse_tui_args(args)?;
    if let Some(refusal) = non_tty_refusal(
        std::io::stdin().is_terminal(),
        std::io::stdout().is_terminal(),
    ) {
        anyhow::bail!(refusal);
    }
    let cwd: PathBuf = std::env::current_dir()?;
    let cwd_label = cwd
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| cwd.display().to_string());

    // Everything that can refuse does so BEFORE the alternate
    // screen: config, model/agent validation, session lookup.
    let merged = crate::merged_config_for(cfg_dir, Some(&cwd))?;
    let mut app = App::new(cwd_label);
    app.launch_dir = cwd
        .canonicalize()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| cwd.to_string_lossy().to_string());
    if parsed.plan {
        app.mode = Mode::Plan;
    }
    for resolved in resolved_providers(&merged.config) {
        for model in models_for(&resolved.preset) {
            app.models.push((resolved.preset.id.clone(), model.id));
        }
    }
    if let Some(spec) = &parsed.model {
        let (provider, model) = spec.split_once('/').ok_or_else(|| {
            anyhow::anyhow!("--model {spec:?} is not in \"<provider>/<model>\" form — {TUI_USAGE}")
        })?;
        if !app.models.iter().any(|(p, m)| p == provider && m == model) {
            anyhow::bail!(
                "--model {spec:?} is not a known provider/model (see `boc models`) — nothing opened"
            );
        }
        app.model = Some((provider.to_string(), model.to_string()));
    } else if let Some(default) = &merged.config.default_model {
        if let Some((provider, model)) = default.split_once('/') {
            if app.models.iter().any(|(p, m)| p == provider && m == model) {
                app.model = Some((provider.to_string(), model.to_string()));
            }
        }
    }
    let catalog = discover_agents(Some(&cwd), cfg_dir);
    let effective = effective_agents(&catalog);
    for agent in &effective {
        if agent.disabled || agent.hidden || agent.kind == AgentKind::Subagent {
            continue;
        }
        if !app.agents.contains(&agent.name) {
            app.agents.push(agent.name.clone());
        }
    }
    // Round 380 `@` menu agents: every enabled, non-hidden
    // agent usable as a subagent (built-in task/general/
    // explore/scout with overrides applied, plus custom
    // subagent/all agents) — the same set a typed `@name`
    // can invoke in the turn.
    app.mention_agents = effective
        .iter()
        .filter(|agent| !agent.disabled && !agent.hidden && agent.kind.usable_as_subagent())
        .map(|agent| (agent.name.clone(), agent.description.clone()))
        .collect();
    // Round 380 `@` menu files: core's gitignore/watcher-aware
    // project listing for the launch folder (the folder turns
    // run in, so mentions expand against the same root),
    // loaded before the alternate screen and refreshed after
    // each turn in the event loop.
    app.set_project_files(list_project_files_with_watcher(
        &cwd,
        MAX_PROJECT_FILES,
        &merged.watcher,
    ));
    if let Some(agent) = &parsed.agent {
        if !app.agents.contains(agent) {
            anyhow::bail!(
                "--agent {agent:?} is not a known primary agent (see `boc agents`) — nothing opened"
            );
        }
        app.agent = agent.clone();
    }
    // One shared sessions database; the initial open also runs
    // the legacy migration with its note, before the screen.
    drop(crate::open_session_store(cfg_dir)?);
    refresh_sessions(&mut app, cfg_dir);
    if let Some(want) = &parsed.session {
        let matches: Vec<&SessionRow> = app
            .sessions
            .iter()
            .filter(|s| s.id == *want || s.id.starts_with(want.as_str()))
            .collect();
        match matches.as_slice() {
            [row] => {
                let id = row.id.clone();
                open_session(&mut app, cfg_dir, &id);
            }
            [] => anyhow::bail!("--session {want:?} not found (see `boc sessions list`)"),
            _ => anyhow::bail!(
                "--session {want:?} matches {} sessions — use more of the id",
                matches.len()
            ),
        }
    } else if let Some(row) = app
        .sessions
        .iter()
        .find(|s| s.project_path.as_deref() == Some(cwd.to_string_lossy().as_ref()))
    {
        let id = row.id.clone();
        open_session(&mut app, cfg_dir, &id);
    }

    // Restore the terminal even on panic.
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        previous_hook(info);
    }));

    let _guard = TerminalGuard::enter()?;
    let result = event_loop(&mut app, cfg_dir, &cwd, &merged.watcher);
    drop(_guard);
    result
}

/// Spawn one captured request, creating the session row on
/// first send when the TUI opened on a placeholder (titled from
/// the prompt like `boc chat`). A queued request
/// (`from_queue`) that cannot start goes back to the head of a
/// held queue; an immediate one reports the error and holds
/// any queue behind it.
fn start_turn(
    app: &mut App,
    cfg_dir: &Path,
    cwd: &Path,
    request: QueuedPrompt,
    turn: &mut Option<Turn>,
) {
    if let Some(bound) = &request.session_id {
        if Some(bound) != app.current_session.as_ref() {
            // Defensive: take_next_queued/send-next already
            // refuse this. Never land a prompt in the wrong
            // transcript; undo the optimistic user entry.
            if matches!(app.entries.last(), Some(e) if e.kind == EntryKind::User && e.text == request_entry_text(&request))
            {
                app.entries.pop();
            }
            app.requeue_front(request);
            return;
        }
    }
    let session_id = match &app.current_session {
        Some(id) => {
            if app.current_title == "New session" {
                if let Ok(store) = open_store(cfg_dir) {
                    let title = truncate(request.prompt.lines().next().unwrap_or(""), 60);
                    if store.rename(id, &title).unwrap_or(false) {
                        app.current_title = title;
                    }
                }
            }
            id.clone()
        }
        None => {
            let title = truncate(request.prompt.lines().next().unwrap_or(""), 60);
            match open_store(cfg_dir)
                .and_then(|store| store.create(title.clone(), Some(&cwd.to_string_lossy())))
            {
                Ok(session) => {
                    app.current_session = Some(session.id.clone());
                    app.current_project = Some(app.launch_dir.clone());
                    app.current_title = title;
                    session.id
                }
                Err(e) => {
                    app.hold_queue(&format!("could not create session: {e}"));
                    return;
                }
            }
        }
    };
    match spawn_turn(&request, &session_id, cwd) {
        Ok(active) => *turn = Some(active),
        Err(e) => {
            if request.from_queue
                && matches!(app.entries.last(), Some(en) if en.kind == EntryKind::User && en.text == request_entry_text(&request))
            {
                // It goes back to the queue; its user entry lands
                // again when it actually starts, not twice.
                app.entries.pop();
            }
            app.entries.push(Entry {
                kind: EntryKind::Error,
                text: format!("could not start the turn process: {e}"),
            });
            if request.from_queue {
                app.requeue_front(request);
            } else {
                app.hold_queue("turn failed to start");
            }
        }
    }
}

/// Round 392: spawn the explicit MCP resource listing
/// the user asked for (Ctrl+R / `/resources`) as a child
/// of this same binary, off the event loop. Fixed argv,
/// no shell; stdout is the JSON listing (applied even
/// when the exit code is 1 for a failed server — the
/// JSON names it), stderr is never echoed raw.
fn spawn_resources_listing(cwd: &Path) -> Receiver<Result<String, String>> {
    let (tx, rx) = channel();
    let cwd = cwd.to_path_buf();
    std::thread::spawn(move || {
        let outcome = std::env::current_exe()
            .map_err(|e| format!("could not find this binary: {e}"))
            .and_then(|exe| {
                Command::new(exe)
                    .args(["mcp", "resources", "--json", "--timeout", "15"])
                    .current_dir(&cwd)
                    .stdin(Stdio::null())
                    .output()
                    .map_err(|e| format!("could not start the listing: {e}"))
            })
            .and_then(|out| {
                let text = String::from_utf8_lossy(&out.stdout).to_string();
                if text.trim().is_empty() {
                    Err(format!(
                        "listing produced no output ({})",
                        out.status
                            .code()
                            .map(|c| format!("exit {c}"))
                            .unwrap_or_else(|| "stopped".to_string())
                    ))
                } else {
                    Ok(text)
                }
            });
        let _ = tx.send(outcome);
    });
    rx
}

fn event_loop(
    app: &mut App,
    cfg_dir: &Path,
    cwd: &Path,
    watcher: &WatcherSettings,
) -> anyhow::Result<()> {
    let mut turn: Option<Turn> = None;
    let mut resources_rx: Option<Receiver<Result<String, String>>> = None;
    let mut dirty = true;
    loop {
        // Round 392: a finished explicit resource listing
        // lands even if the picker was closed meanwhile
        // (the rows stay for the next open; status names
        // the result). Nothing here connects anything —
        // the listing only ran because the user asked.
        if let Some(rx) = &resources_rx {
            match rx.try_recv() {
                Ok(Ok(text)) => {
                    app.apply_resources_json(&text);
                    resources_rx = None;
                    dirty = true;
                }
                Ok(Err(message)) => {
                    app.apply_resources_error(&message);
                    resources_rx = None;
                    dirty = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    app.apply_resources_error("listing stopped before reporting");
                    resources_rx = None;
                    dirty = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        // Drain turn output first so streaming stays live while
        // the user types.
        if let Some(active) = &mut turn {
            loop {
                match active.rx.try_recv() {
                    Ok(ChildMsg::Stdout(line)) => {
                        app.apply_event_line(&line);
                        dirty = true;
                    }
                    Ok(ChildMsg::Stderr(line)) => {
                        let line = line.trim();
                        if !line.is_empty() {
                            app.status = truncate(line, 110);
                            dirty = true;
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                }
            }
            if let Ok(Some(status)) = active.child.try_wait() {
                // Final drain, then the stored transcript wins.
                while let Ok(msg) = active.rx.try_recv() {
                    if let ChildMsg::Stdout(line) = msg {
                        app.apply_event_line(&line);
                    }
                }
                turn = None;
                app.running = false;
                app.streaming = None;
                if app.overlay.is_some()
                    && matches!(
                        app.overlay,
                        Some(Overlay::Permission { .. }) | Some(Overlay::Question { .. })
                    )
                {
                    app.overlay = None;
                }
                if let Some(id) = app.current_session.clone() {
                    open_session(app, cfg_dir, &id);
                }
                refresh_sessions(app, cfg_dir);
                // Round 380: files the turn created/removed
                // join/leave the `@` menu snapshot.
                app.set_project_files(list_project_files_with_watcher(
                    cwd,
                    MAX_PROJECT_FILES,
                    watcher,
                ));
                if status.success() {
                    // Round 378: a clean finish drains the queue
                    // FIFO; a held queue stays held.
                    match app.take_next_queued() {
                        Some(request) => {
                            start_turn(app, cfg_dir, cwd, request, &mut turn);
                        }
                        None if app.queue_held && !app.queue.is_empty() => {
                            let held = app.status.clone();
                            app.status = if held.contains("held") {
                                format!("done · {held}")
                            } else {
                                format!(
                                    "done · {} queued prompt{} held; /queue send-next resumes",
                                    app.queue.len(),
                                    if app.queue.len() == 1 { "" } else { "s" }
                                )
                            };
                        }
                        None => {
                            app.status =
                                "done · Enter sends · Tab Build/Plan · F1 help".to_string();
                        }
                    }
                } else {
                    app.hold_queue(&format!(
                        "turn ended ({}) — see transcript; Enter sends again",
                        status
                            .code()
                            .map(|c| format!("exit {c}"))
                            .unwrap_or_else(|| "stopped".to_string())
                    ));
                }
                dirty = true;
            }
        }

        if dirty {
            let (w, h) = crossterm::terminal::size().unwrap_or((80, 24));
            paint(app, &render(app, w as usize, h as usize))?;
            dirty = false;
        }

        if !crossterm::event::poll(std::time::Duration::from_millis(50))? {
            continue;
        }
        let event = crossterm::event::read()?;
        let action = match event {
            crossterm::event::Event::Resize(_, _) => {
                dirty = true;
                Action::None
            }
            crossterm::event::Event::Paste(text) => {
                if app.overlay.is_none() && app.focus == Focus::Chat {
                    app.insert_text(&text);
                }
                dirty = true;
                Action::None
            }
            crossterm::event::Event::Mouse(mouse) => {
                match mouse.kind {
                    crossterm::event::MouseEventKind::ScrollUp => {
                        app.scroll_up = app.scroll_up.saturating_add(3);
                    }
                    crossterm::event::MouseEventKind::ScrollDown => {
                        app.scroll_up = app.scroll_up.saturating_sub(3);
                    }
                    _ => {}
                }
                dirty = true;
                Action::None
            }
            crossterm::event::Event::Key(key) => {
                if key.kind == crossterm::event::KeyEventKind::Release {
                    continue;
                }
                dirty = true;
                match map_key(key) {
                    Some(mapped) => app.handle_key(mapped),
                    None => Action::None,
                }
            }
            _ => Action::None,
        };

        match action {
            Action::None => {}
            Action::Quit => {
                if let Some(mut active) = turn.take() {
                    let _ = active.child.kill();
                    let _ = active.child.wait();
                }
                return Ok(());
            }
            Action::CancelTurn => {
                if let Some(mut active) = turn.take() {
                    let _ = active.child.kill();
                    let _ = active.child.wait();
                }
                app.running = false;
                app.streaming = None;
                app.overlay = None;
                if let Some(id) = app.current_session.clone() {
                    open_session(app, cfg_dir, &id);
                }
                refresh_sessions(app, cfg_dir);
                app.set_project_files(list_project_files_with_watcher(
                    cwd,
                    MAX_PROJECT_FILES,
                    watcher,
                ));
                app.note("turn stopped — stored transcript reloaded");
                // Round 378: stopping holds the queue — the next
                // prompt must not auto-run after an explicit stop.
                app.hold_queue("stopped · Enter sends");
                dirty = true;
            }
            Action::NewSession => {
                if app.running {
                    app.status = "a turn is running — Esc stops it before switching".to_string();
                } else {
                    let dropped = app.attachments.len();
                    app.attachments.clear();
                    match open_store(cfg_dir)
                        .and_then(|store| store.create("New session", Some(&cwd.to_string_lossy())))
                    {
                        Ok(session) => {
                            app.current_session = Some(session.id);
                            app.current_title = session.title;
                            app.current_project = Some(app.launch_dir.clone());
                            app.entries.clear();
                            app.focus = Focus::Chat;
                            refresh_sessions(app, cfg_dir);
                            app.status = if dropped > 0 {
                                format!(
                                    "new session · Enter sends ({dropped} staged attachment(s) dropped — they belonged to the previous draft)"
                                )
                            } else {
                                "new session · Enter sends".to_string()
                            };
                        }
                        Err(e) => app.status = format!("could not create session: {e}"),
                    }
                }
                dirty = true;
            }
            Action::OpenSession(id) => {
                if app.running {
                    app.status = "a turn is running — Esc stops it before switching".to_string();
                } else {
                    let switching = app.current_session.as_deref() != Some(id.as_str());
                    let dropped = if switching { app.attachments.len() } else { 0 };
                    if switching {
                        app.attachments.clear();
                    }
                    open_session(app, cfg_dir, &id);
                    if dropped > 0 {
                        app.status = format!(
                            "{} ({dropped} staged attachment(s) dropped — they belonged to the previous draft)",
                            app.status
                        );
                    }
                }
                dirty = true;
            }
            Action::LoadDiff => {
                app.diff_text = load_diff(cwd);
                app.overlay = Some(Overlay::Diff { scroll: 0 });
                dirty = true;
            }
            Action::LoadResources => {
                if resources_rx.is_none() {
                    resources_rx = Some(spawn_resources_listing(cwd));
                }
                dirty = true;
            }
            Action::Answer(line) => {
                if let Some(active) = &mut turn {
                    if let Some(stdin) = &mut active.stdin {
                        let _ = writeln!(stdin, "{line}");
                        let _ = stdin.flush();
                    }
                }
                dirty = true;
            }
            Action::Submit(request) => {
                start_turn(app, cfg_dir, cwd, request, &mut turn);
                dirty = true;
            }
        }
    }
}

fn map_key(key: crossterm::event::KeyEvent) -> Option<Key> {
    use crossterm::event::{KeyCode, KeyModifiers};
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    Some(match key.code {
        KeyCode::Char(c) if ctrl => Key::Ctrl(c.to_ascii_lowercase()),
        KeyCode::Enter if alt => Key::AltEnter,
        KeyCode::Char('\n') if ctrl => Key::AltEnter,
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Enter => Key::Enter,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::Esc => Key::Esc,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::F(n) => Key::F(n),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn app_with_model() -> App {
        let mut app = App::new("proj".to_string());
        app.models = vec![
            ("experiential".to_string(), "deepseek-x:free".to_string()),
            ("openai".to_string(), "gpt-x".to_string()),
        ];
        app.model = Some(app.models[0].clone());
        app
    }

    fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            app.handle_key(Key::Char(c));
        }
    }

    #[test]
    fn tui_args_strict_parse() {
        let parsed = parse_tui_args(&args(&[
            "tui",
            "--session",
            "abc",
            "--model=prov/mod",
            "--agent",
            "reviewer",
            "--plan",
        ]))
        .unwrap();
        assert_eq!(parsed.session.as_deref(), Some("abc"));
        assert_eq!(parsed.model.as_deref(), Some("prov/mod"));
        assert_eq!(parsed.agent.as_deref(), Some("reviewer"));
        assert!(parsed.plan);
        for bad in [
            vec!["tui", "--bogus"],
            vec!["tui", "--plan", "--plan"],
            vec!["tui", "--session"],
            vec!["tui", "--session", "--plan"],
            vec!["tui", "--model="],
            vec!["tui", "extra"],
        ] {
            assert!(parse_tui_args(&args(&bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn tui_non_tty_refusal_names_the_route() {
        assert!(non_tty_refusal(true, true).is_none());
        let msg = non_tty_refusal(false, false).unwrap();
        assert!(msg.contains("not terminals"), "{msg}");
        assert!(msg.contains("boc chat"), "{msg}");
        assert!(non_tty_refusal(true, false)
            .unwrap()
            .contains("stdout is not a terminal"));
    }

    #[test]
    fn composer_editing_is_char_safe() {
        let mut app = app_with_model();
        type_text(&mut app, "héllo");
        app.handle_key(Key::Left);
        app.handle_key(Key::Backspace);
        assert_eq!(app.composer, "hélo");
        app.handle_key(Key::Ctrl('a'));
        type_text(&mut app, ">> ");
        assert_eq!(app.composer, ">> hélo");
        app.handle_key(Key::Ctrl('u'));
        assert_eq!(app.composer, "hélo");
        app.handle_key(Key::Ctrl('e'));
        app.handle_key(Key::AltEnter);
        type_text(&mut app, "next");
        assert_eq!(app.composer, "hélo\nnext");
        app.handle_key(Key::Ctrl('w'));
        assert_eq!(app.composer, "hélo\n");
    }

    #[test]
    fn tab_toggles_plan_and_shift_tab_cycles_agent() {
        let mut app = app_with_model();
        app.handle_key(Key::Tab);
        assert_eq!(app.mode, Mode::Plan);
        assert!(app.status.contains("read-only"));
        app.handle_key(Key::Tab);
        assert_eq!(app.mode, Mode::Build);
        app.handle_key(Key::BackTab);
        assert_eq!(app.agent, "build");
        app.handle_key(Key::BackTab);
        assert_eq!(app.agent, "plan");
    }

    #[test]
    fn submit_requires_model_and_queues_while_running() {
        let mut app = App::new("p".to_string());
        type_text(&mut app, "hello");
        assert_eq!(app.handle_key(Key::Enter), Action::None);
        assert!(matches!(app.overlay, Some(Overlay::Models { .. })));
        assert_eq!(app.composer, "hello", "prompt kept, nothing sent");
        app.overlay = None;
        app.model = Some(("p".to_string(), "m".to_string()));
        app.running = true;
        assert_eq!(app.handle_key(Key::Enter), Action::None);
        assert_eq!(app.queue.len(), 1, "queued behind the running turn");
        assert!(app.composer.is_empty());
        app.running = false;
        let drained = app.take_next_queued().expect("clean finish drains");
        assert_eq!(drained.prompt, "hello");
        assert!(drained.from_queue);
        assert!(app.running);
        assert_eq!(app.entries.last().unwrap().kind, EntryKind::User);
        app.running = false;
        type_text(&mut app, "again");
        match app.handle_key(Key::Enter) {
            Action::Submit(request) => {
                assert_eq!(request.prompt, "again");
                assert!(!request.from_queue);
            }
            other => panic!("expected Submit, got {other:?}"),
        }
    }

    #[test]
    fn slash_builtins_intercepted_custom_commands_pass_through() {
        let mut app = app_with_model();
        type_text(&mut app, "/help");
        assert_eq!(app.handle_key(Key::Enter), Action::None);
        assert_eq!(app.overlay, Some(Overlay::Help));
        app.handle_key(Key::Esc);
        type_text(&mut app, "/plan");
        app.handle_key(Key::Enter);
        assert_eq!(app.mode, Mode::Plan);
        type_text(&mut app, "/review the diff");
        match app.handle_key(Key::Enter) {
            Action::Submit(request) => {
                assert_eq!(
                    request.prompt, "/review the diff",
                    "custom commands reach the turn untouched"
                );
                assert_eq!(request.mode, Mode::Plan);
            }
            other => panic!("expected Submit, got {other:?}"),
        }
    }

    #[test]
    fn sessions_focus_selects_and_opens() {
        let mut app = app_with_model();
        app.sessions = vec![
            SessionRow {
                id: "s1".into(),
                title: "One".into(),
                message_count: 2,
                pinned: false,
                project_path: None,
            },
            SessionRow {
                id: "s2".into(),
                title: "Two".into(),
                message_count: 4,
                pinned: true,
                project_path: None,
            },
        ];
        app.handle_key(Key::Ctrl('l'));
        assert_eq!(app.focus, Focus::Sessions);
        app.handle_key(Key::Down);
        assert_eq!(
            app.handle_key(Key::Enter),
            Action::OpenSession("s2".to_string())
        );
        assert_eq!(app.focus, Focus::Chat);
    }

    #[test]
    fn model_picker_filters_and_selects() {
        let mut app = app_with_model();
        app.handle_key(Key::Ctrl('o'));
        type_text(&mut app, "gpt");
        assert_eq!(
            app.filtered_models("gpt"),
            vec![("openai".to_string(), "gpt-x".to_string())]
        );
        app.handle_key(Key::Enter);
        assert_eq!(app.model, Some(("openai".to_string(), "gpt-x".to_string())));
        assert!(app.overlay.is_none());
    }

    #[test]
    fn permission_overlay_answers_y_a_n_esc() {
        let mut app = app_with_model();
        app.apply_event_line(
            r#"{"type":"permission_request","data":{"id":"1","tool":"bash","arguments":{"command":"ls"}}}"#,
        );
        assert!(matches!(app.overlay, Some(Overlay::Permission { .. })));
        assert_eq!(app.handle_key(Key::Char('x')), Action::None);
        assert!(app.overlay.is_some(), "unknown key keeps the prompt");
        assert_eq!(
            app.handle_key(Key::Char('y')),
            Action::Answer("y".to_string())
        );
        app.apply_event_line(
            r#"{"type":"permission_request","data":{"tool":"edit","arguments":{}}}"#,
        );
        assert_eq!(app.handle_key(Key::Esc), Action::Answer("n".to_string()));
    }

    #[test]
    fn question_overlay_answers_in_order_and_dismisses() {
        let mut app = app_with_model();
        app.apply_event_line(
            r#"{"type":"question_request","data":{"questions":[
                {"header":"Scope","question":"Which?","options":[{"label":"All","description":""},{"label":"Some","description":""}],"multiple":false,"custom":true},
                {"header":"Note","question":"Anything else?","options":[],"multiple":false,"custom":true}
            ]}}"#,
        );
        type_text(&mut app, "2");
        assert_eq!(app.handle_key(Key::Enter), Action::Answer("2".to_string()));
        assert!(app.overlay.is_some(), "second question still open");
        type_text(&mut app, "ship it");
        assert_eq!(
            app.handle_key(Key::Enter),
            Action::Answer("ship it".to_string())
        );
        assert!(app.overlay.is_none());
        app.apply_event_line(
            r#"{"type":"question_request","data":{"questions":[{"header":"H","question":"Q?","options":[],"multiple":false,"custom":true}]}}"#,
        );
        assert_eq!(app.handle_key(Key::Esc), Action::Answer(String::new()));
    }

    #[test]
    fn streaming_events_build_transcript_and_usage() {
        let mut app = app_with_model();
        app.apply_event_line(r#"{"type":"text_delta","data":"Hel"}"#);
        app.apply_event_line(r#"{"type":"text_delta","data":"lo"}"#);
        app.apply_event_line(
            r#"{"type":"tool_call","data":{"id":"1","name":"read","arguments":{"path":"x.rs"}}}"#,
        );
        app.apply_event_line(
            r#"{"type":"tool_result","data":{"id":"1","name":"read","output":"line1\nline2","is_error":false}}"#,
        );
        app.apply_event_line(
            r#"{"type":"usage","data":{"prompt_tokens":10,"completion_tokens":3}}"#,
        );
        app.apply_event_line("not json");
        assert_eq!(app.entries[0].text, "Hello");
        assert!(app.entries[1].text.starts_with("read "));
        assert!(app.entries[2].text.contains("✓"));
        assert_eq!((app.prompt_tokens, app.completion_tokens), (10, 3));
    }

    #[test]
    fn chat_args_bridge_contract() {
        let mut app = app_with_model();
        assert_eq!(
            chat_args(&app, "sess", "do it"),
            args(&[
                "chat",
                "--json",
                "--session",
                "sess",
                "experiential",
                "deepseek-x:free",
                "do it"
            ]),
            "default agent passes no --agent"
        );
        app.mode = Mode::Plan;
        app.agent = "reviewer".to_string();
        assert_eq!(
            chat_args(&app, "sess", "look"),
            args(&[
                "chat",
                "--json",
                "--session",
                "sess",
                "--plan",
                "--agent",
                "reviewer",
                "experiential",
                "deepseek-x:free",
                "look"
            ])
        );
    }

    #[test]
    fn render_layout_sidebar_transcript_composer_status() {
        let mut app = app_with_model();
        app.sessions = vec![SessionRow {
            id: "s1".into(),
            title: "Fix parser".into(),
            message_count: 3,
            pinned: false,
            project_path: None,
        }];
        app.current_session = Some("s1".into());
        app.entries.push(Entry {
            kind: EntryKind::User,
            text: "fix it".into(),
        });
        app.entries.push(Entry {
            kind: EntryKind::Assistant,
            text: "done".into(),
        });
        type_text(&mut app, "next?");
        let frame = render(&app, 110, 30);
        assert_eq!(frame.lines.len(), 30);
        assert!(frame.lines.iter().all(|l| l.chars().count() == 110));
        let text = frame.lines.join("\n");
        assert!(text.contains("Better OpenCode · TUI"), "{text}");
        assert!(text.contains("Sessions"));
        assert!(text.contains("Fix parser"));
        assert!(text.contains("you: fix it"));
        assert!(text.contains("boc: done"));
        assert!(text.contains("> next?"));
        assert!(text.contains("Build · default · experiential/deepseek-x:free"));
        assert!(frame.cursor.is_some());
        // Narrow: sidebar drops, still renders.
        let narrow = render(&app, 60, 20);
        assert_eq!(narrow.lines.len(), 20);
        assert!(!narrow.lines.join("\n").contains("Sessions"));
        // Tiny: named refusal inside the frame, no panic.
        let tiny = render(&app, 30, 8);
        assert!(tiny.lines.join("\n").contains("too small"));
    }

    #[test]
    fn render_overlays_help_diff_permission() {
        let mut app = app_with_model();
        app.overlay = Some(Overlay::Help);
        let text = render(&app, 100, 30).lines.join("\n");
        assert!(text.contains("Tab              Build / Plan"), "{text}");
        app.diff_text = " M src/lib.rs\n+added\n-removed\n".to_string();
        app.overlay = Some(Overlay::Diff { scroll: 0 });
        let text = render(&app, 100, 30).lines.join("\n");
        assert!(text.contains("read-only"), "{text}");
        assert!(text.contains("+added"));
        app.apply_event_line(
            r#"{"type":"permission_request","data":{"tool":"bash","arguments":{"command":"rm x"}}}"#,
        );
        let text = render(&app, 100, 30).lines.join("\n");
        assert!(text.contains("allow tool `bash`"), "{text}");
        assert!(text.contains("[a] always allow"));
    }

    #[test]
    fn load_messages_skips_system_and_labels_tools() {
        let mut app = app_with_model();
        let messages = vec![
            Message::system("secret prompt"),
            Message::user("hi"),
            Message::assistant("hello"),
        ];
        app.load_messages(&messages);
        assert_eq!(app.entries.len(), 2);
        assert!(!app.entries.iter().any(|e| e.text.contains("secret")));
    }

    #[test]
    fn history_and_quit_keys() {
        let mut app = app_with_model();
        type_text(&mut app, "first");
        app.handle_key(Key::Enter);
        app.running = false;
        app.handle_key(Key::Up);
        assert_eq!(app.composer, "first");
        app.handle_key(Key::Down);
        assert_eq!(app.composer, "");
        assert_eq!(app.handle_key(Key::Ctrl('q')), Action::Quit);
        app.running = true;
        assert_eq!(app.handle_key(Key::Esc), Action::CancelTurn);
    }

    #[test]
    fn queue_captures_session_mode_agent_model_and_drains_fifo() {
        let mut app = app_with_model();
        app.current_session = Some("s1".to_string());
        app.mode = Mode::Plan;
        app.agent = "reviewer".to_string();
        app.running = true;
        type_text(&mut app, "first queued");
        app.handle_key(Key::Enter);
        // Pickers move after queueing: the waiting prompt must
        // keep its captured Plan/reviewer/model.
        app.mode = Mode::Build;
        app.agent = "default".to_string();
        app.model = Some(("openai".to_string(), "gpt-x".to_string()));
        type_text(&mut app, "/review later");
        app.handle_key(Key::Enter);
        assert_eq!(app.queue.len(), 2);
        assert_eq!(
            app.queue[1].prompt, "/review later",
            "custom commands queue verbatim"
        );
        assert!(
            !app.entries.iter().any(|e| e.text == "first queued"),
            "queued user entry lands only when it drains, in order"
        );
        app.running = false;
        let first = app.take_next_queued().unwrap();
        assert_eq!(first.prompt, "first queued");
        assert_eq!(app.mode, Mode::Plan, "indicators show the captured mode");
        assert_eq!(app.agent, "reviewer");
        assert_eq!(
            chat_args_for(&first, "s1"),
            args(&[
                "chat",
                "--json",
                "--session",
                "s1",
                "--plan",
                "--agent",
                "reviewer",
                "experiential",
                "deepseek-x:free",
                "first queued"
            ]),
            "a Plan-queued prompt never drains in Build"
        );
        app.running = false;
        let second = app.take_next_queued().unwrap();
        assert_eq!(second.prompt, "/review later");
        assert_eq!(second.mode, Mode::Build);
        assert!(app.queue.is_empty());
    }

    #[test]
    fn queue_holds_on_stop_or_failure_and_send_next_resumes() {
        let mut app = app_with_model();
        app.current_session = Some("s1".to_string());
        app.running = true;
        type_text(&mut app, "held one");
        app.handle_key(Key::Enter);
        type_text(&mut app, "held two");
        app.handle_key(Key::Enter);
        app.hold_queue("stopped · Enter sends");
        assert!(app.queue_held);
        assert!(
            app.status.contains("2 queued prompts held"),
            "{}",
            app.status
        );
        assert!(
            app.take_next_queued().is_none(),
            "held queue never auto-sends"
        );
        // A fresh prompt may still send immediately; the held
        // queue is unchanged and still does not auto-drain after.
        type_text(&mut app, "correction");
        assert!(matches!(app.handle_key(Key::Enter), Action::Submit(_)));
        app.running = false;
        assert!(app.take_next_queued().is_none());
        type_text(&mut app, "/queue send-next");
        match app.handle_key(Key::Enter) {
            Action::Submit(request) => assert_eq!(request.prompt, "held one"),
            other => panic!("expected Submit, got {other:?}"),
        }
        assert!(!app.queue_held, "explicit resume re-arms draining");
        app.running = false;
        assert_eq!(app.take_next_queued().unwrap().prompt, "held two");
    }

    #[test]
    fn queue_cap_other_session_head_and_overlay_render() {
        let mut app = app_with_model();
        app.current_session = Some("s1".to_string());
        app.running = true;
        for i in 0..MAX_QUEUED_PROMPTS {
            type_text(&mut app, &format!("q{i}"));
            app.handle_key(Key::Enter);
        }
        type_text(&mut app, "one too many");
        app.handle_key(Key::Enter);
        assert_eq!(app.queue.len(), MAX_QUEUED_PROMPTS);
        assert_eq!(app.composer, "one too many", "full queue keeps the text");
        assert!(app.status.contains("queue is full"), "{}", app.status);
        app.composer.clear();
        app.cursor = 0;
        app.running = false;
        app.current_session = Some("s2".to_string());
        assert!(
            app.take_next_queued().is_none(),
            "head is for another session"
        );
        assert!(app.queue_held);
        assert!(app.status.contains("another session"), "{}", app.status);
        app.overlay = Some(Overlay::Queue);
        let text = render(&app, 110, 30).lines.join("\n");
        assert!(text.contains("Queued prompts (10/10) — held"), "{text}");
        assert!(text.contains("other session"), "{text}");
        assert!(text.contains("queued 10 (held)"), "{text}");
        assert!(text.contains("/queue send-next"), "{text}");
    }

    #[test]
    fn queue_command_strict_remove_edit_clear() {
        let mut app = app_with_model();
        app.current_session = Some("s1".to_string());
        app.mode = Mode::Plan;
        app.running = true;
        type_text(&mut app, "alpha");
        app.handle_key(Key::Enter);
        type_text(&mut app, "beta");
        app.handle_key(Key::Enter);
        // send-next mid-turn refuses, text kept.
        type_text(&mut app, "/queue send-next");
        assert_eq!(app.handle_key(Key::Enter), Action::None);
        assert_eq!(app.composer, "/queue send-next");
        app.clear_composer();
        // Unknown verb refuses unrepeated, nothing changes.
        type_text(&mut app, "/queue frobnicate");
        app.handle_key(Key::Enter);
        assert!(app.status.contains("usage: /queue"), "{}", app.status);
        assert!(!app.status.contains("frobnicate"), "{}", app.status);
        assert_eq!(app.queue.len(), 2);
        app.clear_composer();
        // Out-of-range index refuses with the count named.
        type_text(&mut app, "/queue remove 9");
        app.handle_key(Key::Enter);
        assert!(app.status.contains("queue has 2"), "{}", app.status);
        app.clear_composer();
        type_text(&mut app, "/queue remove 1");
        app.handle_key(Key::Enter);
        assert_eq!(app.queue.len(), 1);
        assert_eq!(app.queue[0].prompt, "beta");
        // Edit restores text + captured Plan mode.
        app.mode = Mode::Build;
        type_text(&mut app, "/queue edit 1");
        app.handle_key(Key::Enter);
        assert_eq!(app.composer, "beta");
        assert_eq!(app.mode, Mode::Plan);
        assert!(app.queue.is_empty());
        app.clear_composer();
        type_text(&mut app, "/queue");
        app.handle_key(Key::Enter);
        assert_eq!(app.overlay, Some(Overlay::Queue));
        app.handle_key(Key::Esc);
        type_text(&mut app, "/queue clear");
        app.handle_key(Key::Enter);
        assert!(app.status.contains("already empty"), "{}", app.status);
    }

    fn app_with_mentions() -> App {
        let mut app = app_with_model();
        app.mention_agents = vec![
            ("task".to_string(), "Read-only subagent".to_string()),
            ("general".to_string(), "Full-access subagent".to_string()),
            ("explore".to_string(), "Read-only exploration".to_string()),
            ("scout".to_string(), "External research".to_string()),
            ("team/reviewer".to_string(), "Reviews diffs".to_string()),
        ];
        app.set_project_files(vec![
            "src/main.rs".to_string(),
            "src/lib.rs".to_string(),
            "docs/main-guide.md".to_string(),
            "README.md".to_string(),
            "docs/my notes.md".to_string(),
            "explore".to_string(),
        ]);
        app
    }

    #[test]
    fn mention_menu_ranks_agents_first_and_picks_file_and_agent() {
        let mut app = app_with_mentions();
        // Empty query: agents first (prefix rank, then name,
        // cap 4), then files (shortest first, cap 8).
        let items = app.mention_items("");
        assert_eq!(
            items.first(),
            Some(&MentionItem::Agent {
                name: "explore".to_string(),
                description: "Read-only exploration".to_string(),
            })
        );
        assert_eq!(
            items
                .iter()
                .filter(|i| matches!(i, MentionItem::Agent { .. }))
                .count(),
            MAX_MENTION_AGENTS
        );
        // Basename-prefix beats path substring for files.
        type_text(&mut app, "see @main");
        let menu = app.mention.clone().expect("menu opens on @token");
        assert_eq!(menu.query, "main");
        let items = app.mention_items(&menu.query);
        assert_eq!(
            items.first(),
            Some(&MentionItem::File {
                path: "src/main.rs".to_string()
            }),
            "{items:?}"
        );
        // Enter picks, inserting text only — nothing sent.
        assert_eq!(app.handle_key(Key::Enter), Action::None);
        assert_eq!(app.composer, "see @src/main.rs ");
        assert!(app.mention.is_none());
        assert!(app.entries.is_empty());
        // Agent pick: @exp filters to explore, Tab inserts it.
        app.clear_composer();
        type_text(&mut app, "@exp check the parser");
        // Cursor is past the token; move back into it.
        app.cursor = 4;
        app.refresh_mention();
        assert_eq!(app.mention.as_ref().map(|m| m.query.as_str()), Some("exp"));
        assert_eq!(app.handle_key(Key::Tab), Action::None);
        assert_eq!(app.composer, "@explore  check the parser");
        assert_eq!(app.mode, Mode::Build, "Tab picked, did not toggle mode");
    }

    #[test]
    fn mention_menu_keys_esc_tab_no_match_and_non_tokens() {
        let mut app = app_with_mentions();
        // Email and @@ open nothing (core parser positions).
        type_text(&mut app, "mail a@b.com and @@home");
        assert!(app.mention.is_none());
        app.clear_composer();
        // Esc closes the menu only — a running turn keeps
        // running, the text stays, and the same token stays
        // closed until edited.
        app.running = true;
        type_text(&mut app, "queue @src");
        assert!(app.mention.is_some());
        assert_eq!(app.handle_key(Key::Esc), Action::None);
        assert!(app.running, "Esc closed the menu, not the turn");
        assert!(app.mention.is_none());
        assert_eq!(app.composer, "queue @src");
        app.handle_key(Key::Left);
        app.handle_key(Key::Right);
        assert!(app.mention.is_none(), "dismissed token stays closed");
        type_text(&mut app, "/");
        assert!(app.mention.is_some(), "editing the query reopens");
        // ↑/↓ navigate with wrap instead of prompt history.
        let count = app.mention_items("src/").len();
        assert!(count > 1);
        app.handle_key(Key::Up);
        assert_eq!(app.mention.as_ref().unwrap().selected, count - 1);
        app.handle_key(Key::Down);
        assert_eq!(app.mention.as_ref().unwrap().selected, 0);
        app.running = false;
        // No match: Tab is a no-op (no mode flip), Enter
        // sends as typed.
        app.clear_composer();
        type_text(&mut app, "see @zzzz");
        assert!(app.mention.is_some());
        assert!(app.mention_items("zzzz").is_empty());
        assert_eq!(app.handle_key(Key::Tab), Action::None);
        assert_eq!(app.mode, Mode::Build);
        assert_eq!(app.composer, "see @zzzz");
        match app.handle_key(Key::Enter) {
            Action::Submit(request) => assert_eq!(request.prompt, "see @zzzz"),
            other => panic!("expected submit, got {other:?}"),
        }
        // History recall ending in a mention sends on Enter.
        app.running = false;
        app.handle_key(Key::Up);
        assert_eq!(app.composer, "see @zzzz");
        assert!(app.mention.is_none());
    }

    #[test]
    fn mention_pick_quotes_and_replaces_whole_token_and_renders() {
        let mut app = app_with_mentions();
        // Spaces need the quoted form.
        type_text(&mut app, "read @notes");
        assert_eq!(app.handle_key(Key::Enter), Action::None);
        assert_eq!(app.composer, "read @\"docs/my notes.md\" ");
        // A file sharing an agent's name quotes, so it
        // attaches the file instead of invoking the agent;
        // the agent row itself is listed first for @explore.
        app.clear_composer();
        type_text(&mut app, "@explore");
        let items = app.mention_items("explore");
        assert!(matches!(items.first(), Some(MentionItem::Agent { .. })));
        app.handle_key(Key::Down);
        assert_eq!(app.handle_key(Key::Enter), Action::None);
        assert_eq!(app.composer, "@\"explore\" ");
        // Picking mid-token replaces the whole token, no
        // suffix left behind.
        app.clear_composer();
        type_text(&mut app, "see @src/main.rs please");
        app.cursor = 8; // after "@src"
        app.refresh_mention();
        assert_eq!(app.handle_key(Key::Enter), Action::None);
        assert!(
            app.composer.starts_with("see @src/") && app.composer.ends_with(" please"),
            "{}",
            app.composer
        );
        assert!(!app.composer.contains("main.rs please"));
        // Unrepresentable / non-relative paths never list.
        app.set_project_files(vec![
            "ok.txt".to_string(),
            "bad\"quote.txt".to_string(),
            "bad\u{1b}[31m.txt".to_string(),
            "../escape.txt".to_string(),
            "/abs.txt".to_string(),
        ]);
        assert_eq!(app.project_files, vec!["ok.txt".to_string()]);
        // Render: popup above the composer, selected marked,
        // frame geometry unchanged at several sizes.
        let mut app = app_with_mentions();
        type_text(&mut app, "see @main");
        let frame = render(&app, 110, 30);
        assert_eq!(frame.lines.len(), 30);
        assert!(frame.lines.iter().all(|l| l.chars().count() == 110));
        let text = frame.lines.join("\n");
        assert!(text.contains("@ mention — ↑/↓ choose"), "{text}");
        assert!(text.contains("› @src/main.rs  file"), "{text}");
        assert!(text.contains("> see @main"), "{text}");
        assert!(frame.cursor.is_some());
        let small = render(&app, 40, 10);
        assert_eq!(small.lines.len(), 10);
        assert!(small.lines.join("\n").contains("@src/main.rs"));
        // Permission arrival closes the menu; picking never
        // answers the prompt.
        app.apply_event_line(
            r#"{"type":"permission_request","data":{"tool":"bash","arguments":{"command":"ls"}}}"#,
        );
        assert!(app.mention.is_none());
        assert!(matches!(app.overlay, Some(Overlay::Permission { .. })));
    }

    #[test]
    fn resource_picker_explicit_listing_insert_and_refusals() {
        // Round 392: nothing lists until Ctrl+R; the
        // listing is applied defensively; Enter inserts
        // text only; not-attachable rows refuse in place.
        let mut app = app_with_model();
        assert!(app.resources.is_empty() && !app.resources_loading);
        type_text(&mut app, "read @");
        assert!(
            app.resource_items("").is_empty(),
            "@ typing lists no MCP resources and connects nothing"
        );
        app.clear_composer();
        type_text(&mut app, "summarize");
        assert_eq!(app.handle_key(Key::Ctrl('r')), Action::LoadResources);
        assert!(app.resources_loading);
        assert!(matches!(app.overlay, Some(Overlay::Resources { .. })));
        let text = render(&app, 110, 30).lines.join("\n");
        assert!(text.contains("MCP resources"), "{text}");
        assert!(text.contains("because you asked"), "{text}");
        // A second ask while loading does not re-spawn.
        assert_eq!(app.handle_key(Key::Ctrl('r')), Action::None);
        app.apply_resources_json(
            r#"{"action":"resources","servers":[
              {"id":"docs","status":"ok","supports_resources":true,
               "resources":[
                 {"uri":"memo://parser-notes","name":"Parser notes","attachable":true},
                 {"uri":"urn:example:thing","name":"URN thing","attachable":false}],
               "resource_templates":[
                 {"uri_template":"memo://{id}","name":"Memo by id","attachable":true}],
               "error":null},
              {"id":"off","status":"skipped_disabled","supports_resources":false,
               "resources":[],"resource_templates":[],"error":null},
              {"id":"bad","status":"error","supports_resources":false,
               "resources":[],"resource_templates":[],"error":"boom"}]}"#,
        );
        assert!(!app.resources_loading);
        assert_eq!(app.resources.len(), 3);
        assert!(
            app.resources_note.contains("off: disabled"),
            "{}",
            app.resources_note
        );
        assert!(
            app.resources_note.contains("bad: listing failed"),
            "{}",
            app.resources_note
        );
        assert_eq!(app.resource_items("parser").len(), 1);
        let text = render(&app, 110, 30).lines.join("\n");
        assert!(text.contains("@docs:memo://parser-notes"), "{text}");
        assert!(text.contains("not attachable"), "{text}");
        // Enter inserts the token (with a separating
        // space), closes, sends nothing.
        app.handle_key(Key::Enter);
        assert_eq!(app.composer, "summarize @docs:memo://parser-notes ");
        assert!(app.overlay.is_none());
        assert!(app.status.contains("nothing read yet"), "{}", app.status);
        assert!(app.mention.is_none(), "inserted token opens no menu");
        // Template row inserts with the fill-in note.
        assert_eq!(app.handle_key(Key::Ctrl('r')), Action::LoadResources);
        app.apply_resources_json(
            r#"{"servers":[{"id":"docs","status":"ok","supports_resources":true,
               "resources":[],"resource_templates":[
                 {"uri_template":"memo://{id}","name":"Memo","attachable":true}],
               "error":null}]}"#,
        );
        app.handle_key(Key::Enter);
        assert!(
            app.composer.ends_with("@docs:memo://{id} "),
            "{}",
            app.composer
        );
        assert!(app.status.contains("fill in"), "{}", app.status);
        // Not-attachable refuses, picker stays, composer kept.
        let before = app.composer.clone();
        assert_eq!(app.handle_key(Key::Ctrl('r')), Action::LoadResources);
        app.apply_resources_json(
            r#"{"servers":[{"id":"docs","status":"ok","supports_resources":true,
               "resources":[{"uri":"urn:example:thing","name":"URN","attachable":true}],
               "resource_templates":[],"error":null}]}"#,
        );
        assert!(
            !app.resources[0].attachable,
            "attachable is re-verified, never trusted from the listing"
        );
        app.handle_key(Key::Enter);
        assert_eq!(app.composer, before);
        assert!(matches!(app.overlay, Some(Overlay::Resources { .. })));
        assert!(app.status.contains("nothing inserted"), "{}", app.status);
        app.handle_key(Key::Esc);
        // /resources is bare-only and strict, un-echoed.
        app.clear_composer();
        type_text(&mut app, "/resources frobnicate");
        assert_eq!(app.handle_key(Key::Enter), Action::None);
        assert_eq!(app.composer, "/resources frobnicate");
        assert!(app.status.contains("usage: /resources"), "{}", app.status);
        assert!(!app.status.contains("frobnicate"), "{}", app.status);
        app.clear_composer();
        type_text(&mut app, "/resources");
        assert_eq!(app.handle_key(Key::Enter), Action::LoadResources);
        // Unreadable listing output is a named failure.
        app.apply_resources_json("not json");
        assert!(app.status.contains("unreadable output"), "{}", app.status);
    }

    #[test]
    fn attach_picker_toggles_filters_caps_and_renders() {
        let mut app = app_with_mentions();
        app.set_project_files(vec![
            "src/main.rs".to_string(),
            "docs/guide.md".to_string(),
            "shot.png".to_string(),
        ]);
        app.handle_key(Key::Ctrl('f'));
        assert!(matches!(app.overlay, Some(Overlay::Attach { .. })));
        let text = render(&app, 110, 30).lines.join("\n");
        assert!(text.contains("Attach a project file"), "{text}");
        assert!(text.contains("shot.png  image?"), "{text}");
        // Filter, toggle on, toggle off, toggle on again.
        type_text(&mut app, "main");
        assert_eq!(app.attach_items("main"), vec!["src/main.rs".to_string()]);
        app.handle_key(Key::Enter);
        assert_eq!(app.attachments, vec!["src/main.rs".to_string()]);
        assert!(
            matches!(app.overlay, Some(Overlay::Attach { .. })),
            "picker stays open for more"
        );
        app.handle_key(Key::Enter);
        assert!(app.attachments.is_empty(), "Enter again detaches");
        app.handle_key(Key::Enter);
        app.handle_key(Key::Esc);
        assert!(app.overlay.is_none());
        assert!(
            app.status.contains("attached (1/16): src/main.rs"),
            "{}",
            app.status
        );
        let text = render(&app, 110, 30).lines.join("\n");
        assert!(text.contains("attached 1"), "{text}");
        // Cap: the 17th distinct file refuses by name.
        app.attachments = (0..MAX_ATTACHED_FILES)
            .map(|i| format!("f{i}.txt"))
            .collect();
        app.toggle_attach("one-more.txt");
        assert_eq!(app.attachments.len(), MAX_ATTACHED_FILES);
        assert!(app.status.contains("cap reached"), "{}", app.status);
        assert!(
            app.status.contains("one-more.txt not attached"),
            "{}",
            app.status
        );
    }

    #[test]
    fn attach_capture_submit_queue_args_and_edit_restore() {
        let mut app = app_with_mentions();
        app.current_session = Some("s1".to_string());
        app.attachments = vec!["docs/guide.md".to_string(), "shot.png".to_string()];
        type_text(&mut app, "explain these");
        let request = match app.handle_key(Key::Enter) {
            Action::Submit(request) => request,
            other => panic!("expected submit, got {other:?}"),
        };
        assert!(app.attachments.is_empty(), "pending cleared on submit");
        assert_eq!(
            app.entries.last().map(|e| e.text.as_str()),
            Some("explain these\n[attached: docs/guide.md, shot.png]")
        );
        let argv = chat_args_for(&request, "s1");
        let file_at = argv
            .iter()
            .position(|a| a == "--file=docs/guide.md")
            .unwrap();
        let model_at = argv.iter().position(|a| a == "experiential").unwrap();
        assert!(file_at < model_at, "{argv:?}");
        assert!(argv.contains(&"--file=shot.png".to_string()), "{argv:?}");
        assert_eq!(argv.last().map(String::as_str), Some("explain these"));
        // Queued prompts capture their files; staging more for
        // a later prompt does not change the queued entry, and
        // /queue edit merges both back under the cap.
        app.running = true;
        app.attachments = vec!["src/main.rs".to_string()];
        type_text(&mut app, "queued one");
        app.handle_key(Key::Enter);
        assert_eq!(app.queue[0].attachments, vec!["src/main.rs".to_string()]);
        assert!(app.attachments.is_empty());
        app.attachments = vec!["docs/guide.md".to_string()];
        type_text(&mut app, "/queue edit 1");
        app.handle_key(Key::Enter);
        assert_eq!(app.composer, "queued one");
        assert_eq!(
            app.attachments,
            vec!["src/main.rs".to_string(), "docs/guide.md".to_string()]
        );
        // No model: nothing sent, files stay staged.
        let mut bare = App::new("p".to_string());
        bare.attachments = vec!["a.txt".to_string()];
        type_text(&mut bare, "hello");
        assert_eq!(bare.handle_key(Key::Enter), Action::None);
        assert_eq!(bare.attachments, vec!["a.txt".to_string()]);
    }

    #[test]
    fn attach_command_strict_and_bound_elsewhere_refusal() {
        let mut app = app_with_mentions();
        app.attachments = vec!["a.txt".to_string(), "b.txt".to_string()];
        type_text(&mut app, "/attach status");
        app.handle_key(Key::Enter);
        assert!(
            app.status.contains("attached (2/16): a.txt, b.txt"),
            "{}",
            app.status
        );
        type_text(&mut app, "/attach remove 9");
        app.handle_key(Key::Enter);
        assert_eq!(app.composer, "/attach remove 9", "bad index keeps text");
        assert_eq!(app.attachments.len(), 2);
        app.clear_composer();
        type_text(&mut app, "/attach frobnicate");
        app.handle_key(Key::Enter);
        assert!(app.status.contains("usage: /attach"), "{}", app.status);
        assert!(!app.status.contains("frobnicate"), "{}", app.status);
        app.clear_composer();
        type_text(&mut app, "/attach remove 1");
        app.handle_key(Key::Enter);
        assert_eq!(app.attachments, vec!["b.txt".to_string()]);
        type_text(&mut app, "/attach clear");
        app.handle_key(Key::Enter);
        assert!(app.attachments.is_empty());
        // Bound to another folder: picker refuses, nothing
        // staged, typed command kept.
        app.launch_dir = "/work/here".to_string();
        app.current_project = Some("/work/elsewhere".to_string());
        app.handle_key(Key::Ctrl('f'));
        assert!(app.overlay.is_none());
        assert!(
            app.status.contains("bound to another folder"),
            "{}",
            app.status
        );
        type_text(&mut app, "/attach");
        app.handle_key(Key::Enter);
        assert_eq!(app.composer, "/attach");
        assert!(app.overlay.is_none());
        // Same folder (or unbound) opens.
        app.current_project = Some("/work/here".to_string());
        app.clear_composer();
        type_text(&mut app, "/attach");
        app.handle_key(Key::Enter);
        assert!(matches!(app.overlay, Some(Overlay::Attach { .. })));
    }

    #[test]
    fn wrap_line_breaks_on_words_and_hard_wraps() {
        assert_eq!(wrap_line("aa bb cc", 5), vec!["aa bb", "cc"]);
        assert_eq!(wrap_line("abcdefgh", 3), vec!["abc", "def", "gh"]);
        assert_eq!(wrap_line("a\n\nb", 10), vec!["a", "", "b"]);
    }
}
