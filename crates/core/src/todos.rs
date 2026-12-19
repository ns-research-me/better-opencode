//! Agent task list ("todos"): the `todo_write` / `todo_read` tools and
//! the shared store behind them.
//!
//! The model maintains one checklist per session: it replaces the whole
//! list with `todo_write` whenever the plan changes (the same shape as
//! Claude Code's TodoWrite / OpenCode's todowrite), and the UI renders
//! the list live. The store is shared (`Arc<TodoStore>`) between the
//! tool instances in a turn's registry and the shell, which persists
//! each update per session (see `SessionStore::set_todos`) and pushes
//! it to the UI through the store's change listener.
//!
//! Both tools declare themselves read-only: they mutate only this
//! in-memory checklist — no files, no processes, no remote state — so
//! plan mode may use them to lay out the plan it is proposing. The
//! permission defaults allow them without a prompt for the same reason.

use std::sync::{Arc, Mutex};

use anyhow::anyhow;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::tools::{Tool, ToolContext};

/// Most items one list may hold; a longer "plan" is a document, not a
/// checklist, and would swamp the panel and the model's context.
pub const MAX_TODOS: usize = 100;
/// Per-item content cap, in chars.
pub const MAX_TODO_CONTENT_CHARS: usize = 500;
/// Per-item id cap, in chars (round 352).
pub const MAX_TODO_ID_CHARS: usize = 128;

/// Round 352: checklist text is one line — control
/// characters (newlines included) refuse by field name
/// instead of breaking the panel/tool-output rendering
/// or smuggling extra checklist lines into it. Checked
/// at parse time only, so a persisted list written
/// before this rule still loads.
fn check_todo_text(text: &str, index: usize, field: &str) -> anyhow::Result<()> {
    if text.chars().any(char::is_control) {
        return Err(anyhow!(
            "todo item {} '{field}' must be one line without control characters",
            index + 1
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
    Pending,
    InProgress,
    Completed,
    Cancelled,
}

impl TodoStatus {
    /// Parse a model-supplied status, tolerating the spellings models
    /// actually emit (`in-progress`, `done`, `complete`, …). Unknown
    /// values are `None` so the tool can report them instead of
    /// silently guessing.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "pending" | "todo" | "not_started" | "queued" => Some(TodoStatus::Pending),
            "in_progress" | "inprogress" | "doing" | "active" | "started" => {
                Some(TodoStatus::InProgress)
            }
            "completed" | "complete" | "done" | "finished" => Some(TodoStatus::Completed),
            "cancelled" | "canceled" | "dropped" | "skipped" => Some(TodoStatus::Cancelled),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            TodoStatus::Pending => "pending",
            TodoStatus::InProgress => "in_progress",
            TodoStatus::Completed => "completed",
            TodoStatus::Cancelled => "cancelled",
        }
    }

    /// Checklist glyph for text rendering (tool output, CLI, export).
    pub fn glyph(&self) -> &'static str {
        match self {
            TodoStatus::Pending => "○",
            TodoStatus::InProgress => "◐",
            TodoStatus::Completed => "●",
            TodoStatus::Cancelled => "✕",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TodoPriority {
    Low,
    #[default]
    Medium,
    High,
}

impl TodoPriority {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Some(TodoPriority::Low),
            "medium" | "normal" => Some(TodoPriority::Medium),
            "high" | "urgent" => Some(TodoPriority::High),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            TodoPriority::Low => "low",
            TodoPriority::Medium => "medium",
            TodoPriority::High => "high",
        }
    }
}

/// One checklist item. `id` is stable within a list the model writes
/// (it may supply its own; missing/duplicate ids are re-assigned by
/// [`normalize_todos`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: String,
    pub content: String,
    pub status: TodoStatus,
    #[serde(default)]
    pub priority: TodoPriority,
}

impl TodoItem {
    pub fn new(content: impl Into<String>, status: TodoStatus) -> Self {
        Self {
            id: String::new(),
            content: content.into(),
            status,
            priority: TodoPriority::default(),
        }
    }
}

/// Validate and normalize a model-supplied list: trim content, drop
/// nothing silently (empty content is an error naming the item), cap
/// sizes, assign unique ids, and enforce at most one `in_progress`
/// item — the checklist means "what I am doing now", and two of those
/// is always a model mistake worth reporting back.
pub fn normalize_todos(items: Vec<TodoItem>) -> anyhow::Result<Vec<TodoItem>> {
    if items.len() > MAX_TODOS {
        return Err(anyhow!(
            "todo list has {} items; the maximum is {MAX_TODOS} — keep it a checklist, not a document",
            items.len()
        ));
    }
    let mut out: Vec<TodoItem> = Vec::with_capacity(items.len());
    let mut in_progress = 0usize;
    for (index, mut item) in items.into_iter().enumerate() {
        item.content = item.content.trim().to_string();
        if item.content.is_empty() {
            return Err(anyhow!("todo item {} has empty content", index + 1));
        }
        if item.content.chars().count() > MAX_TODO_CONTENT_CHARS {
            return Err(anyhow!(
                "todo item {} is longer than {MAX_TODO_CONTENT_CHARS} chars — shorten it to one line",
                index + 1
            ));
        }
        if item.status == TodoStatus::InProgress {
            in_progress += 1;
        }
        item.id = item.id.trim().to_string();
        if item.id.is_empty() || out.iter().any(|t: &TodoItem| t.id == item.id) {
            // Smallest unused todo-N, so ids stay short and stable-ish
            // across rewrites that keep item order.
            let mut n = index + 1;
            while out.iter().any(|t: &TodoItem| t.id == format!("todo-{n}")) {
                n += 1;
            }
            item.id = format!("todo-{n}");
        }
        out.push(item);
    }
    if in_progress > 1 {
        return Err(anyhow!(
            "{in_progress} todo items are marked in_progress; at most one item may be in progress at a time — mark the others pending or completed"
        ));
    }
    Ok(out)
}

/// Plain-text checklist, used as the `todo_write`/`todo_read` tool
/// result (so the model sees exactly what the user sees), in the CLI,
/// and in session exports.
pub fn render_todos(items: &[TodoItem]) -> String {
    if items.is_empty() {
        return "(task list is empty)".to_string();
    }
    let done = items
        .iter()
        .filter(|t| t.status == TodoStatus::Completed)
        .count();
    let mut out = format!("Tasks ({done}/{} done):", items.len());
    for item in items {
        out.push_str(&format!(
            "\n{} [{}] {}",
            item.status.glyph(),
            item.status.as_str(),
            item.content
        ));
        if item.priority == TodoPriority::High {
            out.push_str(" (high priority)");
        }
    }
    out
}

/// Parse the `todos` argument of `todo_write`. Accepts the documented
/// shape (`{"todos": [{content, status, priority?, id?}, …]}`) plus
/// the aliases models reach for (`items`, `text`/`title`/`task` for
/// content). Round 352: the shape is strict like the other tools —
/// unknown top-level/item keys, conflicting alias spellings and
/// non-string fields refuse by argument name with values never
/// echoed, instead of silently picking one list/content or dropping
/// a field; unknown status/priority values refuse un-echoed too.
/// Errors name the offending item/field so the model can fix the call.
pub fn parse_todo_args(args: &Value) -> anyhow::Result<Vec<TodoItem>> {
    let obj = args
        .as_object()
        .ok_or_else(|| anyhow!("todo_write arguments must be an object"))?;
    for key in obj.keys() {
        if !matches!(key.as_str(), "todos" | "items") {
            return Err(anyhow!(
                "todo_write: unknown argument '{key}' (only 'todos' is accepted)"
            ));
        }
    }
    let list = match (obj.get("todos"), obj.get("items")) {
        (Some(todos), Some(items)) => {
            if todos != items {
                return Err(anyhow!(
                    "todo_write: 'todos' and 'items' disagree; send one list"
                ));
            }
            todos
        }
        (Some(todos), None) => todos,
        (None, Some(items)) => items,
        (None, None) => {
            return Err(anyhow!(
                "missing required argument 'todos' (an array of items)"
            ))
        }
    };
    let list = list
        .as_array()
        .ok_or_else(|| anyhow!("argument 'todos' must be an array"))?;
    let mut items = Vec::with_capacity(list.len());
    for (index, entry) in list.iter().enumerate() {
        // A bare string is a pending item with that content.
        if let Some(text) = entry.as_str() {
            check_todo_text(text, index, "content")?;
            items.push(TodoItem::new(text, TodoStatus::Pending));
            continue;
        }
        let entry_obj = entry.as_object().ok_or_else(|| {
            anyhow!(
                "todo item {} must be an object (or a bare string)",
                index + 1
            )
        })?;
        for key in entry_obj.keys() {
            if !matches!(
                key.as_str(),
                "content" | "text" | "title" | "task" | "status" | "priority" | "id"
            ) {
                return Err(anyhow!(
                    "todo item {}: unknown key '{key}' (content, status, priority, id)",
                    index + 1
                ));
            }
        }
        // Content aliases must agree when several are sent;
        // a non-string alias refuses instead of being
        // skipped for a later spelling.
        let mut content: Option<&str> = None;
        for key in ["content", "text", "title", "task"] {
            match entry.get(key) {
                None => {}
                Some(Value::String(text)) => match content {
                    None => content = Some(text),
                    Some(seen) if seen != text => {
                        return Err(anyhow!(
                            "todo item {}: content spellings disagree; send one 'content'",
                            index + 1
                        ))
                    }
                    Some(_) => {}
                },
                Some(_) => return Err(anyhow!("todo item {} '{key}' must be a string", index + 1)),
            }
        }
        let content =
            content.ok_or_else(|| anyhow!("todo item {} needs a string 'content'", index + 1))?;
        check_todo_text(content, index, "content")?;
        let status = match entry.get("status") {
            None => TodoStatus::Pending,
            Some(Value::String(raw)) => TodoStatus::parse(raw).ok_or_else(|| {
                anyhow!(
                    "todo item {} has an unknown status; use pending, in_progress, completed or cancelled",
                    index + 1
                )
            })?,
            Some(_) => {
                return Err(anyhow!(
                    "todo item {} 'status' must be a string",
                    index + 1
                ))
            }
        };
        let priority = match entry.get("priority") {
            None => TodoPriority::default(),
            Some(Value::String(raw)) => TodoPriority::parse(raw).ok_or_else(|| {
                anyhow!(
                    "todo item {} has an unknown priority; use low, medium or high",
                    index + 1
                )
            })?,
            Some(_) => {
                return Err(anyhow!(
                    "todo item {} 'priority' must be a string",
                    index + 1
                ))
            }
        };
        let id = match entry.get("id") {
            None => String::new(),
            Some(Value::String(id)) => {
                check_todo_text(id, index, "id")?;
                if id.chars().count() > MAX_TODO_ID_CHARS {
                    return Err(anyhow!(
                        "todo item {} 'id' is longer than {MAX_TODO_ID_CHARS} chars",
                        index + 1
                    ));
                }
                id.clone()
            }
            Some(_) => return Err(anyhow!("todo item {} 'id' must be a string", index + 1)),
        };
        items.push(TodoItem {
            id,
            content: content.to_string(),
            status,
            priority,
        });
    }
    normalize_todos(items)
}

/// Change listener: called with the full new list after every
/// successful [`TodoStore::replace`]. The shell uses it to persist the
/// list per session and push it to the UI live.
pub type TodoListener = Arc<dyn Fn(Vec<TodoItem>) + Send + Sync>;

/// Shared, thread-safe task list for one session.
pub struct TodoStore {
    items: Mutex<Vec<TodoItem>>,
    listener: Mutex<Option<TodoListener>>,
}

impl std::fmt::Debug for TodoStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TodoStore")
            .field("items", &self.items())
            .finish_non_exhaustive()
    }
}

impl Default for TodoStore {
    fn default() -> Self {
        Self::new()
    }
}

impl TodoStore {
    pub fn new() -> Self {
        Self {
            items: Mutex::new(Vec::new()),
            listener: Mutex::new(None),
        }
    }

    /// Store pre-loaded with a persisted list (normalized; an invalid
    /// stored list is dropped to empty rather than failing the turn —
    /// it can only be invalid if something outside this code wrote it).
    pub fn with_items(items: Vec<TodoItem>) -> Self {
        let store = Self::new();
        if let Ok(items) = normalize_todos(items) {
            *store.lock_items() = items;
        }
        store
    }

    fn lock_items(&self) -> std::sync::MutexGuard<'_, Vec<TodoItem>> {
        self.items.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn items(&self) -> Vec<TodoItem> {
        self.lock_items().clone()
    }

    pub fn is_empty(&self) -> bool {
        self.lock_items().is_empty()
    }

    /// Install/replace the change listener (shell: persist + emit).
    pub fn set_listener(&self, listener: Option<TodoListener>) {
        *self.listener.lock().unwrap_or_else(|e| e.into_inner()) = listener;
    }

    /// Replace the whole list (validated). On success the listener
    /// fires with the stored list; on a validation error nothing
    /// changes and the error is the model's to fix.
    pub fn replace(&self, items: Vec<TodoItem>) -> anyhow::Result<Vec<TodoItem>> {
        let items = normalize_todos(items)?;
        *self.lock_items() = items.clone();
        let listener = self
            .listener
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(listener) = listener {
            listener(items.clone());
        }
        Ok(items)
    }

    /// Replace without firing the listener (loading persisted state).
    pub fn load(&self, items: Vec<TodoItem>) {
        if let Ok(items) = normalize_todos(items) {
            *self.lock_items() = items;
        }
    }

    pub fn clear(&self) {
        let _ = self.replace(Vec::new());
    }
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

/// `todo_write`: replace the session task list.
pub struct TodoWriteTool {
    store: Arc<TodoStore>,
}

impl TodoWriteTool {
    pub fn new(store: Arc<TodoStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for TodoWriteTool {
    fn name(&self) -> &str {
        "todo_write"
    }
    fn read_only(&self) -> bool {
        // Mutates only the in-memory checklist (see module docs).
        true
    }
    fn description(&self) -> &str {
        "Replace the session task list shown to the user. Use it for any multi-step \
         task: write the full list up front, keep exactly one item in_progress, and \
         rewrite the whole list as items complete. Each item: content (one line), \
         status (pending | in_progress | completed | cancelled), optional priority \
         (low | medium | high). Send an empty array to clear the list. \
         Unknown or conflicting arguments refuse by name."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "todos": {
                    "type": "array",
                    "description": "The complete task list (replaces the previous one)",
                    "items": {
                        "type": "object",
                        "properties": {
                            "content": {"type": "string", "description": "One-line task description"},
                            "status": {"type": "string", "enum": ["pending", "in_progress", "completed", "cancelled"]},
                            "priority": {"type": "string", "enum": ["low", "medium", "high"]},
                            "id": {"type": "string", "description": "Optional stable id"}
                        },
                        "required": ["content", "status"]
                    }
                }
            },
            "required": ["todos"]
        })
    }
    async fn execute(&self, _ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        let items = parse_todo_args(args)?;
        let stored = self.store.replace(items)?;
        Ok(render_todos(&stored))
    }
}

/// `todo_read`: current session task list.
pub struct TodoReadTool {
    store: Arc<TodoStore>,
}

impl TodoReadTool {
    pub fn new(store: Arc<TodoStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for TodoReadTool {
    fn name(&self) -> &str {
        "todo_read"
    }
    fn read_only(&self) -> bool {
        true
    }
    fn description(&self) -> &str {
        "Read the current session task list (as last written with todo_write)."
    }
    fn parameters_schema(&self) -> Value {
        json!({"type": "object", "properties": {}})
    }
    async fn execute(&self, _ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 352: no arguments exist; unknown ones
        // refuse by name instead of being ignored.
        match args.as_object() {
            Some(obj) if obj.is_empty() => Ok(render_todos(&self.store.items())),
            Some(obj) => Err(anyhow!(
                "todo_read: unknown argument '{}' (it takes no arguments)",
                obj.keys().next().map(String::as_str).unwrap_or_default()
            )),
            None => Err(anyhow!("todo_read arguments must be an object")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn item(content: &str, status: TodoStatus) -> TodoItem {
        TodoItem::new(content, status)
    }

    #[test]
    fn normalize_assigns_unique_ids_and_trims() {
        let items = normalize_todos(vec![
            item("  first  ", TodoStatus::Completed),
            item("second", TodoStatus::InProgress),
            TodoItem {
                id: "todo-2".into(),
                ..item("third", TodoStatus::Pending)
            },
            TodoItem {
                id: "custom".into(),
                ..item("fourth", TodoStatus::Pending)
            },
        ])
        .unwrap();
        assert_eq!(items[0].content, "first");
        let ids: Vec<&str> = items.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["todo-1", "todo-2", "todo-3", "custom"]);
    }

    #[test]
    fn normalize_rejects_empty_long_and_two_in_progress() {
        assert!(normalize_todos(vec![item("  ", TodoStatus::Pending)]).is_err());
        let long = "x".repeat(MAX_TODO_CONTENT_CHARS + 1);
        assert!(normalize_todos(vec![item(&long, TodoStatus::Pending)]).is_err());
        let err = normalize_todos(vec![
            item("a", TodoStatus::InProgress),
            item("b", TodoStatus::InProgress),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("at most one"), "{err}");
        let many: Vec<TodoItem> = (0..=MAX_TODOS)
            .map(|i| item(&format!("t{i}"), TodoStatus::Pending))
            .collect();
        assert!(normalize_todos(many).is_err());
        // Empty list is valid (clears).
        assert!(normalize_todos(vec![]).unwrap().is_empty());
    }

    #[test]
    fn parse_args_accepts_aliases_and_reports_bad_values() {
        let items = parse_todo_args(&json!({"todos": [
            {"content": "inspect", "status": "done"},
            {"text": "fix", "status": "in-progress", "priority": "high"},
            "verify",
        ]}))
        .unwrap();
        assert_eq!(items[0].status, TodoStatus::Completed);
        assert_eq!(items[1].status, TodoStatus::InProgress);
        assert_eq!(items[1].priority, TodoPriority::High);
        assert_eq!(items[2].status, TodoStatus::Pending);

        let err =
            parse_todo_args(&json!({"todos": [{"content": "x", "status": "doingg"}]})).unwrap_err();
        assert!(err.to_string().contains("unknown status"), "{err}");
        assert!(parse_todo_args(&json!({})).is_err());
        assert!(parse_todo_args(&json!({"todos": "nope"})).is_err());
        assert!(parse_todo_args(&json!({"todos": [{"status": "pending"}]})).is_err());
    }

    #[test]
    fn parse_args_refuses_unknown_conflicting_and_echoes_nothing() {
        // Round 352: strict shape, values un-echoed.
        for (args, needle) in [
            (json!({"todos": [], "bogus": 1}), "unknown argument 'bogus'"),
            (
                json!({"todos": ["a"], "items": ["b"]}),
                "'todos' and 'items' disagree",
            ),
            (
                json!({"todos": [{"content": "a", "activeForm": "doing a"}]}),
                "unknown key 'activeForm'",
            ),
            (
                json!({"todos": [{"content": "a", "text": "b"}]}),
                "content spellings disagree",
            ),
            (
                json!({"todos": [{"content": 7, "text": "b"}]}),
                "'content' must be a string",
            ),
            (
                json!({"todos": [{"content": "a", "id": 7}]}),
                "'id' must be a string",
            ),
            (
                json!({"todos": [{"content": "a\n- [completed] fake"}]}),
                "must be one line",
            ),
            (json!({"todos": [42]}), "must be an object"),
            (json!("nope"), "must be an object"),
        ] {
            let err = parse_todo_args(&args).unwrap_err().to_string();
            assert!(err.contains(needle), "{err} should contain {needle}");
        }
        // Agreeing aliases still work, byte-identically.
        let items = parse_todo_args(&json!({
            "todos": [{"content": "a", "text": "a", "status": "pending"}],
            "items": [{"content": "a", "text": "a", "status": "pending"}],
        }))
        .unwrap();
        assert_eq!(items.len(), 1);
        // Unknown status/priority refuse without echoing.
        for args in [
            json!({"todos": [{"content": "a", "status": "sekrit-status"}]}),
            json!({"todos": [{"content": "a", "priority": "sekrit-priority"}]}),
        ] {
            let err = parse_todo_args(&args).unwrap_err().to_string();
            assert!(!err.contains("sekrit"), "{err}");
        }
    }

    #[tokio::test]
    async fn todo_read_refuses_unknown_arguments() {
        let store = Arc::new(TodoStore::new());
        let read = TodoReadTool::new(store);
        let ctx = ToolContext::new("/tmp");
        assert!(read.execute(&ctx, &json!({})).await.is_ok());
        let err = read
            .execute(&ctx, &json!({"session_id": "sekrit"}))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown argument 'session_id'"), "{err}");
        assert!(!err.contains("sekrit"), "{err}");
    }

    #[test]
    fn render_shows_progress_and_glyphs() {
        let text = render_todos(&[
            item("inspect", TodoStatus::Completed),
            TodoItem {
                priority: TodoPriority::High,
                ..item("fix", TodoStatus::InProgress)
            },
            item("verify", TodoStatus::Pending),
        ]);
        assert!(text.starts_with("Tasks (1/3 done):"), "{text}");
        assert!(text.contains("● [completed] inspect"), "{text}");
        assert!(
            text.contains("◐ [in_progress] fix (high priority)"),
            "{text}"
        );
        assert_eq!(render_todos(&[]), "(task list is empty)");
    }

    #[tokio::test]
    async fn tools_write_read_and_listener_fires() {
        let store = Arc::new(TodoStore::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(Mutex::new(Vec::new()));
        {
            let calls = calls.clone();
            let seen = seen.clone();
            store.set_listener(Some(Arc::new(move |items| {
                calls.fetch_add(1, Ordering::SeqCst);
                *seen.lock().unwrap() = items;
            })));
        }
        let ctx = ToolContext::new("/tmp");
        let write = TodoWriteTool::new(store.clone());
        let read = TodoReadTool::new(store.clone());
        assert!(write.read_only() && read.read_only());

        let out = write
            .execute(
                &ctx,
                &json!({"todos": [
                    {"content": "a", "status": "in_progress"},
                    {"content": "b", "status": "pending"},
                ]}),
            )
            .await
            .unwrap();
        assert!(out.contains("Tasks (0/2 done)"), "{out}");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(seen.lock().unwrap().len(), 2);
        assert_eq!(read.execute(&ctx, &json!({})).await.unwrap(), out);

        // A rejected write changes nothing and does not fire.
        assert!(write
            .execute(
                &ctx,
                &json!({"todos": [
                    {"content": "a", "status": "in_progress"},
                    {"content": "b", "status": "in_progress"},
                ]}),
            )
            .await
            .is_err());
        assert_eq!(store.items().len(), 2);
        assert_eq!(store.items()[1].status, TodoStatus::Pending);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Serde shape the UI consumes.
        let value = serde_json::to_value(&store.items()[0]).unwrap();
        assert_eq!(value["status"], "in_progress");
        assert_eq!(value["priority"], "medium");
        assert_eq!(value["content"], "a");
    }
}
