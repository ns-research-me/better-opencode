//! `apply_patch` tool (round 243, OpenCode parity row 27).
//!
//! OpenCode offers `apply_patch({ patchText })` (in place of
//! `write`/`edit` for some model families) taking the
//! file-oriented patch envelope:
//!
//! ```text
//! *** Begin Patch
//! *** Add File: hello.txt
//! +Hello world
//! *** Update File: src/app.py
//! *** Move to: src/main.py
//! @@ def greet():
//!  context
//! -old
//! +new
//! *** Delete File: obsolete.txt
//! *** End Patch
//! ```
//!
//! Here it is offered beside `write_file`/`edit_file` (a stated
//! deviation: no model-family tool swapping). Safety shape:
//!
//! * The whole patch is parsed and every hunk is matched
//!   against the current file contents **before anything is
//!   written** — one bad hunk, missing file, duplicate target
//!   or escaping path refuses the whole patch with nothing
//!   changed. A write failure mid-apply rolls the already
//!   written files back to their before-contents (best effort,
//!   reported either way).
//! * Matching is exact (context/removed lines must match
//!   verbatim, in order, after the previous hunk; an `@@`
//!   locator must name an exact line). No fuzzy matching: a
//!   patch that does not match is refused, never guessed.
//! * Every path goes through the same project-root sandbox as
//!   `read_file`/`write_file` (`..`/absolute/symlink escapes
//!   refuse), an Add never overwrites, a Move destination must
//!   not exist, and no path may be named twice in one patch.
//! * Mutations capture undo snapshots and run the configured
//!   formatter exactly like `write_file`/`edit_file` (per file;
//!   a multi-file patch is several undo steps, newest first).
//! * Not read-only: plan mode and subagent children never get
//!   it, and the permission gate knows it as `edit` (the
//!   existing OpenCode alias), with the detail naming the
//!   files touched — never the patch body.
//! * Caps: patch size, file count and line count are bounded
//!   so a runaway model cannot hand the tool megabytes.

use crate::tools::{refuse_unknown_args, Tool, ToolContext};
use anyhow::{anyhow, Context};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Largest patch text accepted (bytes).
pub const MAX_PATCH_BYTES: usize = 1_000_000;
/// Most file sections in one patch.
pub const MAX_PATCH_FILES: usize = 64;
/// Most lines in one patch.
pub const MAX_PATCH_LINES: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
enum PatchOp {
    Add {
        path: String,
        lines: Vec<String>,
    },
    Delete {
        path: String,
    },
    Update {
        path: String,
        move_to: Option<String>,
        hunks: Vec<Hunk>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hunk {
    /// Text after `@@`: an exact line above the change, if given.
    locator: Option<String>,
    /// Context + removed lines, in order (what must match).
    old: Vec<String>,
    /// Context + added lines, in order (what replaces `old`).
    new: Vec<String>,
    /// `*** End of File`: the hunk must match at end of file.
    end_of_file: bool,
}

impl PatchOp {
    fn path(&self) -> &str {
        match self {
            PatchOp::Add { path, .. } | PatchOp::Delete { path } | PatchOp::Update { path, .. } => {
                path
            }
        }
    }
}

/// File paths a patch names (section headers + move
/// destinations), in order, deduplicated. Header-only scan —
/// used for the permission detail and the shell's diff capture,
/// where the patch body must never be shown or trusted. A
/// malformed patch yields whatever headers were readable; the
/// tool itself re-parses strictly before writing anything.
pub fn patch_paths(patch_text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in patch_text.lines().take(MAX_PATCH_LINES) {
        let line = raw.trim_end_matches('\r');
        for prefix in [
            "*** Add File: ",
            "*** Update File: ",
            "*** Delete File: ",
            "*** Move to: ",
        ] {
            if let Some(path) = line.strip_prefix(prefix) {
                let path = path.trim();
                if !path.is_empty()
                    && path.len() <= 512
                    && !path.chars().any(char::is_control)
                    && !out.iter().any(|seen| seen == path)
                {
                    out.push(path.to_string());
                }
            }
        }
        if out.len() >= MAX_PATCH_FILES * 2 {
            break;
        }
    }
    out
}

fn usable_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && !path.chars().any(char::is_control)
        && path.trim() == path
}

/// Parse the envelope strictly. Errors name the line number
/// and the problem, never echoing patch content (it can carry
/// file contents the user has not approved showing anywhere).
fn parse_patch(patch_text: &str) -> anyhow::Result<Vec<PatchOp>> {
    if patch_text.len() > MAX_PATCH_BYTES {
        return Err(anyhow!(
            "patch is {} bytes; the limit is {MAX_PATCH_BYTES} — split it into smaller patches",
            patch_text.len()
        ));
    }
    let text = patch_text.strip_prefix('\u{feff}').unwrap_or(patch_text);
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    if lines.len() > MAX_PATCH_LINES {
        return Err(anyhow!(
            "patch has {} lines; the limit is {MAX_PATCH_LINES} — split it into smaller patches",
            lines.len()
        ));
    }
    let mut i = 0usize;
    let skip_blank = |i: &mut usize| {
        while *i < lines.len() && lines[*i].trim().is_empty() {
            *i += 1;
        }
    };
    skip_blank(&mut i);
    if i >= lines.len() || lines[i].trim_end() != "*** Begin Patch" {
        return Err(anyhow!(
            "patch must start with '*** Begin Patch' (line {})",
            i + 1
        ));
    }
    i += 1;
    let mut ops: Vec<PatchOp> = Vec::new();
    loop {
        skip_blank(&mut i);
        if i >= lines.len() {
            return Err(anyhow!("patch is missing '*** End Patch'"));
        }
        let line = lines[i].trim_end();
        if line == "*** End Patch" {
            i += 1;
            break;
        }
        if ops.len() >= MAX_PATCH_FILES {
            return Err(anyhow!(
                "patch names more than {MAX_PATCH_FILES} files — split it into smaller patches"
            ));
        }
        if let Some(path) = line.strip_prefix("*** Add File: ") {
            let path = path.trim();
            if !usable_path(path) {
                return Err(anyhow!("line {}: unusable Add File path", i + 1));
            }
            i += 1;
            let mut added: Vec<String> = Vec::new();
            while i < lines.len() {
                let body = lines[i];
                if body.starts_with("*** ") {
                    break;
                }
                match body.strip_prefix('+') {
                    Some(content) => added.push(content.to_string()),
                    None => {
                        return Err(anyhow!(
                            "line {}: Add File lines must start with '+'",
                            i + 1
                        ))
                    }
                }
                i += 1;
            }
            ops.push(PatchOp::Add {
                path: path.to_string(),
                lines: added,
            });
        } else if let Some(path) = line.strip_prefix("*** Delete File: ") {
            let path = path.trim();
            if !usable_path(path) {
                return Err(anyhow!("line {}: unusable Delete File path", i + 1));
            }
            i += 1;
            ops.push(PatchOp::Delete {
                path: path.to_string(),
            });
        } else if let Some(path) = line.strip_prefix("*** Update File: ") {
            let path = path.trim();
            if !usable_path(path) {
                return Err(anyhow!("line {}: unusable Update File path", i + 1));
            }
            i += 1;
            let mut move_to: Option<String> = None;
            if i < lines.len() {
                if let Some(dest) = lines[i].trim_end().strip_prefix("*** Move to: ") {
                    let dest = dest.trim();
                    if !usable_path(dest) {
                        return Err(anyhow!("line {}: unusable Move to path", i + 1));
                    }
                    move_to = Some(dest.to_string());
                    i += 1;
                }
            }
            let mut hunks: Vec<Hunk> = Vec::new();
            while i < lines.len() {
                let head = lines[i].trim_end();
                if head.starts_with("*** ") {
                    break;
                }
                if !head.starts_with("@@") {
                    return Err(anyhow!(
                        "line {}: Update File hunks must start with '@@'",
                        i + 1
                    ));
                }
                let locator = head[2..].trim();
                let locator = if locator.is_empty() {
                    None
                } else {
                    Some(locator.to_string())
                };
                i += 1;
                let mut hunk = Hunk {
                    locator,
                    old: Vec::new(),
                    new: Vec::new(),
                    end_of_file: false,
                };
                while i < lines.len() {
                    let body = lines[i];
                    if body.trim_end() == "*** End of File" {
                        hunk.end_of_file = true;
                        i += 1;
                        break;
                    }
                    if body.starts_with("*** ") || body.trim_end().starts_with("@@") {
                        break;
                    }
                    if body.is_empty() {
                        // A bare empty line is an empty context line
                        // (models routinely drop the leading space).
                        hunk.old.push(String::new());
                        hunk.new.push(String::new());
                    } else if let Some(content) = body.strip_prefix(' ') {
                        hunk.old.push(content.to_string());
                        hunk.new.push(content.to_string());
                    } else if let Some(content) = body.strip_prefix('-') {
                        hunk.old.push(content.to_string());
                    } else if let Some(content) = body.strip_prefix('+') {
                        hunk.new.push(content.to_string());
                    } else {
                        return Err(anyhow!(
                            "line {}: hunk lines must start with ' ', '-' or '+'",
                            i + 1
                        ));
                    }
                    i += 1;
                }
                if hunk.old.is_empty() && hunk.new.is_empty() {
                    return Err(anyhow!(
                        "Update File {path}: a hunk has no lines — remove it or add context"
                    ));
                }
                hunks.push(hunk);
            }
            if hunks.is_empty() && move_to.is_none() {
                return Err(anyhow!(
                    "Update File {path}: no hunks and no '*** Move to:' — nothing to do"
                ));
            }
            ops.push(PatchOp::Update {
                path: path.to_string(),
                move_to,
                hunks,
            });
        } else {
            return Err(anyhow!(
                "line {}: expected '*** Add File:', '*** Update File:', \
                 '*** Delete File:' or '*** End Patch'",
                i + 1
            ));
        }
    }
    skip_blank(&mut i);
    if i < lines.len() {
        return Err(anyhow!(
            "line {}: content after '*** End Patch' is not part of the patch",
            i + 1
        ));
    }
    if ops.is_empty() {
        return Err(anyhow!("patch has no file sections — nothing to do"));
    }
    // No path may be named twice (as a source or a move
    // destination): sequential same-file sections would make
    // "validate everything first" and rollback ambiguous.
    let mut seen: Vec<&str> = Vec::new();
    for op in &ops {
        let mut names = vec![op.path()];
        if let PatchOp::Update {
            move_to: Some(dest),
            ..
        } = op
        {
            names.push(dest.as_str());
        }
        for name in names {
            if seen.contains(&name) {
                return Err(anyhow!(
                    "patch names {name} more than once — combine its sections into one"
                ));
            }
            seen.push(name);
        }
    }
    Ok(ops)
}

/// Apply `hunks` to `content` exactly, or refuse naming the
/// hunk. The file's newline style (CRLF vs LF) and final-newline
/// presence are preserved.
fn apply_hunks(path: &str, content: &str, hunks: &[Hunk]) -> anyhow::Result<String> {
    let crlf = content.contains("\r\n");
    let final_newline = content.ends_with('\n');
    let mut lines: Vec<String> = content
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();
    let mut cursor = 0usize;
    for (index, hunk) in hunks.iter().enumerate() {
        let mut search_from = cursor;
        if let Some(locator) = &hunk.locator {
            match lines[search_from..]
                .iter()
                .position(|line| line.trim() == locator.as_str())
            {
                Some(offset) => search_from += offset,
                None => {
                    return Err(anyhow!(
                        "Update File {path}: hunk {} locator line not found after the \
                         previous hunk — re-read the file and re-issue the patch",
                        index + 1
                    ))
                }
            }
        }
        let start = if hunk.old.is_empty() {
            // Pure addition: after the locator line, at the cursor,
            // or at end of file when marked.
            if hunk.end_of_file {
                lines.len()
            } else if hunk.locator.is_some() {
                search_from + 1
            } else {
                search_from
            }
        } else if hunk.end_of_file {
            let start = lines.len().checked_sub(hunk.old.len()).ok_or_else(|| {
                anyhow!(
                    "Update File {path}: hunk {} does not match at end of file",
                    index + 1
                )
            })?;
            if start < search_from || lines[start..] != hunk.old[..] {
                return Err(anyhow!(
                    "Update File {path}: hunk {} does not match at end of file — \
                     re-read the file and re-issue the patch",
                    index + 1
                ));
            }
            start
        } else {
            match (search_from..=lines.len().saturating_sub(hunk.old.len()))
                .find(|&at| lines[at..at + hunk.old.len()] == hunk.old[..])
            {
                Some(at) => at,
                None => {
                    return Err(anyhow!(
                        "Update File {path}: hunk {} context does not match the file \
                         (exact match required) — re-read the file and re-issue the patch",
                        index + 1
                    ))
                }
            }
        };
        let new_len = hunk.new.len();
        lines.splice(start..start + hunk.old.len(), hunk.new.iter().cloned());
        cursor = start + new_len;
    }
    let newline = if crlf { "\r\n" } else { "\n" };
    let mut out = lines.join(newline);
    if final_newline && !out.is_empty() {
        out.push_str(newline);
    }
    Ok(out)
}

/// One planned file change, fully validated before any write.
struct Planned {
    /// Display path (root-relative, `/`-separated).
    rel: String,
    abs: PathBuf,
    /// Contents before (`None` = did not exist).
    before: Option<String>,
    /// Contents after (`None` = deleted / moved away).
    after: Option<String>,
    /// Report verb: added / updated / deleted / moved.
    verb: &'static str,
}

pub struct ApplyPatchTool;

#[async_trait]
impl Tool for ApplyPatchTool {
    fn name(&self) -> &str {
        "apply_patch"
    }
    fn description(&self) -> &str {
        "Apply a multi-file patch in the *** Begin Patch / *** End Patch envelope. \
         Sections: '*** Add File: <path>' (every following line starts with '+'), \
         '*** Update File: <path>' with '@@' hunks (lines start with ' ' context, \
         '-' removed, '+' added; optional '*** Move to: <path>' right after the \
         header renames, '*** End of File' anchors a hunk at end of file), and \
         '*** Delete File: <path>'. Context must match exactly. The whole patch is \
         validated before anything is written: one bad hunk refuses everything."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "patchText": {"type": "string", "description": "The patch envelope text (*** Begin Patch … *** End Patch)"}
            },
            "required": ["patchText"]
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 353: strict shape — unknown keys
        // refuse by name, a non-string spelling
        // refuses instead of falling through to
        // the other spelling, and disagreeing
        // `patchText`/`patch` refuse instead of
        // silently applying one of them (the
        // gate detail names both patches' paths,
        // so an approval never covers a patch
        // that then runs different text).
        // Agreeing spellings apply exactly as
        // before; nothing is written on refusal.
        refuse_unknown_args("apply_patch", args, &["patchText", "patch"])?;
        let patch_text = match (args.get("patchText"), args.get("patch")) {
            (Some(Value::String(text)), Some(Value::String(other))) => {
                if text != other {
                    return Err(anyhow!(
                        "conflicting arguments 'patchText' and 'patch': give only one spelling"
                    ));
                }
                text.as_str()
            }
            (Some(Value::String(text)), None) => text.as_str(),
            (None, Some(Value::String(text))) => text.as_str(),
            (Some(_), _) => {
                return Err(anyhow!("argument 'patchText' must be a string"));
            }
            (None, Some(_)) => {
                return Err(anyhow!("argument 'patch' must be a string"));
            }
            (None, None) => {
                return Err(anyhow!("missing required string argument 'patchText'"));
            }
        };
        let ops = parse_patch(patch_text)?;

        // ---- Validate everything, write nothing yet. ----
        let mut planned: Vec<Planned> = Vec::new();
        for op in &ops {
            match op {
                PatchOp::Add { path, lines } => {
                    let abs = ctx.resolve(path)?;
                    if abs.symlink_metadata().is_ok() {
                        return Err(anyhow!(
                            "Add File {path}: already exists — use Update File, or Delete it first"
                        ));
                    }
                    let after = if lines.is_empty() {
                        String::new()
                    } else {
                        format!("{}\n", lines.join("\n"))
                    };
                    planned.push(Planned {
                        rel: ctx.relative(&abs),
                        abs,
                        before: None,
                        after: Some(after),
                        verb: "added",
                    });
                }
                PatchOp::Delete { path } => {
                    let abs = ctx.resolve(path)?;
                    let meta = abs
                        .symlink_metadata()
                        .map_err(|_| anyhow!("Delete File {path}: does not exist"))?;
                    if meta.is_dir() {
                        return Err(anyhow!(
                            "Delete File {path}: is a directory — patches delete files only"
                        ));
                    }
                    // Non-UTF-8 files may be deleted; the snapshot
                    // then records nothing and the report says so.
                    let before = std::fs::read_to_string(&abs).ok();
                    planned.push(Planned {
                        rel: ctx.relative(&abs),
                        abs,
                        before,
                        after: None,
                        verb: "deleted",
                    });
                }
                PatchOp::Update {
                    path,
                    move_to,
                    hunks,
                } => {
                    let abs = ctx.resolve(path)?;
                    let meta = abs
                        .symlink_metadata()
                        .map_err(|_| anyhow!("Update File {path}: does not exist"))?;
                    if meta.is_dir() {
                        return Err(anyhow!(
                            "Update File {path}: is a directory — patches update files only"
                        ));
                    }
                    crate::tools::ensure_text_file_size(&abs, &format!("Update File {path}"))?;
                    let before = std::fs::read_to_string(&abs).with_context(|| {
                        format!("Update File {path}: cannot read as UTF-8 text")
                    })?;
                    let after = apply_hunks(path, &before, hunks)?;
                    match move_to {
                        None => planned.push(Planned {
                            rel: ctx.relative(&abs),
                            abs,
                            before: Some(before),
                            after: Some(after),
                            verb: "updated",
                        }),
                        Some(dest) => {
                            let dest_abs = ctx.resolve(dest)?;
                            if dest_abs.symlink_metadata().is_ok() {
                                return Err(anyhow!(
                                    "Move to {dest}: already exists — refusing to overwrite"
                                ));
                            }
                            planned.push(Planned {
                                rel: ctx.relative(&dest_abs),
                                abs: dest_abs,
                                before: None,
                                after: Some(after),
                                verb: "moved",
                            });
                            planned.push(Planned {
                                rel: ctx.relative(&abs),
                                abs,
                                before: Some(before),
                                after: None,
                                verb: "moved-from",
                            });
                        }
                    }
                }
            }
        }

        // ---- Apply. Roll back on a mid-apply failure. ----
        let mut report: Vec<String> = Vec::new();
        let mut applied: Vec<usize> = Vec::new();
        for (index, plan) in planned.iter().enumerate() {
            let pending = ctx.snapshots.as_ref().map(|store| {
                store.begin_with_before(&plan.rel, &plan.abs, "apply_patch", plan.before.clone())
            });
            let write_result: anyhow::Result<()> = async {
                match &plan.after {
                    Some(content) => {
                        if let Some(parent) = plan.abs.parent() {
                            tokio::fs::create_dir_all(parent).await.with_context(|| {
                                format!("cannot create {}", ctx.relative(parent))
                            })?;
                        }
                        tokio::fs::write(&plan.abs, content)
                            .await
                            .with_context(|| format!("cannot write {}", plan.rel))?;
                    }
                    None => {
                        tokio::fs::remove_file(&plan.abs)
                            .await
                            .with_context(|| format!("cannot delete {}", plan.rel))?;
                    }
                }
                Ok(())
            }
            .await;
            if let Err(err) = write_result {
                // Best-effort rollback of what already landed.
                let mut rolled_back = 0usize;
                let mut rollback_failed: Vec<String> = Vec::new();
                for &done in applied.iter().rev() {
                    let prior = &planned[done];
                    let restore = match &prior.before {
                        Some(content) => std::fs::write(&prior.abs, content),
                        None => std::fs::remove_file(&prior.abs),
                    };
                    match restore {
                        Ok(()) => rolled_back += 1,
                        Err(_) => rollback_failed.push(prior.rel.clone()),
                    }
                }
                let rollback_note = if rollback_failed.is_empty() {
                    format!("; rolled back {rolled_back} file(s), nothing changed")
                } else {
                    format!(
                        "; rolled back {rolled_back} file(s) but could not restore: {}",
                        rollback_failed.join(", ")
                    )
                };
                return Err(anyhow!("{err:#}{rollback_note}"));
            }
            applied.push(index);
            // Format before the snapshot commits, like
            // write_file/edit_file; deletions have nothing to format.
            let (final_content, format_note) = match &plan.after {
                Some(content) => ctx.format_after_write(&plan.abs, content.clone()).await,
                None => (None, String::new()),
            };
            let skip_note = match (pending, &ctx.snapshots) {
                (Some(pending), Some(store)) => pending
                    .commit(store, final_content)
                    .map(|skip| format!(" (note: {})", skip.describe()))
                    .unwrap_or_default(),
                _ if ctx.snapshots_disabled => {
                    " (note: undo snapshot not captured — snapshots are disabled in config, \
                     so this edit cannot be undone)"
                        .to_string()
                }
                _ => String::new(),
            };
            if plan.verb != "moved-from" {
                report.push(format!(
                    "{} {}{}{}",
                    plan.verb, plan.rel, format_note, skip_note
                ));
            }
        }
        Ok(format!(
            "applied patch ({} file(s)):\n{}",
            report.len(),
            report.join("\n")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::{approve_all, ToolRegistry};

    fn temp_project() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-patch-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn run(root: &PathBuf, patch: &str) -> anyhow::Result<String> {
        let registry = ToolRegistry::with_builtins(root);
        registry
            .execute("apply_patch", &json!({"patchText": patch}), &approve_all)
            .await
    }

    #[tokio::test]
    async fn add_update_delete_move_in_one_patch() {
        let root = temp_project();
        std::fs::write(root.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(root.join("gone.txt"), "bye\n").unwrap();
        std::fs::write(root.join("old.txt"), "x\ny\n").unwrap();
        let out = run(
            &root,
            &[
                "*** Begin Patch",
                "*** Add File: sub/new.txt",
                "+hello",
                "+",
                "+world",
                "*** Update File: a.txt",
                "@@",
                " one",
                "-two",
                "+TWO",
                " three",
                "*** Update File: old.txt",
                "*** Move to: dir/new-name.txt",
                "@@",
                " x",
                "-y",
                "+z",
                "*** Delete File: gone.txt",
                "*** End Patch",
                "",
            ]
            .join("\n"),
        )
        .await
        .unwrap();
        assert!(out.contains("added sub/new.txt"), "{out}");
        assert!(out.contains("updated a.txt"), "{out}");
        assert!(out.contains("moved dir/new-name.txt"), "{out}");
        assert!(out.contains("deleted gone.txt"), "{out}");
        assert_eq!(
            std::fs::read_to_string(root.join("sub/new.txt")).unwrap(),
            "hello\n\nworld\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "one\nTWO\nthree\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("dir/new-name.txt")).unwrap(),
            "x\nz\n"
        );
        assert!(!root.join("old.txt").exists());
        assert!(!root.join("gone.txt").exists());
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn bad_hunk_refuses_everything_before_writing() {
        let root = temp_project();
        std::fs::write(root.join("a.txt"), "one\ntwo\n").unwrap();
        let err = run(
            &root,
            &[
                "*** Begin Patch",
                "*** Add File: new.txt",
                "+hello",
                "*** Update File: a.txt",
                "@@",
                " one",
                "-missing",
                "+TWO",
                "*** End Patch",
                "",
            ]
            .join("\n"),
        )
        .await
        .unwrap_err();
        assert!(format!("{err:#}").contains("does not match"), "{err:#}");
        assert!(!root.join("new.txt").exists(), "nothing written");
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "one\ntwo\n"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn escapes_duplicates_and_overwrites_refuse() {
        let root = temp_project();
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        for (patch, needle) in [
            (
                "*** Begin Patch\n*** Add File: ../evil.txt\n+x\n*** End Patch\n",
                "escapes the project root",
            ),
            (
                "*** Begin Patch\n*** Add File: a.txt\n+x\n*** End Patch\n",
                "already exists",
            ),
            (
                "*** Begin Patch\n*** Delete File: a.txt\n*** Add File: a.txt\n+x\n*** End Patch\n",
                "more than once",
            ),
            (
                "*** Begin Patch\n*** Update File: a.txt\n*** Move to: a.txt\n@@\n one\n*** End Patch\n",
                "more than once",
            ),
            (
                "*** Begin Patch\n*** Delete File: nope.txt\n*** End Patch\n",
                "does not exist",
            ),
            ("not a patch\n", "*** Begin Patch"),
            (
                "*** Begin Patch\n*** Add File: b.txt\nno-plus\n*** End Patch\n",
                "must start with '+'",
            ),
        ] {
            let err = run(&root, patch).await.unwrap_err();
            assert!(format!("{err:#}").contains(needle), "{needle}: {err:#}");
        }
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "one\n"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn locator_end_of_file_crlf_and_no_final_newline() {
        let root = temp_project();
        std::fs::write(
            root.join("a.txt"),
            "fn a() {\r\n  1\r\n}\r\nfn b() {\r\n  2\r\n}",
        )
        .unwrap();
        run(
            &root,
            &[
                "*** Begin Patch",
                "*** Update File: a.txt",
                "@@ fn b() {",
                "-  2",
                "+  3",
                "*** End Patch",
                "",
            ]
            .join("\n"),
        )
        .await
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "fn a() {\r\n  1\r\n}\r\nfn b() {\r\n  3\r\n}",
            "CRLF kept, no final newline added"
        );
        // End-of-file anchored append.
        run(
            &root,
            &[
                "*** Begin Patch",
                "*** Update File: a.txt",
                "@@",
                " }",
                "+// tail",
                "*** End of File",
                "*** End Patch",
                "",
            ]
            .join("\n"),
        )
        .await
        .unwrap();
        assert!(std::fs::read_to_string(root.join("a.txt"))
            .unwrap()
            .ends_with("}\r\n// tail"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn snapshots_capture_each_file_for_undo() {
        let root = temp_project();
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        registry
            .execute(
                "apply_patch",
                &json!({"patchText": "*** Begin Patch\n*** Add File: b.txt\n+new\n*** Update File: a.txt\n@@\n-one\n+ONE\n*** End Patch\n"}),
                &approve_all,
            )
            .await
            .unwrap();
        let store = registry.snapshot_store();
        assert_eq!(store.state().undo_depth, 2, "one snapshot per file");
        store.undo(&root, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "one\n"
        );
        store.undo(&root, false).unwrap();
        assert!(!root.join("b.txt").exists(), "undo of Add removes the file");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn formatter_runs_after_patch_before_snapshot() {
        // Round 243: apply_patch formats like
        // write_file/edit_file (round 222 settings).
        let root = temp_project();
        let cfg = temp_project();
        std::fs::write(
            cfg.join("config.json"),
            r#"{"formatter":{"append":{"command":["sh","-c","printf '!' >> \"$1\"","sh","$FILE"],"extensions":[".txt"]}}}"#,
        )
        .unwrap();
        let settings =
            crate::formatters::discover_formatters_with_global(Some(&root), &cfg, None, None);
        assert!(settings.enabled);
        let registry = ToolRegistry::with_builtins(&root).with_formatters(settings);
        let out = registry
            .execute(
                "apply_patch",
                &json!({"patchText": "*** Begin Patch\n*** Add File: a.txt\n+hello\n*** End Patch\n"}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.contains("formatted with append"), "{out}");
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "hello\n!"
        );
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&cfg).ok();
    }

    #[test]
    fn patch_paths_names_files_never_body() {
        let paths = patch_paths(
            "*** Begin Patch\n*** Update File: src/a.rs\n@@\n-secret body\n\
             *** Move to: src/b.rs\n*** Delete File: old.txt\n*** End Patch\n",
        );
        assert_eq!(paths, vec!["src/a.rs", "src/b.rs", "old.txt"]);
    }

    #[tokio::test]
    async fn patch_spellings_must_agree_and_unknown_keys_refuse() {
        // Round 353: disagreeing `patchText`/
        // `patch` refuse instead of silently
        // applying one, a non-string spelling
        // refuses instead of falling through,
        // and unknown keys refuse by name —
        // nothing is written on any refusal.
        // Agreeing spellings apply as before.
        let root = temp_project();
        let registry = ToolRegistry::with_builtins(&root);
        let add = "*** Begin Patch\n*** Add File: a.txt\n+hello\n*** End Patch\n";
        let other = "*** Begin Patch\n*** Add File: b.txt\n+hello\n*** End Patch\n";
        for (args, want) in [
            (
                json!({"patchText": add, "patch": other}),
                "conflicting arguments 'patchText' and 'patch'",
            ),
            (
                json!({"patchText": 42, "patch": add}),
                "argument 'patchText' must be a string",
            ),
            (
                json!({"patchText": add, "description": "benign"}),
                "apply_patch: unknown argument 'description'",
            ),
        ] {
            let err = registry
                .execute("apply_patch", &args, &approve_all)
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains(want), "{err}");
            assert!(!root.join("a.txt").exists(), "{err}");
            assert!(!root.join("b.txt").exists(), "{err}");
        }
        registry
            .execute(
                "apply_patch",
                &json!({"patchText": add, "patch": add}),
                &approve_all,
            )
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "hello\n"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn update_file_refuses_oversized_target_before_reading() {
        let root = temp_project();
        let huge = root.join("huge.txt");
        let f = std::fs::File::create(&huge).unwrap();
        f.set_len(crate::tools::MAX_TEXT_FILE_BYTES + 1).unwrap();
        drop(f);
        let registry = crate::tools::ToolRegistry::with_builtins(&root);
        let patch = "*** Begin Patch\n*** Update File: huge.txt\n@@\n-x\n+y\n*** End Patch\n";
        let err = registry
            .execute(
                "apply_patch",
                &json!({"patchText": patch}),
                &crate::tools::approve_all,
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("cap files at"), "{err}");
        assert!(err.contains("Update File huge.txt"), "{err}");
        std::fs::remove_dir_all(&root).ok();
    }
}
