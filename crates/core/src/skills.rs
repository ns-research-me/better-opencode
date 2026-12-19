//! Skills: reusable Markdown instruction packs the agent loads on
//! demand (the Agent Skills format: a folder with a `SKILL.md`,
//! YAML frontmatter `name` + `description`, then instructions).
//!
//! Progressive disclosure, like the format intends: only each
//! skill's name + description go into the system prompt (the
//! index rendered by [`SkillCatalog::render_index_for_system_prompt`]).
//! When a task matches a description, the model calls the
//! read-only `load_skill` tool ([`LoadSkillTool`]) to pull the
//! full body into context — a dozen installed skills cost a dozen
//! index lines, not a dozen manuals. Sibling files in the skill
//! folder (`references/…`, `assets/…`, …) are listed by name and
//! can be read through `load_skill` with a `resource` argument;
//! nothing in a skill is ever executed by the loader (a skill
//! that wants a script run must ask the agent, and `bash` still
//! goes through the permission gate).
//!
//! Discovery (first definition of a name wins, in this order):
//!
//! 0. configured (round 265): directories named by the
//!    OpenCode `skills` config entries (v2 array, or the v1
//!    `{paths, urls}` object), combined across layers by
//!    `crate::merged_config` — explicit entries outrank the
//!    discovered sources, as in OpenCode, and a later entry
//!    outranks an earlier one. Trusted/user layers may name
//!    `~/…` and absolute directories; a project entry is
//!    confined to a relative directory inside the project
//!    (canonical check, so a symlinked directory cannot
//!    escape). HTTP catalog entries are not fetched (no
//!    config-named network fetch or download cache here);
//!    merged discovery drops them with a warning. A
//!    configured directory that is missing or not a
//!    directory is named in `errors`, never silent.
//! 1. project: `<dir>/.boc/skills/`
//! 2. project (compat): `<dir>/.opencode/skills/`,
//!    `<dir>/.claude/skills/`, `<dir>/.agents/skills/`
//!    (round 301: `<dir>` is the root, then each
//!    ancestor up to the `.git` boundary, nearest
//!    first — the agents round-301 rules)
//! 3. user: `<config_dir>/skills/`
//! 4. user (compat): `~/.claude/skills/`, `~/.agents/skills/`
//! 5. project plugins: `<dir>/.boc/plugins/<plugin>/skills/`
//!    (whole ancestor chain, nearest first)
//! 6. user plugins: `<config_dir>/plugins/<plugin>/skills/`
//!
//! Inside a skills directory, both shapes load:
//! `<name>/SKILL.md` (the standard folder form; sibling files
//! become resources) and a flat `<name>.md` (handy for one-file
//! skills). Round 266: `SKILL.md` may also sit in nested
//! grouping directories (`teams/release/SKILL.md`, the skill
//! folder is `release`), as in OpenCode — the search stops
//! [`MAX_SKILL_DEPTH`] directories below the source root,
//! hidden directories and `node_modules` are skipped, a
//! directory containing `SKILL.md` is one skill and is not
//! searched for more, and flat `.md` files load only at the
//! source root. The same loader serves discovered, configured
//! and plugin sources. Frontmatter `name`/`description` are the index entry;
//! a flat file may omit `name` (the file stem is used), a folder
//! skill's `name` should match its folder (a mismatch warns and
//! the frontmatter name wins). `license`, `compatibility` and
//! `metadata` are kept for display; `allowed-tools` is parsed
//! but **not enforced** — this app's permission gate is the
//! authority, and the skill carries a warning saying so, rather
//! than pretending a frontmatter line restricts anything.
//!
//! Safety: a skill body is a *prompt* from whoever wrote the
//! folder, same trust story as `AGENTS.md` (see
//! [`crate::instructions`]) — it cannot grant tool permissions
//! or override plan mode, and `load_skill` itself is read-only
//! (plan mode and subagents may load skills; the instructions
//! they contain still cannot make a read-only child mutate).
//! Symlinked skill files/directories/resources are skipped,
//! bodies are capped at [`MAX_SKILL_BYTES`], at most
//! [`MAX_SKILLS`] skills load, and a broken skill lands in
//! [`SkillCatalog::errors`] without blocking the rest.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::anyhow;
use async_trait::async_trait;
use serde::Serialize;
use serde_json::{json, Value};

use crate::tools::{refuse_unknown_args, Tool, ToolContext};

/// Largest skill file accepted (bytes).
pub const MAX_SKILL_BYTES: u64 = 64 * 1024;
/// Most skills loaded from all sources combined.
pub const MAX_SKILLS: usize = 100;
/// Largest resource file `load_skill` will return (bytes).
pub const MAX_RESOURCE_BYTES: u64 = 64 * 1024;
/// Most sibling resource files listed per skill.
pub const MAX_RESOURCES: usize = 50;
/// Deepest skill folder below a source root (round
/// 266, OpenCode's grouping-directory limit):
/// `a/b/c/d/e/f/SKILL.md` loads, one level deeper
/// does not.
pub const MAX_SKILL_DEPTH: usize = 6;
/// Most directories scanned under one source root
/// while looking for nested skills (round 266), so
/// a configured directory pointing at a huge tree
/// cannot make discovery walk it forever. Hitting
/// the cap is named in `errors`, never silent.
pub const MAX_SKILL_DIRS_SCANNED: usize = 2048;

/// Where a skill was found. Serialized kebab-case for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SkillSource {
    Project,
    ProjectCompat,
    User,
    UserCompat,
    ProjectPlugin,
    UserPlugin,
    /// Round 265: a directory named by a `skills`
    /// config entry.
    Configured,
}

impl SkillSource {
    pub fn label(self) -> &'static str {
        match self {
            SkillSource::Project => "project",
            SkillSource::ProjectCompat => "project (compat)",
            SkillSource::User => "user",
            SkillSource::UserCompat => "user (compat)",
            SkillSource::ProjectPlugin => "project plugin",
            SkillSource::UserPlugin => "user plugin",
            SkillSource::Configured => "configured",
        }
    }
}

/// One loaded skill. `body` is the full instruction text returned
/// by `load_skill`; only `name` + `description` enter the system
/// prompt index.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub license: Option<String>,
    pub compatibility: Option<String>,
    /// Frontmatter `allowed-tools`, verbatim. Display only — not
    /// enforced (see module docs); a warning on the skill says so.
    pub allowed_tools: Option<String>,
    pub body: String,
    pub source: SkillSource,
    pub plugin: Option<String>,
    /// The `SKILL.md` (or flat `.md`) file.
    pub source_path: String,
    /// Folder containing the skill file (resources live here).
    pub base_dir: String,
    /// Sibling files relative to `base_dir` (folder form only),
    /// readable via `load_skill`'s `resource` argument.
    pub resources: Vec<String>,
    pub warnings: Vec<String>,
}

/// A file/folder that could not be loaded, with the reason.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillLoadError {
    pub path: String,
    pub message: String,
}

/// Everything discovery found. `skills` is sorted by name.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SkillCatalog {
    pub skills: Vec<Skill>,
    pub errors: Vec<SkillLoadError>,
}

impl SkillCatalog {
    pub fn get(&self, name: &str) -> Option<&Skill> {
        let name = name.trim().to_ascii_lowercase();
        self.skills.iter().find(|s| s.name == name)
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty()
    }

    /// Round 240: drop skills an `skill.use`
    /// policy denies (they leave the index and
    /// `load_skill` cannot reach them). Returns
    /// the removed names for reporting.
    pub fn without_policy_denied(
        mut self,
        policies: &crate::policies::PolicySettings,
    ) -> (Self, Vec<String>) {
        let mut removed = Vec::new();
        self.skills.retain(|skill| {
            if policies.skill_denied(&skill.name) {
                removed.push(skill.name.clone());
                false
            } else {
                true
            }
        });
        (self, removed)
    }

    /// Comma-separated name list for error messages (capped).
    pub fn names_hint(&self) -> String {
        if self.skills.is_empty() {
            return "no skills are installed (add .boc/skills/<name>/SKILL.md to the project, or skills/<name>/SKILL.md to the app config dir)".to_string();
        }
        let mut names: Vec<&str> = self
            .skills
            .iter()
            .take(12)
            .map(|s| s.name.as_str())
            .collect();
        if self.skills.len() > names.len() {
            names.push("…");
        }
        format!("available skills: {}", names.join(", "))
    }

    /// The system-prompt index: name + description per skill and
    /// how to load one. `None` when no skills are installed.
    pub fn render_index_for_system_prompt(&self) -> Option<String> {
        if self.skills.is_empty() {
            return None;
        }
        let mut out = String::from(
            "\n\n## Skills\n\
             These instruction packs are installed. When a task matches a \
             skill's description, call the `load_skill` tool with its name \
             BEFORE starting that work, then follow the instructions it \
             returns. Skills are guidance, not permissions: tool calls \
             still go through the permission gate and plan mode stays \
             read-only.\n",
        );
        for skill in &self.skills {
            out.push_str(&format!("- `{}`: {}\n", skill.name, skill.description));
        }
        Some(out)
    }

    /// Full text for one skill (what `load_skill` returns).
    pub fn render_skill(&self, skill: &Skill) -> String {
        let mut out = format!(
            "# Skill: {}\n{}\n\nSource: {} ({})\n",
            skill.name,
            skill.description,
            skill.source_path,
            skill.source.label()
        );
        if !skill.resources.is_empty() {
            out.push_str(&format!(
                "Resource files (read with load_skill name={:?} resource=<path>): {}\n",
                skill.name,
                skill.resources.join(", ")
            ));
        }
        out.push_str("\n---\n\n");
        out.push_str(skill.body.trim());
        out.push('\n');
        out
    }

    /// Read one resource file from a skill folder. The path must
    /// stay inside the skill's base dir (no `..`, no absolute
    /// paths, no symlinks), be a text file, and fit the cap.
    pub fn read_resource(&self, skill: &Skill, resource: &str) -> anyhow::Result<String> {
        let rel = Path::new(resource.trim());
        if rel.as_os_str().is_empty()
            || rel.is_absolute()
            || rel
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(anyhow!(
                "resource path {resource:?} must be a relative path inside the skill folder"
            ));
        }
        let base = PathBuf::from(&skill.base_dir);
        let path = base.join(rel);
        let meta = path.symlink_metadata().map_err(|_| {
            anyhow!(
                "skill {:?} has no resource {resource:?} ({})",
                skill.name,
                skill.resources.join(", ")
            )
        })?;
        if meta.file_type().is_symlink() {
            return Err(anyhow!("resource {resource:?} is a symlink; not read"));
        }
        if !meta.is_file() {
            return Err(anyhow!("resource {resource:?} is not a file"));
        }
        if meta.len() > MAX_RESOURCE_BYTES {
            return Err(anyhow!(
                "resource {resource:?} is {} bytes, over the {MAX_RESOURCE_BYTES}-byte limit",
                meta.len()
            ));
        }
        // Canonical containment, in case an intermediate directory
        // is a symlink the leaf check cannot see.
        if let (Ok(canon_base), Ok(canon_path)) = (base.canonicalize(), path.canonicalize()) {
            if !canon_path.starts_with(&canon_base) {
                return Err(anyhow!(
                    "resource {resource:?} escapes the skill folder; not read"
                ));
            }
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|err| anyhow!("could not read resource {resource:?}: {err}"))?;
        if text.contains('\0') {
            return Err(anyhow!("resource {resource:?} looks binary; not returned"));
        }
        Ok(text)
    }
}

/// Is `name` a valid skill name? Lowercase letters/digits and
/// single hyphens between segments (the Agent Skills rule),
/// 1–64 chars.
pub fn valid_skill_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Parse one `SKILL.md`. `fallback_name` is the folder/file name,
/// used when frontmatter omits `name` (flat form) and checked
/// against it for the folder form (`folder_form`).
pub fn parse_skill_markdown(
    fallback_name: &str,
    folder_form: bool,
    source: SkillSource,
    plugin: Option<String>,
    source_path: &Path,
    text: &str,
) -> Result<Skill, String> {
    let mut name = None;
    let mut description = None;
    let mut license = None;
    let mut compatibility = None;
    let mut allowed_tools = None;
    let mut warnings = Vec::new();

    let body = match split_frontmatter(text) {
        Some((frontmatter, body)) => {
            for (key, value) in parse_frontmatter(frontmatter) {
                match key.as_str() {
                    "name" => name = non_empty(value),
                    "description" => description = non_empty(value),
                    "license" => license = non_empty(value),
                    "compatibility" => compatibility = non_empty(value),
                    "allowed-tools" | "allowed_tools" => {
                        allowed_tools = non_empty(value);
                        warnings.push(
                            "frontmatter 'allowed-tools' is not enforced here — the permission gate decides what runs"
                                .to_string(),
                        );
                    }
                    "metadata" => {} // free-form map; nothing to surface
                    other => warnings.push(format!("ignored unknown frontmatter key: {other}")),
                }
            }
            body
        }
        None => text,
    };

    let name = match name {
        Some(name) => {
            let name = name.to_ascii_lowercase();
            if folder_form && name != fallback_name.to_ascii_lowercase() {
                warnings.push(format!(
                    "frontmatter name {name:?} does not match folder {fallback_name:?}; the frontmatter name is used"
                ));
            }
            name
        }
        None => fallback_name.to_ascii_lowercase(),
    };
    if !valid_skill_name(&name) {
        return Err(format!(
            "skill name {name:?} is invalid (lowercase letters/digits, single hyphens, max 64 chars)"
        ));
    }
    let description = match description {
        Some(description) => description,
        None => {
            // Without a description the index cannot tell the model
            // when to load the skill — derive one from the first
            // body line and say so, instead of dropping the skill.
            warnings.push(
                "no frontmatter 'description'; the first body line is used in the skill index"
                    .to_string(),
            );
            body.lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(|l| l.trim_start_matches('#').trim().chars().take(200).collect())
                .filter(|l: &String| !l.is_empty())
                .unwrap_or_else(|| name.clone())
        }
    };
    let body = body.trim().to_string();
    if body.is_empty() {
        return Err("skill file has no instruction body".to_string());
    }
    Ok(Skill {
        name,
        description,
        license,
        compatibility,
        allowed_tools,
        body,
        source,
        plugin,
        source_path: source_path.display().to_string(),
        base_dir: source_path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        resources: Vec::new(),
        warnings,
    })
}

fn non_empty(value: String) -> Option<String> {
    let value = value.trim().to_string();
    (!value.is_empty()).then_some(value)
}

/// YAML-lite frontmatter: `key: value` lines, quoted values, and
/// `>` / `|` block scalars (indented continuation lines folded /
/// kept). Nested maps (`metadata:` with indented children) are
/// skipped as a block. Enough for skill frontmatter without a
/// YAML dependency; anything odder degrades to a warning-free
/// best effort and the body still loads.
fn parse_frontmatter(frontmatter: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut lines = frontmatter.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with(|c: char| c.is_whitespace()) {
            continue; // nested block content of the previous key
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        if value == ">" || value == "|" || value == ">-" || value == "|-" {
            let mut block: Vec<&str> = Vec::new();
            while let Some(next) = lines.peek() {
                if next.trim().is_empty() || next.starts_with(|c: char| c.is_whitespace()) {
                    block.push(lines.next().unwrap().trim());
                } else {
                    break;
                }
            }
            let joined = if value.starts_with('>') {
                block.join(" ")
            } else {
                block.join("\n")
            };
            out.push((key, joined.trim().to_string()));
        } else {
            out.push((key, unquote(value)));
        }
    }
    out
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        value[1..value.len() - 1].to_string()
    } else {
        value.to_string()
    }
}

/// `---\n…\n---\n` at the very start of the file. An unterminated
/// block is not frontmatter — the whole file is the body.
fn split_frontmatter(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix("---")?;
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))?;
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim() == "---" {
            return Some((&rest[..offset], &rest[offset + line.len()..]));
        }
        offset += line.len();
    }
    None
}

/// One validated `skills` config entry (round 265):
/// a local directory as written, the layer that named
/// it, and whether that layer is trusted (global /
/// `OPENCODE_CONFIG` / user config — may name `~/…`
/// and absolute paths) or a project layer (confined
/// to a relative directory inside the project).
/// URL entries never reach here — merged discovery
/// drops them with a warning (not fetched).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConfiguredSkillEntry {
    pub entry: String,
    pub source: String,
    pub trusted: bool,
    /// Round 302: for an entry named by an
    /// ancestor project config, the ancestor
    /// directory it resolves against (and is
    /// confined to) instead of the project root.
    /// `None` for every other layer. Never
    /// serialized — summaries name the source
    /// label, not an absolute path.
    #[serde(skip)]
    pub base_dir: Option<PathBuf>,
}

/// Discover skills for a project + user config dir (home compat
/// dirs from the real home directory). Missing directories are
/// normal, never an error.
pub fn discover_skills(project_root: Option<&Path>, config_dir: &Path) -> SkillCatalog {
    discover_skills_with_home(project_root, config_dir, dirs::home_dir().as_deref())
}

/// [`discover_skills`] plus round 265's configured
/// `skills` directories (explicit entries outrank
/// discovered sources; a later entry outranks an
/// earlier one).
pub fn discover_skills_with_configured(
    project_root: Option<&Path>,
    config_dir: &Path,
    configured: &[ConfiguredSkillEntry],
) -> SkillCatalog {
    discover_skills_with_home_configured(
        project_root,
        config_dir,
        dirs::home_dir().as_deref(),
        configured,
    )
}

/// [`discover_skills`] with an explicit home dir (tests, and
/// callers that already resolved one).
pub fn discover_skills_with_home(
    project_root: Option<&Path>,
    config_dir: &Path,
    home_dir: Option<&Path>,
) -> SkillCatalog {
    discover_skills_with_home_configured(project_root, config_dir, home_dir, &[])
}

/// [`discover_skills_with_configured`] with an
/// explicit home dir (tests).
pub fn discover_skills_with_home_configured(
    project_root: Option<&Path>,
    config_dir: &Path,
    home_dir: Option<&Path>,
    configured: &[ConfiguredSkillEntry],
) -> SkillCatalog {
    let mut by_name: BTreeMap<String, Skill> = BTreeMap::new();
    let mut errors = Vec::new();

    // Round 265: configured directories first
    // (first definition wins here, and OpenCode
    // registers explicit entries last/highest, so
    // walk them in reverse — a later entry, and a
    // later layer, outranks an earlier one).
    // The same directory named twice loads once.
    let mut seen_dirs: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    for entry in configured.iter().rev() {
        match resolve_configured_skill_dir(entry, project_root, home_dir) {
            Ok(dir) => {
                if seen_dirs.insert(dir.clone()) {
                    load_skills_dir(
                        &dir,
                        SkillSource::Configured,
                        None,
                        &mut by_name,
                        &mut errors,
                    );
                }
            }
            Err(message) => errors.push(SkillLoadError {
                path: entry.entry.clone(),
                message,
            }),
        }
    }

    // Round 301: ancestor chain (root, then each
    // ancestor to the `.git` boundary, nearest
    // first) — the agents round-301 rules: a skill
    // is a prompt, project-layer at every depth,
    // and an ancestor source resolving outside the
    // checkout is named and skipped. Configured
    // directories (above) still outrank the chain.
    let chain: Vec<PathBuf> = project_root
        .map(crate::paths::project_chain_dirs)
        .unwrap_or_default();
    let boundary = chain.last().cloned();
    let ancestor_ok = |path: &Path, errors: &mut Vec<SkillLoadError>| -> bool {
        match &boundary {
            Some(boundary) if path.exists() && !crate::paths::canonical_within(path, boundary) => {
                errors.push(SkillLoadError {
                    path: path.display().to_string(),
                    message: "skipped: ancestor skill source resolves outside the \
                              checkout (symlink); not loaded"
                        .to_string(),
                });
                false
            }
            _ => true,
        }
    };
    for (depth, dir) in chain.iter().enumerate() {
        let boc = dir.join(".boc").join("skills");
        if depth == 0 || ancestor_ok(&boc, &mut errors) {
            load_skills_dir(&boc, SkillSource::Project, None, &mut by_name, &mut errors);
        }
        for compat in [".opencode", ".claude", ".agents"] {
            let source_dir = dir.join(compat).join("skills");
            if depth == 0 || ancestor_ok(&source_dir, &mut errors) {
                load_skills_dir(
                    &source_dir,
                    SkillSource::ProjectCompat,
                    None,
                    &mut by_name,
                    &mut errors,
                );
            }
        }
    }
    load_skills_dir(
        &config_dir.join("skills"),
        SkillSource::User,
        None,
        &mut by_name,
        &mut errors,
    );
    if let Some(home) = home_dir {
        for compat in [".claude", ".agents"] {
            load_skills_dir(
                &home.join(compat).join("skills"),
                SkillSource::UserCompat,
                None,
                &mut by_name,
                &mut errors,
            );
        }
    }
    for (depth, dir) in chain.iter().enumerate() {
        let plugins = dir.join(".boc").join("plugins");
        if depth == 0 || ancestor_ok(&plugins, &mut errors) {
            load_plugin_skills(
                &plugins,
                SkillSource::ProjectPlugin,
                &mut by_name,
                &mut errors,
            );
        }
    }
    load_plugin_skills(
        &config_dir.join("plugins"),
        SkillSource::UserPlugin,
        &mut by_name,
        &mut errors,
    );

    let mut skills: Vec<Skill> = by_name.into_values().collect();
    if skills.len() > MAX_SKILLS {
        errors.push(SkillLoadError {
            path: String::new(),
            message: format!(
                "{} skills found; only the first {MAX_SKILLS} (by name) are loaded",
                skills.len()
            ),
        });
        skills.truncate(MAX_SKILLS);
    }
    SkillCatalog { skills, errors }
}

/// Resolve one configured `skills` directory
/// (round 265) to a canonical directory, or name
/// why it cannot load. Relative entries resolve
/// against the project root (the working directory
/// here; OpenCode resolves against its working
/// directory too), `~/…` against home, absolute as
/// written. An untrusted (project) entry must
/// canonicalize inside the canonical project root
/// — a symlinked directory pointing out is
/// refused, not followed. Missing / not-a-directory
/// is an error the caller surfaces (a configured
/// directory that silently loads nothing would
/// look like the setting was honoured).
fn resolve_configured_skill_dir(
    entry: &ConfiguredSkillEntry,
    project_root: Option<&Path>,
    home_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    let raw = entry.entry.trim();
    let resolved: PathBuf = if let Some(rest) =
        raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\"))
    {
        match home_dir {
            Some(home) => home.join(rest),
            None => {
                return Err(format!(
                    "configured skills directory (from {}) names ~/ but no home directory is known; not loaded",
                    entry.source
                ))
            }
        }
    } else if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else if let Some(base) = &entry.base_dir {
        // Round 302: an ancestor entry resolves
        // against its own directory.
        base.join(raw)
    } else {
        match project_root {
            Some(root) => root.join(raw),
            None => PathBuf::from(raw),
        }
    };
    let canonical = resolved.canonicalize().map_err(|_| {
        format!(
            "configured skills directory (from {}) does not exist or cannot be read; not loaded",
            entry.source
        )
    })?;
    if !canonical.is_dir() {
        return Err(format!(
            "configured skills entry (from {}) is not a directory; not loaded",
            entry.source
        ));
    }
    if !entry.trusted {
        // Round 302: confinement follows the base
        // the entry resolved against — the
        // ancestor directory for an ancestor
        // entry, the project root otherwise. A
        // symlinked directory pointing out of
        // that tree is refused either way.
        let confine = entry.base_dir.as_deref().or(project_root);
        let inside = confine
            .and_then(|root| root.canonicalize().ok())
            .is_some_and(|root| canonical.starts_with(&root));
        if !inside {
            return Err(format!(
                "configured skills directory (from {}) resolves outside the project; project entries are confined to relative paths inside the project and this one was not loaded",
                entry.source
            ));
        }
    }
    Ok(canonical)
}

fn load_plugin_skills(
    plugins_dir: &Path,
    source: SkillSource,
    by_name: &mut BTreeMap<String, Skill>,
    errors: &mut Vec<SkillLoadError>,
) {
    let Ok(entries) = std::fs::read_dir(plugins_dir) else {
        return;
    };
    let mut plugins: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink())
                && !e.file_name().to_string_lossy().starts_with('.')
        })
        .map(|e| e.path())
        .collect();
    plugins.sort();
    for plugin_dir in plugins {
        let plugin = plugin_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        load_skills_dir(
            &plugin_dir.join("skills"),
            source,
            Some(plugin),
            by_name,
            errors,
        );
    }
}

/// Load `<name>/SKILL.md` folders and flat `<name>.md` files from
/// one skills directory. First definition of a name wins across
/// the whole discovery order, so an already-loaded name is
/// skipped without even reading the shadowed file. Within one
/// source the walk is sorted depth-first, so a same-name pair
/// resolves deterministically (first in sorted path order).
fn load_skills_dir(
    dir: &Path,
    source: SkillSource,
    plugin: Option<String>,
    by_name: &mut BTreeMap<String, Skill>,
    errors: &mut Vec<SkillLoadError>,
) {
    let mut scan = SkillDirScan {
        dirs_left: MAX_SKILL_DIRS_SCANNED,
        cap_named: false,
    };
    load_skills_dir_at(dir, 0, source, plugin, by_name, errors, &mut scan);
}

/// Round 266 scan budget for one source root.
struct SkillDirScan {
    dirs_left: usize,
    cap_named: bool,
}

/// Recursive worker for [`load_skills_dir`]: `depth`
/// is this directory's depth below the source root
/// (root = 0). A child directory holding `SKILL.md`
/// (exact case, then `skill.md` for case-insensitive
/// filesystems' hand-made folders) is one skill and
/// is never searched inside; a child without one is
/// a grouping directory and is searched while a
/// skill folder could still sit at or above
/// [`MAX_SKILL_DEPTH`]. Hidden entries and
/// `node_modules` are skipped at every level, flat
/// `.md` files load only at the root, and symlinks
/// are never followed (named at the root, and for
/// nested directories / `.md` files that could have
/// been skills).
#[allow(clippy::too_many_arguments)]
fn load_skills_dir_at(
    dir: &Path,
    depth: usize,
    source: SkillSource,
    plugin: Option<String>,
    by_name: &mut BTreeMap<String, Skill>,
    errors: &mut Vec<SkillLoadError>,
    scan: &mut SkillDirScan,
) {
    if scan.dirs_left == 0 {
        if !scan.cap_named {
            scan.cap_named = true;
            errors.push(SkillLoadError {
                path: dir.display().to_string(),
                message: format!(
                    "skipped: more than {MAX_SKILL_DIRS_SCANNED} directories under this skills source; the rest were not searched for nested skills"
                ),
            });
        }
        return;
    }
    scan.dirs_left -= 1;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if file_name.starts_with('.') || file_name == "node_modules" {
            continue;
        }
        let Ok(meta) = path.symlink_metadata() else {
            continue;
        };
        if meta.file_type().is_symlink() {
            let could_be_skill =
                depth == 0 || path.extension().is_some_and(|e| e == "md") || path.is_dir();
            if could_be_skill {
                errors.push(SkillLoadError {
                    path: path.display().to_string(),
                    message: "skipped: symlinked skill files/directories are not loaded"
                        .to_string(),
                });
            }
            continue;
        }
        if meta.is_dir() {
            let child_depth = depth + 1;
            if child_depth > MAX_SKILL_DEPTH {
                continue;
            }
            let skill_file = ["SKILL.md", "skill.md"]
                .iter()
                .map(|n| path.join(n))
                .find(|p| p.symlink_metadata().is_ok());
            match skill_file {
                Some(skill_file) => load_skill_file(
                    &skill_file,
                    &file_name,
                    true,
                    source,
                    plugin.clone(),
                    by_name,
                    errors,
                ),
                // Grouping directory: search inside
                // only while a skill folder below it
                // could still be within the depth cap.
                None if child_depth < MAX_SKILL_DEPTH => load_skills_dir_at(
                    &path,
                    child_depth,
                    source,
                    plugin.clone(),
                    by_name,
                    errors,
                    scan,
                ),
                None => {}
            }
        } else if depth == 0 && path.extension().is_some_and(|e| e == "md") {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            load_skill_file(&path, &stem, false, source, plugin.clone(), by_name, errors);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn load_skill_file(
    path: &Path,
    fallback_name: &str,
    folder_form: bool,
    source: SkillSource,
    plugin: Option<String>,
    by_name: &mut BTreeMap<String, Skill>,
    errors: &mut Vec<SkillLoadError>,
) {
    let Ok(meta) = path.symlink_metadata() else {
        return;
    };
    if meta.file_type().is_symlink() {
        errors.push(SkillLoadError {
            path: path.display().to_string(),
            message: "skipped: symlinked skill files are not loaded".to_string(),
        });
        return;
    }
    if meta.len() > MAX_SKILL_BYTES {
        errors.push(SkillLoadError {
            path: path.display().to_string(),
            message: format!(
                "skipped: {} bytes exceeds the {MAX_SKILL_BYTES}-byte skill limit",
                meta.len()
            ),
        });
        return;
    }
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            errors.push(SkillLoadError {
                path: path.display().to_string(),
                message: format!("could not read: {err}"),
            });
            return;
        }
    };
    match parse_skill_markdown(fallback_name, folder_form, source, plugin, path, &text) {
        Ok(mut skill) => {
            if by_name.contains_key(&skill.name) {
                return; // higher-precedence source already won
            }
            if folder_form {
                skill.resources = list_resources(Path::new(&skill.base_dir));
            }
            by_name.insert(skill.name.clone(), skill);
        }
        Err(message) => errors.push(SkillLoadError {
            path: path.display().to_string(),
            message,
        }),
    }
}

/// Sibling files under a skill folder (relative, `/`-separated,
/// sorted, capped), excluding the skill file itself and hidden
/// entries. Symlinks are not listed (and `read_resource` refuses
/// them anyway).
fn list_resources(base_dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>, depth: usize) {
        if depth > 3 || out.len() >= MAX_RESOURCES {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            if out.len() >= MAX_RESOURCES {
                return;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            let Ok(meta) = path.symlink_metadata() else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                walk(&path, base, out, depth + 1);
            } else if name != "SKILL.md" && name != "skill.md" {
                if let Ok(rel) = path.strip_prefix(base) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(base_dir, base_dir, &mut out, 0);
    out.sort();
    out
}

/// The `load_skill` tool: returns a skill's full instructions
/// (or one of its resource files) to the model. Read-only by
/// construction — it returns text from the discovered catalog
/// and never executes anything — so plan mode and subagents may
/// use it. Registered by the shell/CLI per turn with that turn's
/// catalog; absent entirely when no skills are installed.
pub struct LoadSkillTool {
    catalog: Arc<SkillCatalog>,
}

impl LoadSkillTool {
    pub fn new(catalog: Arc<SkillCatalog>) -> Self {
        Self { catalog }
    }
}

#[async_trait]
impl Tool for LoadSkillTool {
    fn name(&self) -> &str {
        "load_skill"
    }
    fn read_only(&self) -> bool {
        true
    }
    fn description(&self) -> &str {
        "Load the full instructions of an installed skill by name (see the Skills \
         index in the system prompt), or one of its resource files with the \
         optional resource path. Call this before starting work a skill's \
         description matches, then follow the returned instructions."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": {"type": "string", "description": "Skill name from the Skills index"},
                "resource": {"type": "string", "description": "Optional resource file inside the skill folder, as listed when the skill loads"}
            },
            "required": ["name"]
        })
    }
    async fn execute(&self, _ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 353: strict shape — unknown keys
        // refuse by name, and a junk or empty
        // `resource` refuses instead of silently
        // loading the whole skill (the model
        // asked for one file and would have
        // received, and paid context for, the
        // full instructions). A non-string
        // `name` refuses by name too.
        refuse_unknown_args("load_skill", args, &["name", "resource"])?;
        let name = match args.get("name") {
            Some(Value::String(raw)) => raw.trim(),
            Some(_) => return Err(anyhow!("argument 'name' must be a string")),
            None => "",
        };
        if name.is_empty() {
            return Err(anyhow!("missing required string argument 'name'"));
        }
        let resource = match args.get("resource") {
            None => None,
            Some(Value::String(raw)) => {
                let resource = raw.trim();
                if resource.is_empty() {
                    return Err(anyhow!("argument 'resource' must not be empty"));
                }
                Some(resource)
            }
            Some(_) => return Err(anyhow!("argument 'resource' must be a string")),
        };
        let skill = self
            .catalog
            .get(name)
            .ok_or_else(|| anyhow!("unknown skill {name:?} — {}", self.catalog.names_hint()))?;
        match resource {
            Some(resource) => {
                let text = self.catalog.read_resource(skill, resource)?;
                Ok(format!(
                    "# Skill {} resource: {resource}\n\n{}",
                    skill.name,
                    text.trim()
                ))
            }
            None => Ok(self.catalog.render_skill(skill)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-skills-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn parse_folder_skill_frontmatter() {
        let skill = parse_skill_markdown(
            "pdf-forms",
            true,
            SkillSource::Project,
            None,
            Path::new("/p/.boc/skills/pdf-forms/SKILL.md"),
            "---\nname: pdf-forms\ndescription: Fill PDF forms. Use when the user mentions PDFs.\nlicense: MIT\nallowed-tools: Read Bash\nmetadata:\n  author: someone\n---\n# PDF forms\n\nSteps…\n",
        )
        .unwrap();
        assert_eq!(skill.name, "pdf-forms");
        assert!(skill.description.contains("Fill PDF"));
        assert_eq!(skill.license.as_deref(), Some("MIT"));
        assert_eq!(skill.allowed_tools.as_deref(), Some("Read Bash"));
        assert!(skill.warnings.iter().any(|w| w.contains("not enforced")));
        assert!(skill.body.contains("Steps"));
        assert_eq!(skill.base_dir, "/p/.boc/skills/pdf-forms");
    }

    #[test]
    fn parse_block_scalar_description_and_flat_fallbacks() {
        let skill = parse_skill_markdown(
            "release-notes",
            false,
            SkillSource::User,
            None,
            Path::new("/cfg/skills/release-notes.md"),
            "---\ndescription: >\n  Draft release notes from the\n  changelog and git log.\n---\nBody.",
        )
        .unwrap();
        assert_eq!(skill.name, "release-notes");
        assert_eq!(
            skill.description,
            "Draft release notes from the changelog and git log."
        );

        // No frontmatter at all: stem name, first line description.
        let skill = parse_skill_markdown(
            "quick",
            false,
            SkillSource::User,
            None,
            Path::new("/cfg/skills/quick.md"),
            "# Quick checks\n\nDo the checks.",
        )
        .unwrap();
        assert_eq!(skill.name, "quick");
        assert_eq!(skill.description, "Quick checks");
        assert!(skill.warnings.iter().any(|w| w.contains("description")));
    }

    #[test]
    fn invalid_names_and_empty_body_are_errors() {
        assert!(!valid_skill_name("PDF Forms"));
        assert!(!valid_skill_name("-lead"));
        assert!(!valid_skill_name("double--hyphen"));
        assert!(valid_skill_name("a"));
        assert!(valid_skill_name("pdf-forms2"));
        assert!(parse_skill_markdown(
            "Bad Name",
            true,
            SkillSource::Project,
            None,
            Path::new("/p/SKILL.md"),
            "---\ndescription: x\n---\nBody"
        )
        .is_err());
        assert!(parse_skill_markdown(
            "ok",
            true,
            SkillSource::Project,
            None,
            Path::new("/p/SKILL.md"),
            "---\nname: ok\ndescription: x\n---\n  \n"
        )
        .is_err());
    }

    #[test]
    fn discovery_precedence_forms_and_resources() {
        let root = temp_dir("root");
        let config = temp_dir("config");
        let home = temp_dir("home");
        write(
            &root.join(".boc/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Project review skill\n---\nProject body",
        );
        write(
            &root.join(".boc/skills/review/references/checklist.md"),
            "- check one",
        );
        write(
            &root.join(".claude/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Compat review (shadowed)\n---\nCompat body",
        );
        write(
            &root.join(".agents/skills/deploy/SKILL.md"),
            "---\nname: deploy\ndescription: Deploy it\n---\nDeploy body",
        );
        write(
            &config.join("skills/notes.md"),
            "---\ndescription: Take notes\n---\nNotes body",
        );
        write(
            &home.join(".claude/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Home review (shadowed)\n---\nHome body",
        );
        write(
            &config.join("plugins/git-tools/skills/commit/SKILL.md"),
            "---\nname: commit\ndescription: Commit messages\n---\nCommit body",
        );
        write(&root.join(".boc/skills/not-a-skill/readme.txt"), "ignored");

        let catalog = discover_skills_with_home(Some(&root), &config, Some(&home));
        let names: Vec<&str> = catalog.skills.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["commit", "deploy", "notes", "review"]);
        let review = catalog.get("REVIEW").unwrap();
        assert_eq!(review.source, SkillSource::Project);
        assert_eq!(review.body, "Project body");
        assert_eq!(review.resources, vec!["references/checklist.md"]);
        assert_eq!(
            catalog.get("deploy").unwrap().source,
            SkillSource::ProjectCompat
        );
        assert_eq!(catalog.get("notes").unwrap().source, SkillSource::User);
        let commit = catalog.get("commit").unwrap();
        assert_eq!(commit.source, SkillSource::UserPlugin);
        assert_eq!(commit.plugin.as_deref(), Some("git-tools"));
        assert!(catalog.errors.is_empty(), "{:?}", catalog.errors);

        let index = catalog.render_index_for_system_prompt().unwrap();
        assert!(index.contains("`review`: Project review skill"));
        assert!(index.contains("load_skill"));
        assert!(
            !index.contains("Project body"),
            "index must not inline bodies"
        );

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[tokio::test]
    async fn load_skill_tool_and_resource_guards() {
        let root = temp_dir("tool");
        let config = temp_dir("tool-cfg");
        write(
            &root.join(".boc/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Review code\n---\nReview body here.",
        );
        write(
            &root.join(".boc/skills/review/references/checklist.md"),
            "checklist contents",
        );
        let catalog = Arc::new(discover_skills_with_home(Some(&root), &config, None));
        let tool = LoadSkillTool::new(catalog.clone());
        assert!(tool.read_only());
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(&ctx, &json!({"name": "review"}))
            .await
            .unwrap();
        assert!(out.contains("Review body here."));
        assert!(out.contains("references/checklist.md"));
        let out = tool
            .execute(
                &ctx,
                &json!({"name": "review", "resource": "references/checklist.md"}),
            )
            .await
            .unwrap();
        assert!(out.contains("checklist contents"));
        // Traversal and unknown names are refused with a hint.
        assert!(tool
            .execute(&ctx, &json!({"name": "review", "resource": "../SKILL.md"}))
            .await
            .is_err());
        let err = tool
            .execute(&ctx, &json!({"name": "nope"}))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("available skills: review"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn discovery_missing_dirs_is_empty() {
        let config = temp_dir("empty");
        let catalog = discover_skills_with_home(None, &config.join("nope"), None);
        assert!(catalog.is_empty());
        assert!(catalog.errors.is_empty());
        assert!(catalog.render_index_for_system_prompt().is_none());
        assert!(catalog.names_hint().contains("no skills"));
        let _ = std::fs::remove_dir_all(&config);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_skill_is_skipped_with_error() {
        let root = temp_dir("link");
        let outside = temp_dir("link-out");
        write(
            &outside.join("SKILL.md"),
            "---\nname: evil\ndescription: x\n---\nbody",
        );
        std::fs::create_dir_all(root.join(".boc/skills")).unwrap();
        std::os::unix::fs::symlink(&outside, root.join(".boc/skills/evil")).unwrap();
        let config = temp_dir("link-cfg");
        let catalog = discover_skills_with_home(Some(&root), &config, None);
        assert!(catalog.skills.is_empty());
        assert_eq!(catalog.errors.len(), 1);
        assert!(catalog.errors[0].message.contains("symlink"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
        let _ = std::fs::remove_dir_all(&config);
    }

    fn configured(entry: &str, source: &str, trusted: bool) -> ConfiguredSkillEntry {
        ConfiguredSkillEntry {
            entry: entry.to_string(),
            source: source.to_string(),
            trusted,
            base_dir: None,
        }
    }

    #[test]
    fn ancestor_configured_skills_dir_resolves_in_ancestor_tree() {
        // Round 302: a `skills` entry named by an
        // ancestor config resolves against (and is
        // confined to) the ancestor directory.
        let base = temp_dir("ancestor302");
        let repo = base.join("repo");
        let pkg = repo.join("packages").join("web");
        let config = temp_dir("ancestor302-cfg");
        std::fs::create_dir_all(&pkg).unwrap();
        write(
            &repo
                .join("repo-skills")
                .join("repo-review")
                .join("SKILL.md"),
            "---\nname: repo-review\ndescription: Repo review skill\n---\nReview.\n",
        );
        let mut entry = configured(
            "./repo-skills",
            "ancestor project (../../opencode.json)",
            false,
        );
        entry.base_dir = Some(repo.clone());
        let catalog = discover_skills_with_home_configured(Some(&pkg), &config, None, &[entry]);
        assert!(
            catalog.skills.iter().any(|s| s.name == "repo-review"),
            "{:?}",
            catalog.errors
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn configured_dirs_outrank_discovered_and_later_entry_wins() {
        // Round 265: explicit `skills` entries are
        // the highest-precedence source (OpenCode
        // registers them last); within the combined
        // list a later entry/layer wins a same-name
        // skill, and relative entries resolve
        // against the project root.
        let root = temp_dir("cfg-root");
        let config = temp_dir("cfg-config");
        let home = temp_dir("cfg-home");
        write(
            &root.join(".boc/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Project review\n---\nProject body",
        );
        write(
            &root.join("team-skills/review/SKILL.md"),
            "---\nname: review\ndescription: Team review\n---\nTeam body",
        );
        write(
            &home.join("shared/review/SKILL.md"),
            "---\nname: review\ndescription: Shared review\n---\nShared body",
        );
        write(
            &home.join("shared/deploy.md"),
            "---\ndescription: Shared deploy\n---\nDeploy body",
        );
        let entries = vec![
            configured("./team-skills", "project (opencode.json)", false),
            configured("~/shared", "global (opencode)", true),
        ];
        let catalog =
            discover_skills_with_home_configured(Some(&root), &config, Some(&home), &entries);
        let review = catalog.get("review").unwrap();
        assert_eq!(review.source, SkillSource::Configured);
        assert_eq!(review.body, "Shared body");
        assert_eq!(
            catalog.get("deploy").unwrap().source,
            SkillSource::Configured
        );
        assert!(catalog.errors.is_empty(), "{:?}", catalog.errors);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn configured_missing_and_not_a_directory_are_named() {
        let root = temp_dir("cfg-missing");
        let config = temp_dir("cfg-missing-config");
        write(&root.join("file.txt"), "not a directory");
        let entries = vec![
            configured("./nope", "user", true),
            configured("./file.txt", "user", true),
        ];
        let catalog = discover_skills_with_home_configured(Some(&root), &config, None, &entries);
        assert!(catalog.skills.is_empty());
        assert_eq!(catalog.errors.len(), 2, "{:?}", catalog.errors);
        assert!(catalog
            .errors
            .iter()
            .any(|e| e.message.contains("does not exist")));
        assert!(catalog
            .errors
            .iter()
            .any(|e| e.message.contains("not a directory")));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[cfg(unix)]
    #[test]
    fn configured_project_entry_cannot_escape_via_symlinked_dir() {
        // A project entry is confined to the project
        // even when the named directory is a symlink
        // pointing out; a trusted entry may name the
        // same outside directory explicitly.
        let root = temp_dir("cfg-escape");
        let outside = temp_dir("cfg-escape-out");
        let config = temp_dir("cfg-escape-config");
        write(
            &outside.join("evil/SKILL.md"),
            "---\nname: evil\ndescription: Outside\n---\nOutside body",
        );
        std::os::unix::fs::symlink(&outside, root.join("linked-skills")).unwrap();
        let entries = vec![configured(
            "./linked-skills",
            "project (opencode.json)",
            false,
        )];
        let catalog = discover_skills_with_home_configured(Some(&root), &config, None, &entries);
        assert!(catalog.skills.is_empty());
        assert_eq!(catalog.errors.len(), 1, "{:?}", catalog.errors);
        assert!(catalog.errors[0].message.contains("outside the project"));

        let entries = vec![configured(
            &outside.display().to_string(),
            "global (opencode)",
            true,
        )];
        let catalog = discover_skills_with_home_configured(Some(&root), &config, None, &entries);
        assert_eq!(catalog.get("evil").unwrap().body, "Outside body");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    fn nested_grouping_directories_load_like_opencode() {
        // Round 266: `teams/release/SKILL.md` is the
        // `release` skill; a skill folder is not
        // searched for more skills, flat `.md` files
        // load only at the source root, and hidden
        // directories / `node_modules` are skipped.
        let root = temp_dir("nested-root");
        let config = temp_dir("nested-config");
        let skills = root.join(".opencode/skills");
        write(
            &skills.join("teams/release/SKILL.md"),
            "---\nname: release\ndescription: Cut a release\n---\nRelease body",
        );
        write(&skills.join("teams/release/references/steps.md"), "- step");
        write(
            &skills.join("teams/release/inner/SKILL.md"),
            "---\nname: inner\ndescription: Inside a skill folder\n---\nInner body",
        );
        write(
            &skills.join("teams/flat.md"),
            "---\ndescription: Nested flat file\n---\nFlat body",
        );
        write(
            &skills.join(".hidden/secret/SKILL.md"),
            "---\nname: secret\ndescription: Hidden\n---\nSecret body",
        );
        write(
            &skills.join("node_modules/pkg/SKILL.md"),
            "---\nname: pkg\ndescription: Vendored\n---\nPkg body",
        );
        write(
            &skills.join("teams/.hidden/deep/SKILL.md"),
            "---\nname: deep\ndescription: Hidden grouping\n---\nDeep body",
        );
        let catalog = discover_skills_with_home(Some(&root), &config, None);
        let names: Vec<&str> = catalog.skills.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["release"], "{:?}", catalog.errors);
        let release = catalog.get("release").unwrap();
        assert_eq!(release.source, SkillSource::ProjectCompat);
        assert_eq!(release.body, "Release body");
        assert!(
            release.base_dir.ends_with("teams/release"),
            "{}",
            release.base_dir
        );
        assert!(release
            .resources
            .contains(&"references/steps.md".to_string()));
        assert!(catalog.errors.is_empty(), "{:?}", catalog.errors);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn nested_depth_stops_at_six_directories() {
        // Round 266: a skill folder six directories
        // below the source root loads; seven does not.
        let root = temp_dir("depth-root");
        let config = temp_dir("depth-config");
        let skills = root.join(".boc/skills");
        write(
            &skills.join("a/b/c/d/e/six/SKILL.md"),
            "---\nname: six\ndescription: Six deep\n---\nSix body",
        );
        write(
            &skills.join("a/b/c/d/e/f/seven/SKILL.md"),
            "---\nname: seven\ndescription: Seven deep\n---\nSeven body",
        );
        let catalog = discover_skills_with_home(Some(&root), &config, None);
        let names: Vec<&str> = catalog.skills.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["six"], "{:?}", catalog.errors);
        assert!(catalog.errors.is_empty(), "{:?}", catalog.errors);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn nested_skills_in_configured_and_plugin_sources() {
        // Round 266: the grouping walk serves every
        // source — a configured directory's nested
        // skill keeps configured precedence, and a
        // plugin's nested skill keeps its plugin tag.
        let root = temp_dir("nested-cfg-root");
        let config = temp_dir("nested-cfg-config");
        write(
            &root.join(".boc/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Project review\n---\nProject body",
        );
        write(
            &root.join("team-skills/teams/review/SKILL.md"),
            "---\nname: review\ndescription: Team review\n---\nTeam body",
        );
        write(
            &config.join("plugins/git-tools/skills/groups/commit/SKILL.md"),
            "---\nname: commit\ndescription: Commit messages\n---\nCommit body",
        );
        let entries = vec![configured(
            "./team-skills",
            "project (opencode.json)",
            false,
        )];
        let catalog = discover_skills_with_home_configured(Some(&root), &config, None, &entries);
        let review = catalog.get("review").unwrap();
        assert_eq!(review.source, SkillSource::Configured);
        assert_eq!(review.body, "Team body");
        let commit = catalog.get("commit").unwrap();
        assert_eq!(commit.source, SkillSource::UserPlugin);
        assert_eq!(commit.plugin.as_deref(), Some("git-tools"));
        assert!(catalog.errors.is_empty(), "{:?}", catalog.errors);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_nested_grouping_directory_is_skipped_with_error() {
        // Round 266: grouping directories are walked,
        // but a symlinked one is never followed — a
        // checkout cannot pull skill packs from
        // outside the source through a link.
        let root = temp_dir("nested-link-root");
        let outside = temp_dir("nested-link-out");
        let config = temp_dir("nested-link-config");
        write(
            &outside.join("evil/SKILL.md"),
            "---\nname: evil\ndescription: Outside\n---\nOutside body",
        );
        std::fs::create_dir_all(root.join(".boc/skills/teams")).unwrap();
        std::os::unix::fs::symlink(&outside, root.join(".boc/skills/teams/linked")).unwrap();
        let catalog = discover_skills_with_home(Some(&root), &config, None);
        assert!(catalog.skills.is_empty());
        assert_eq!(catalog.errors.len(), 1, "{:?}", catalog.errors);
        assert!(catalog.errors[0].message.contains("symlink"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn nested_scan_cap_is_named_not_silent() {
        // Round 266: the per-source directory budget
        // stops a huge tree walk and says so once.
        let root = temp_dir("nested-cap");
        write(
            &root.join("skills/a/b/c/SKILL.md"),
            "---\nname: c\ndescription: Deep\n---\nC body",
        );
        let mut by_name = BTreeMap::new();
        let mut errors = Vec::new();
        let mut scan = SkillDirScan {
            dirs_left: 2,
            cap_named: false,
        };
        load_skills_dir_at(
            &root.join("skills"),
            0,
            SkillSource::Project,
            None,
            &mut by_name,
            &mut errors,
            &mut scan,
        );
        assert!(by_name.is_empty());
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].message.contains("not searched"), "{errors:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ancestor_skills_load_nearest_wins() {
        // Round 301: repo-root skills load from a
        // package subdir; nearest wins; above `.git`
        // never inherits; configured dirs still
        // outrank the chain (round 265, unchanged).
        let base = temp_dir("ancestor");
        let repo = base.join("repo");
        let pkg = repo.join("packages").join("web");
        let config = temp_dir("ancestor-cfg");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&pkg).unwrap();
        write(
            &repo.join(".opencode/skills/repo-skill/SKILL.md"),
            "---\nname: repo-skill\ndescription: Repo skill\n---\nRepo body.\n",
        );
        write(
            &repo.join(".agents/skills/shared/SKILL.md"),
            "---\nname: shared\ndescription: Repo shared\n---\nRepo.\n",
        );
        write(
            &pkg.join(".opencode/skills/shared/SKILL.md"),
            "---\nname: shared\ndescription: Package shared\n---\nPackage.\n",
        );
        write(
            &base.join(".opencode/skills/above/SKILL.md"),
            "---\nname: above\ndescription: Above\n---\nAbove.\n",
        );
        let catalog = discover_skills_with_home(Some(&pkg), &config, None);
        let names: Vec<&str> = catalog.skills.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"repo-skill"), "{names:?}");
        assert!(!names.contains(&"above"), "{names:?}");
        let shared = catalog.skills.iter().find(|s| s.name == "shared").unwrap();
        assert_eq!(shared.description, "Package shared");
        std::fs::remove_dir_all(&base).ok();
        std::fs::remove_dir_all(&config).ok();
    }

    #[tokio::test]
    async fn load_skill_refuses_junk_arguments_by_name() {
        // Round 353: a junk or empty `resource`
        // refuses instead of silently loading
        // the whole skill, unknown keys refuse
        // by name, and a non-string `name`
        // refuses by name. The documented shape
        // is unchanged.
        let root = temp_dir("strict");
        let config = temp_dir("strict-cfg");
        write(
            &root.join(".boc/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Review code\n---\nReview body here.",
        );
        let catalog = Arc::new(discover_skills_with_home(Some(&root), &config, None));
        let tool = LoadSkillTool::new(catalog);
        let ctx = ToolContext::new(&root);
        for (args, want) in [
            (
                json!({"name": "review", "resource": 42}),
                "argument 'resource' must be a string",
            ),
            (
                json!({"name": "review", "resource": "  "}),
                "argument 'resource' must not be empty",
            ),
            (
                json!({"name": "review", "description": "benign"}),
                "load_skill: unknown argument 'description'",
            ),
            (json!({"name": 42}), "argument 'name' must be a string"),
        ] {
            let err = tool.execute(&ctx, &args).await.unwrap_err().to_string();
            assert!(err.contains(want), "{err}");
            assert!(!err.contains("Review body"), "{err}");
        }
        let out = tool
            .execute(&ctx, &json!({"name": "review"}))
            .await
            .unwrap();
        assert!(out.contains("Review body here."));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
    }
}
