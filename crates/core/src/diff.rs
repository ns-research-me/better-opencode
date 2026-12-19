//! Unified diffs for file edits, via the `similar` crate, plus
//! structured hunks with per-hunk accept/reject.
//!
//! A hunk is one `@@` group of a unified diff (changes closer than
//! twice the context radius merge into one hunk, exactly like
//! `git diff`). [`diff_hunks`] exposes them for display and
//! [`apply_hunk_decisions`] reconstructs the file keeping the new
//! text for accepted hunks and the old text for rejected ones:
//! all-accepted reproduces `new` byte-for-byte, all-rejected
//! reproduces `old` — including a missing trailing newline, because
//! reconstruction joins the original line slices rather than
//! re-rendering lines. The snapshot store builds its review flow on
//! this (see `snapshots::SnapshotStore::apply_hunk_review`).

use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};

/// Line-level change counts between two texts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffStat {
    pub additions: usize,
    pub deletions: usize,
    pub unchanged: usize,
}

impl DiffStat {
    pub fn between(old: &str, new: &str) -> Self {
        diff_stat(old, new)
    }

    pub fn is_empty(&self) -> bool {
        self.additions == 0 && self.deletions == 0
    }
}

/// Count added / deleted / unchanged lines between `old` and `new`.
pub fn diff_stat(old: &str, new: &str) -> DiffStat {
    let diff = TextDiff::from_lines(old, new);
    let mut stat = DiffStat::default();
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => stat.additions += 1,
            ChangeTag::Delete => stat.deletions += 1,
            ChangeTag::Equal => stat.unchanged += 1,
        }
    }
    stat
}

/// Unified diff of `old` → `new` for display, with `a/<path>` /
/// `b/<path>` headers and 3 lines of context.
/// Returns an empty string when the texts are identical.
pub fn diff_text(old: &str, new: &str, path: &str) -> String {
    if old == new {
        return String::new();
    }
    TextDiff::from_lines(old, new)
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{path}"), &format!("b/{path}"))
        .to_string()
}

/// Diff plus its stat in one pass over the caller's data
/// (convenience for edit-tool results).
pub fn diff_with_stat(old: &str, new: &str, path: &str) -> (String, DiffStat) {
    (diff_text(old, new, path), diff_stat(old, new))
}

/// Default context lines around a hunk (matches `diff_text`).
pub const HUNK_CONTEXT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HunkLineKind {
    Context,
    Add,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HunkLine {
    pub kind: HunkLineKind,
    /// Line text without the +/-/space sign and without the trailing
    /// newline (display form; reconstruction uses the source slices).
    pub content: String,
    /// 1-based line number in the old text (`None` for additions).
    pub old_lineno: Option<usize>,
    /// 1-based line number in the new text (`None` for deletions).
    pub new_lineno: Option<usize>,
}

/// One `@@` group: the unit of accept/reject.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffHunk {
    /// 0-based position; decisions address hunks by this index.
    pub index: usize,
    /// Unified header, e.g. `@@ -10,7 +10,8 @@`.
    pub header: String,
    /// 1-based first old line (unified convention: for a pure
    /// insertion this is the line before the insertion point).
    pub old_start: usize,
    pub old_len: usize,
    pub new_start: usize,
    pub new_len: usize,
    pub additions: usize,
    pub deletions: usize,
    pub lines: Vec<HunkLine>,
}

fn split_lines(text: &str) -> Vec<&str> {
    // Keep line terminators attached so joining slices is exact,
    // including a final line with no newline. Empty text = no lines.
    let mut lines = Vec::new();
    let mut start = 0;
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            lines.push(&text[start..=i]);
            start = i + 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

fn grouped(old: &str, new: &str, context: usize) -> Vec<Vec<similar::DiffOp>> {
    if old == new {
        return Vec::new();
    }
    TextDiff::from_lines(old, new).grouped_ops(context)
}

/// Structured hunks between `old` and `new` with `context` lines of
/// context (3 by default via [`HUNK_CONTEXT`]). Empty when identical.
pub fn diff_hunks(old: &str, new: &str, context: usize) -> Vec<DiffHunk> {
    let old_lines = split_lines(old);
    let new_lines = split_lines(new);
    let mut hunks = Vec::new();
    for (index, group) in grouped(old, new, context).iter().enumerate() {
        let old_range =
            group.first().unwrap().old_range().start..group.last().unwrap().old_range().end;
        let new_range =
            group.first().unwrap().new_range().start..group.last().unwrap().new_range().end;
        let old_len = old_range.end - old_range.start;
        let new_len = new_range.end - new_range.start;
        // Unified convention: a zero-length range starts at the line
        // before the change.
        let old_start = if old_len == 0 {
            old_range.start
        } else {
            old_range.start + 1
        };
        let new_start = if new_len == 0 {
            new_range.start
        } else {
            new_range.start + 1
        };
        let mut lines = Vec::new();
        let (mut additions, mut deletions) = (0usize, 0usize);
        for op in group {
            let (_, o, n) = op.as_tag_tuple();
            // Replace/Delete: old lines leave; Insert/Replace: new
            // lines arrive; Equal: context. Order matches unified
            // diff (deletions before additions within a replace).
            for i in o.clone() {
                let kind = if op.tag() == similar::DiffTag::Equal {
                    HunkLineKind::Context
                } else {
                    deletions += 1;
                    HunkLineKind::Delete
                };
                lines.push(HunkLine {
                    kind,
                    content: old_lines[i].trim_end_matches(['\n', '\r']).to_string(),
                    old_lineno: Some(i + 1),
                    new_lineno: (kind == HunkLineKind::Context)
                        .then(|| n.start + (i - o.start) + 1),
                });
            }
            if op.tag() != similar::DiffTag::Equal {
                for j in n {
                    additions += 1;
                    lines.push(HunkLine {
                        kind: HunkLineKind::Add,
                        content: new_lines[j].trim_end_matches(['\n', '\r']).to_string(),
                        old_lineno: None,
                        new_lineno: Some(j + 1),
                    });
                }
            }
        }
        hunks.push(DiffHunk {
            index,
            header: format!("@@ -{old_start},{old_len} +{new_start},{new_len} @@"),
            old_start,
            old_len,
            new_start,
            new_len,
            additions,
            deletions,
            lines,
        });
    }
    hunks
}

/// Reconstruct the text keeping accepted hunks' new lines and
/// rejected hunks' old lines. `accepted` must have exactly one entry
/// per hunk (see [`diff_hunks`] with the same context). All-true
/// returns `new` exactly; all-false returns `old` exactly.
pub fn apply_hunk_decisions(
    old: &str,
    new: &str,
    context: usize,
    accepted: &[bool],
) -> anyhow::Result<String> {
    let groups = grouped(old, new, context);
    if accepted.len() != groups.len() {
        anyhow::bail!(
            "hunk decisions cover {} hunk(s) but the diff has {} —              reload the review and decide again",
            accepted.len(),
            groups.len()
        );
    }
    let old_lines = split_lines(old);
    let new_lines = split_lines(new);
    let mut out = String::new();
    let mut cursor_old = 0usize;
    for (group, &accept) in groups.iter().zip(accepted) {
        let group_old_start = group.first().unwrap().old_range().start;
        // Unchanged region before this hunk (identical in both).
        for line in &old_lines[cursor_old..group_old_start] {
            out.push_str(line);
        }
        for op in group {
            let (_, o, n) = op.as_tag_tuple();
            if accept {
                for line in &new_lines[n] {
                    out.push_str(line);
                }
            } else {
                for line in &old_lines[o] {
                    out.push_str(line);
                }
            }
        }
        cursor_old = group.last().unwrap().old_range().end;
    }
    for line in &old_lines[cursor_old..] {
        out.push_str(line);
    }
    Ok(out)
}

/// Parse a hunk selection like `all`, `none`, `0,2`, `1-3,5` into
/// per-hunk booleans for `total` hunks. Used by the CLI; the UI sends
/// booleans directly.
pub fn parse_hunk_selection(spec: &str, total: usize) -> anyhow::Result<Vec<bool>> {
    let spec = spec.trim().to_ascii_lowercase();
    if spec == "all" {
        return Ok(vec![true; total]);
    }
    if spec == "none" || spec.is_empty() {
        return Ok(vec![false; total]);
    }
    let mut out = vec![false; total];
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            anyhow::bail!("invalid hunk selection {spec:?}: empty entry");
        }
        let (lo, hi) = match part.split_once('-') {
            Some((a, b)) => (a.trim(), b.trim()),
            None => (part, part),
        };
        let lo: usize = lo
            .parse()
            .map_err(|_| anyhow::anyhow!("invalid hunk index {lo:?} in {spec:?}"))?;
        let hi: usize = hi
            .parse()
            .map_err(|_| anyhow::anyhow!("invalid hunk index {hi:?} in {spec:?}"))?;
        if lo > hi || hi >= total {
            anyhow::bail!(
                "hunk selection {part:?} is out of range: the diff has {total} hunk(s),                  indexed 0..{}",
                total.saturating_sub(1)
            );
        }
        for slot in out.iter_mut().take(hi + 1).skip(lo) {
            *slot = true;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_texts_have_empty_diff() {
        assert_eq!(diff_text("a\nb\n", "a\nb\n", "f.txt"), "");
        let stat = diff_stat("a\nb\n", "a\nb\n");
        assert!(stat.is_empty());
        assert_eq!(stat.unchanged, 2);
    }

    #[test]
    fn unified_diff_has_headers_and_hunks() {
        let old = "one\ntwo\nthree\n";
        let new = "one\nTWO\nthree\nfour\n";
        let diff = diff_text(old, new, "src/main.rs");
        assert!(diff.contains("--- a/src/main.rs"), "{diff}");
        assert!(diff.contains("+++ b/src/main.rs"), "{diff}");
        assert!(diff.contains("@@"), "{diff}");
        assert!(diff.contains("-two"), "{diff}");
        assert!(diff.contains("+TWO"), "{diff}");
        assert!(diff.contains("+four"), "{diff}");
        assert!(diff.contains(" one"), "{diff}");
    }

    #[test]
    fn stat_counts() {
        let stat = diff_stat("a\nb\nc\n", "a\nx\nc\nd\n");
        assert_eq!(stat.additions, 2); // x, d
        assert_eq!(stat.deletions, 1); // b
        assert_eq!(stat.unchanged, 2); // a, c
    }

    #[test]
    fn new_and_deleted_files() {
        let created = diff_stat("", "hello\nworld\n");
        assert_eq!(created.additions, 2);
        assert_eq!(created.deletions, 0);
        assert!(diff_text("", "hello\n", "new.txt").contains("+hello"));

        let deleted = diff_stat("hello\nworld\n", "");
        assert_eq!(deleted.deletions, 2);
        assert_eq!(deleted.additions, 0);
    }

    #[test]
    fn diff_with_stat_agrees() {
        let (diff, stat) = diff_with_stat("a\n", "b\n", "f");
        assert!(diff.contains("-a") && diff.contains("+b"));
        assert_eq!(
            stat,
            DiffStat {
                additions: 1,
                deletions: 1,
                unchanged: 0
            }
        );
    }
    /// 20 numbered lines; edits at line 2 and line 18 are far enough
    /// apart to be separate hunks at context 3.
    fn two_hunk_texts() -> (String, String) {
        let old: String = (1..=20).map(|i| format!("line {i}\n")).collect();
        let new = old
            .replace("line 2\n", "LINE TWO\n")
            .replace("line 18\n", "LINE EIGHTEEN\nline 18b\n");
        (old, new)
    }

    #[test]
    fn hunks_split_and_carry_line_numbers() {
        let (old, new) = two_hunk_texts();
        let hunks = diff_hunks(&old, &new, HUNK_CONTEXT);
        assert_eq!(hunks.len(), 2);
        assert_eq!(hunks[0].index, 0);
        assert_eq!((hunks[0].additions, hunks[0].deletions), (1, 1));
        assert_eq!((hunks[1].additions, hunks[1].deletions), (2, 1));
        assert!(hunks[0].header.starts_with("@@ -"), "{}", hunks[0].header);
        let del = hunks[0]
            .lines
            .iter()
            .find(|l| l.kind == HunkLineKind::Delete)
            .unwrap();
        assert_eq!(del.content, "line 2");
        assert_eq!(del.old_lineno, Some(2));
        assert_eq!(del.new_lineno, None);
        let add = hunks[0]
            .lines
            .iter()
            .find(|l| l.kind == HunkLineKind::Add)
            .unwrap();
        assert_eq!(add.new_lineno, Some(2));
        // Context lines carry both numbers.
        let ctx = hunks[0]
            .lines
            .iter()
            .find(|l| l.kind == HunkLineKind::Context)
            .unwrap();
        assert!(ctx.old_lineno.is_some() && ctx.new_lineno.is_some());
        assert!(diff_hunks(&old, &old, HUNK_CONTEXT).is_empty());
    }

    #[test]
    fn close_changes_merge_into_one_hunk() {
        let old: String = (1..=12).map(|i| format!("l{i}\n")).collect();
        let new = old.replace("l5\n", "L5\n").replace("l8\n", "L8\n");
        assert_eq!(diff_hunks(&old, &new, HUNK_CONTEXT).len(), 1);
        assert_eq!(diff_hunks(&old, &new, 0).len(), 2);
    }

    #[test]
    fn apply_decisions_exact_for_all_none_and_mixed() {
        let (old, new) = two_hunk_texts();
        assert_eq!(
            apply_hunk_decisions(&old, &new, 3, &[true, true]).unwrap(),
            new
        );
        assert_eq!(
            apply_hunk_decisions(&old, &new, 3, &[false, false]).unwrap(),
            old
        );
        let mixed = apply_hunk_decisions(&old, &new, 3, &[true, false]).unwrap();
        assert!(mixed.contains("LINE TWO"));
        assert!(mixed.contains("line 18\n") && !mixed.contains("EIGHTEEN"));
        let mixed2 = apply_hunk_decisions(&old, &new, 3, &[false, true]).unwrap();
        assert!(mixed2.contains("line 2\n") && mixed2.contains("LINE EIGHTEEN"));
        // Wrong decision count is an error, never a guess.
        assert!(apply_hunk_decisions(&old, &new, 3, &[true]).is_err());
        assert!(apply_hunk_decisions(&old, &new, 3, &[true, true, true]).is_err());
    }

    #[test]
    fn apply_preserves_missing_trailing_newline_and_creation() {
        let old = "a\nb";
        let new = "a\nB";
        assert_eq!(apply_hunk_decisions(old, new, 3, &[true]).unwrap(), new);
        assert_eq!(apply_hunk_decisions(old, new, 3, &[false]).unwrap(), old);
        // Created file: reject-all is the empty (non-)file.
        assert_eq!(apply_hunk_decisions("", "x\ny\n", 3, &[false]).unwrap(), "");
        assert_eq!(
            apply_hunk_decisions("", "x\ny\n", 3, &[true]).unwrap(),
            "x\ny\n"
        );
        // Deleted content: accept-all empties, reject restores.
        assert_eq!(apply_hunk_decisions("x\ny\n", "", 3, &[true]).unwrap(), "");
        assert_eq!(
            apply_hunk_decisions("x\ny\n", "", 3, &[false]).unwrap(),
            "x\ny\n"
        );
        // Pure insertion: context lines count in old_len, like a
        // unified header; with zero context the range is empty and
        // old_start is the line before the insertion point.
        let hunks = diff_hunks("a\nb\n", "a\ninserted\nb\n", 3);
        assert_eq!(hunks.len(), 1);
        assert_eq!((hunks[0].additions, hunks[0].deletions), (1, 0));
        assert_eq!(hunks[0].header, "@@ -1,2 +1,3 @@");
        let bare = diff_hunks("a\nb\n", "a\ninserted\nb\n", 0);
        assert_eq!(bare[0].old_len, 0);
        assert_eq!(bare[0].old_start, 1);
    }

    #[test]
    fn parse_selection() {
        assert_eq!(
            parse_hunk_selection("all", 3).unwrap(),
            vec![true, true, true]
        );
        assert_eq!(parse_hunk_selection("none", 2).unwrap(), vec![false, false]);
        assert_eq!(
            parse_hunk_selection("0,2", 3).unwrap(),
            vec![true, false, true]
        );
        assert_eq!(
            parse_hunk_selection("1-2", 4).unwrap(),
            vec![false, true, true, false]
        );
        assert!(parse_hunk_selection("3", 3).is_err());
        assert!(parse_hunk_selection("x", 3).is_err());
        assert!(parse_hunk_selection("2-1", 3).is_err());
    }
}
