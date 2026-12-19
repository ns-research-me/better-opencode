//! Better OpenCode core: agent loop, providers, MCP catalog, sessions,
//! permissions, diff, terminal, task list, edit snapshots (undo),
//! read-only subagents, LSP diagnostics, gated web fetch/search,
//! Markdown custom/plugin slash commands, the multi-file
//! `apply_patch` envelope tool (round 243; validate-all-first,
//! exact context, snapshots + formatters like write/edit),
//! custom agents
//! (Markdown + JSON config + global OpenCode dir,
//! rounds 216-221), opt-in formatters after write/edit
//! (`formatters`, round 222; user/global config enables,
//! project config only tightens), a small model for
//! titles/compaction summaries (`small_model`, round 224;
//! trusted config layers only), live merged trusted
//! OpenCode config for providers/default model/MCP
//! (`merged_config`, round 226; project config cannot
//! redirect providers or add server commands),
//! read-only config inspection
//! (`config::inspect_config`: unknown/typo'd keys named, secrets
//! redacted, behind `boc config`), static shell
//! completion scripts for the CLI (`completions`: bash/zsh/fish/
//! PowerShell from one command spec), AGENTS.md project
//! instructions, MEMORY.md memory files (gated `remember` tool),
//! full-text session search, provider-reported token usage +
//! cost accounting, Markdown skills (load_skill), lifecycle hooks
//! (project hooks opt-in only), a check-only
//! auto-update stub (no endpoint, installer or signing yet),
//! git worktree sessions (isolated checkout + `boc/<slug>` branch
//! per session), one shared sessions-database location for shell
//! and CLI with legacy migration (`paths`), session export/import (Markdown + round-trippable
//! JSON backup/restore, system messages and project binding dropped
//! on import unless explicitly kept), per-hunk diff accept/reject over the undo
//! snapshots, and multi-tab PTY terminals. Headless and testable;
//! Tauri shell on top. Round 267 adds read-only Models.dev
//! catalog browsing (`catalog`, behind `boc models --catalog`;
//! explicit fetch, no key sent, nothing installed).
pub mod agent;
pub mod agents;
pub mod auth;
pub mod catalog;
pub mod commands;
pub mod compaction;
pub mod completions;
pub mod config;
pub mod custom_tools;
pub mod diff;
pub mod doctor;
pub mod export;
pub mod formatters;
#[cfg(test)]
mod fuzz_tests;
pub mod hooks;
pub mod instructions;
pub mod keyring_store;
pub mod lsp;
pub mod mcp;
pub mod memory;
pub mod mentions;
pub mod merged_config;
pub mod oauth;
pub mod patch;
pub mod paths;
pub mod permissions;
pub mod policies;
pub mod provider;
pub mod question;
pub mod sessions;
pub mod share;
pub mod shell_escape;
pub mod skills;
pub mod small_model;
pub mod snapshots;
pub mod subagent;
pub mod terminal;
pub mod time;
pub mod todos;
pub mod tools;
pub mod types;
pub mod update;
pub mod usage;
pub mod variants;
pub mod web;
pub mod worktrees;
pub use types::*;

/// Streaming agent-loop surface, re-exported for the shell: build an
/// [`agent::OpenAiProvider`], wrap persisted rules in an
/// [`agent::PermissionGateHook`] with an async prompt, then
/// `AgentLoop::run_messages_streaming` (callback) or
/// `run_messages_streaming_with_channel`, forwarding each
/// [`agent::AgentEvent`] (serde adjacently-tagged) to the UI.
pub use agent::{
    AgentEvent, AgentLoop, AskOutcome, CancelToken, ChatProvider, OpenAiProvider,
    PermissionGateHook, SyncApprovalGate, ToolPermissionGate, DEFAULT_MAX_STEPS,
    TURN_CANCELLED_MESSAGE,
};
pub use agents::{
    agent_mention_reports_section, parse_agent_mentions, resolve_command_agent,
    resolve_subagent_agent, AgentMention, AgentMentionOutcome, AgentMentionPlan, CommandAgentPlan,
    MAX_AGENT_MENTIONS,
};
pub use compaction::{
    compact_messages, compact_messages_manual, estimate_messages_tokens, parse_compaction_buffer,
    prune_old_tool_outputs, CompactionBuffer, CompactionConfig, CompactionOutcome,
    CompactionSettings, ManualCompaction, ManualCompactionSkip, PruneOutcome, MANUAL_KEEP_RECENT,
    PRUNED_TOOL_OUTPUT_PREFIX,
};
pub use custom_tools::{
    discover_custom_tools, discover_custom_tools_with_global, project_tools_enabled,
    run_custom_tool, run_custom_tool_with_context, CustomTool, CustomToolCatalog,
    CustomToolLoadError, CustomToolSource, ENABLE_PROJECT_TOOLS_ENV,
};
pub use diff::{
    apply_hunk_decisions, diff_hunks, parse_hunk_selection, DiffHunk, HunkLine, HunkLineKind,
    HUNK_CONTEXT,
};
pub use doctor::{run_doctor, CheckStatus, DoctorCheck, DoctorOptions, DoctorReport};
pub use export::{
    archive_duplicate_copies, ensure_extension, export_file_name, export_from_store,
    export_from_store_with_options, find_duplicate_groups, find_duplicate_session, import_session,
    import_session_with_binding, import_session_with_binding_options, import_session_with_options,
    parse_session_export, plan_duplicate_archive, render_session_json, render_session_markdown,
    restore_sessions, restore_sessions_with_options, DedupeReport, DuplicateArchiveCandidate,
    DuplicateArchiveOutcome, DuplicateArchivePlan, DuplicateArchiveSkip, DuplicateGroup,
    DuplicateGroupMember, DuplicateMatch, ExportFormat, ImportAttempt, ImportBinding,
    ImportOutcome, ImportedSession, RestoreOutcome,
};
pub use hooks::{
    discover_hooks, HookCatalog, HookContext, HookEvent, HookExecution, HookOutcome, HookSet,
    HookStatus,
};
pub use instructions::{
    load_instructions, load_instructions_with_configured, plan_init, write_init,
    ConfiguredInstructionEntry, InitCommand, InitOutcome, InitPlan, InstructionCatalog,
};
pub use lsp::{
    all_server_statuses, global_pool, normalize_server_id, LspDiagnosticsTool, LspLanguage,
    LspLaunch, LspPool, LspServerDef, LspSettings,
};
pub use memory::{
    append_memory, load_memory, MemoryCatalog, MemoryScope, MemorySearchTool, RememberTool,
};
pub use mentions::{
    attach_files, attach_text_contents, expand_mentions, expand_mentions_excluding,
    list_project_files, list_project_files_with_watcher, parse_mention_tokens, parse_mentions,
    parse_resource_mention, parse_resource_mentions, AttachedFileKind, AttachedFileOutcome,
    AttachedFiles, AttachedImageFile, McpResourceMention, MentionExpansion, MentionOutcome,
    MentionStatus, MentionToken, MAX_ATTACHED_FILES, MAX_ATTACHED_FILE_BYTES,
    MAX_ATTACHED_TEXT_CHARS_EACH, MAX_ATTACHED_TEXT_CHARS_TOTAL, MAX_UPLOADED_TEXT_CHARS_EACH,
    MAX_UPLOADED_TEXT_CHARS_TOTAL,
};
pub use paths::{
    canonical_sessions_db_path, inspect_sessions_db, legacy_sessions_db_path, project_chain_dirs,
    resolve_default_sessions_db, resolve_sessions_db, SessionsDbResolution, SessionsDbState,
    MAX_PROJECT_ANCESTORS,
};
pub use provider::{
    api_key_env_chain, guard_sampling_for_preset, parse_config_reasoning_effort,
    parse_config_response_format, parse_config_tool_choice, parse_parallel_tool_calls,
    parse_reasoning_effort, parse_response_format, parse_tool_choice, parse_verbosity,
    reasoning_effort_allowed_for_preset, resolve_api_key_with_env, strip_sampling_for_preset,
    validate_frequency_penalty, validate_max_output_tokens, validate_min_p,
    validate_presence_penalty, validate_seed, validate_stop_sequences, validate_temperature,
    validate_top_k, validate_top_p, OpenAiClient, ReasoningEffort, ResolvedSampling,
    ResponseFormat, RetryPolicy, SamplingParams, SamplingSource, SseStreamParser, StreamEvent,
    ToolChoice, Verbosity, EXPERIENTIAL_LABS_BASE_URL, EXPERIENTIAL_LABS_CONTEXT_TOKENS,
    EXPERIENTIAL_LABS_MAX_OUTPUT_TOKENS, EXPERIENTIAL_LABS_MODEL_ID, EXPERIENTIAL_LABS_MODEL_NAME,
    EXPERIENTIAL_LABS_PRESET_ID, EXPERIENTIAL_LABS_REASONING_EFFORTS, MAX_MIN_P, MAX_OUTPUT_TOKENS,
    MAX_PENALTY, MAX_PROVIDER_RETRIES, MAX_SEED, MAX_STOP_SEQUENCES, MAX_STOP_SEQUENCE_CHARS,
    MAX_TEMPERATURE, MAX_TOP_K, MAX_TOP_P, MIN_PENALTY, REASONING_EFFORT_VALUES,
    RESPONSE_FORMAT_VALUES, TOOL_CHOICE_VALUES, VERBOSITY_VALUES,
};
pub use question::{
    format_answers, parse_questions, validate_answers, QuestionAnswers, QuestionOption,
    QuestionTool, UserQuestion,
};
pub use share::{
    create_share, create_share_with_options, ensure_share_not_revoked, import_share, parse_share,
    parse_share_value, redact_share_text, redact_share_value, render_share_markdown, ParsedShare,
    ShareMode, ShareOutcome, ShareRedaction, ShareSettings, MAX_SHARE_BUNDLE_BYTES,
    MAX_SHARE_LINK_CHARS, SHARE_FORMAT, SHARE_LINK_PREFIX, SHARE_VERSION,
};
pub use shell_escape::{
    format_shell_escape_message, parse_bang_input, run_shell_escape, run_shell_escape_with_shell,
    shell_command, validate_shell, BangInput, ShellEscapeResult, ShellSettings, KNOWN_SHELLS,
};
pub use skills::{
    discover_skills, discover_skills_with_configured, ConfiguredSkillEntry, LoadSkillTool, Skill,
    SkillCatalog,
};
pub use small_model::{
    discover_small_model, discover_small_model_with_global, generate_session_summary,
    generate_session_summary_with_usage, generate_session_title,
    generate_session_title_with_prompt, generate_session_title_with_usage, parse_model_selector,
    resolve_job_model, resolve_small_model, resolve_system_job, sanitize_generated_title,
    sanitize_session_summary, session_summary_input, split_small_model, valid_small_model,
    ModelSelector, ResolvedJob, SmallModelSettings, SystemAgentJob, SystemJobKind,
    MAX_GENERATED_TITLE_CHARS, MAX_SESSION_SUMMARY_CHARS,
};
pub use snapshots::{
    DiffReview, FileSnapshot, HunkReviewOutcome, SnapshotSettings, SnapshotState, SnapshotStore,
    UndoOutcome,
};
pub use subagent::{
    new_child_session_cell, parse_subagent_depth_value, plan_child_model, plan_child_sampling,
    ChildModelPlan, ChildModelSelection, ChildSamplingPlan, ChildSessionCell, ChildSessionTarget,
    SubagentDepthSettings, SubagentEvent, SubagentEventSink, TaskTool,
    MAX_CONFIGURED_SUBAGENT_DEPTH, SUPPORTED_SUBAGENT_DEPTH,
};
pub use terminal::{TerminalManager, TerminalSession, TerminalTabInfo, MAX_TERMINAL_TABS};
pub use todos::{render_todos, TodoItem, TodoPriority, TodoStatus, TodoStore};
pub use usage::{
    resolve_pricing, summarize as summarize_usage, usage_stats_window, valid_usage_kind,
    validate_usage_stats_request, KindUsage, ModelPricing, UsageRecord, UsageStats,
    UsageStatsReport, UsageSummary, USAGE_KINDS,
};
pub use web::{
    fetch_url, fetch_url_with_options, parse_web_fetch_args, parse_websearch_value, web_search,
    web_search_with_backend, WebConfig, WebFetchFormat, WebFetchOptions, WebFetchTool,
    WebSearchSettings, WebSearchTool,
};
pub use worktrees::{
    create_worktree, create_worktree_in, current_branch, list_worktrees, managed_worktrees_dir,
    prune_worktrees, remove_worktree, repo_root, resolve_worktree_directory, slugify,
    validate_worktree_directory, CreatedWorktree, RemovedWorktree, WorktreeInfo, WorktreeSettings,
};
