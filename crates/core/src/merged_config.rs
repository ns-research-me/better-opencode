//! Live merged OpenCode config (round 226, parity
//! rows 5/6): an existing OpenCode setup's providers,
//! default model and MCP servers work without a
//! one-time `boc import` copy. Agents (221),
//! formatters (222) and the small model (224) already
//! merged live; providers/MCP/model were import-only,
//! so editing `~/.config/opencode/opencode.json`
//! changed nothing here until re-imported.
//!
//! Layering mirrors formatters/small model, because
//! the safety shape is the same kind: a provider
//! endpoint receives conversation content and an MCP
//! server entry is a command to spawn, so only
//! trusted layers may define them — global
//! `~/.config/opencode/opencode.json(c)`
//! (`OPENCODE_CONFIG_DIR`), then an `OPENCODE_CONFIG`
//! file, then the user's own `config.json` /
//! `mcp.json`, later layer wins field-for-field. A
//! project `opencode.json(c)` naming providers, MCP
//! servers or a model is ignored with a warning: a
//! checkout must not redirect conversation content
//! to an endpoint the user did not choose, or
//! live-add a server command. (`boc import` remains
//! the explicit act that copies a project config
//! into user config.) Discovery is re-run per turn /
//! listing and never persists anything — merged
//! values live in memory only, so saving user config
//! cannot bake a global provider into it.
//!
//! Round 227 adds `disabled_providers` /
//! `enabled_providers`: the disabled list unions
//! across layers (a disable sticks, like MCP), the
//! enabled allowlist intersects (no layer widens
//! another's), and a project config may only
//! tighten both — restricting providers cannot
//! redirect content, so unlike provider/mcp/model
//! keys it is safe to honour from a checkout.
//! A single layer's empty allowlist is ignored
//! with a warning (a copied template must not
//! brick every provider); an intersection that
//! becomes empty is real and refuses everything.
//!
//! Round 228 adds the top-level `permission` key:
//! each layer's map becomes one per-turn
//! [`PermissionOverlay`] layer over the persisted
//! rules (never persisted itself). Trusted layers
//! (global / `OPENCODE_CONFIG` / user config) may
//! loosen, as the user's own definitions; a
//! project `permission` may only tighten — a
//! checkout can deny/ask more, never auto-allow.
//! Across layers a restriction sticks (any deny
//! denies, any ask asks; a sibling allow never
//! erases it), the same fail-safe shape as agent
//! overlays (220) and provider lists (227), so a
//! later layer cannot silently widen an earlier
//! restriction — remove the restriction where it
//! was written. The selected agent's own
//! `permission:` map layers over these in the
//! turn gate, and a config `deny` refuses even
//! under `--yes` (which only answers `ask`);
//! nothing here answers a permission or question
//! prompt. Patterns are never echoed: summaries
//! and warnings carry sources, tool names and
//! counts only.
//!
//! Round 229 adds `default_agent`: trusted layers
//! merge under user config (later wins), and a
//! project `default_agent` applies only when no
//! trusted/user layer sets one — and then only to
//! a project/built-in agent (resolution in
//! `crate::agents::resolve_default_agent`), so a
//! checkout can suggest its own reviewer but can
//! neither override the user's standing choice
//! nor auto-apply a user/global agent that may
//! loosen permissions.
//!
//! Round 232 adds the `instructions` array: extra
//! instruction files named in config, combined
//! from every layer (global, custom, user, then
//! project) and loaded after the `AGENTS.md`
//! chain in listed order (see
//! `crate::instructions`). Trusted/user layers may
//! name `~/…` and absolute paths; a project entry
//! is confined to relative paths inside the
//! project tree — a checkout must not pull
//! arbitrary local files into a prompt that leaves
//! the machine. HTTP(S) entries are dropped with
//! a warning: no config-named network fetch runs
//! per turn here (a deliberate deviation from
//! OpenCode, which fetches them).
//!
//! Round 342 adds `websearch`: `false` removes
//! the `web_search` tool (any layer, project
//! included — disabling is tighten-only), and
//! `{provider: "exa"|"tavily"|"firecrawl"|"parallel"|
//! "tinyfish"|"perplexity"|"random"}` from
//! trusted/user layers selects the search
//! backend (keys from the user's environment
//! only, never stored). A project provider
//! choice warns and is ignored — a checkout must
//! not choose a billed/egress search backend —
//! and unbuilt OpenCode providers warn by name.
//!
//! Round 326 adds cache warming (`warming`
//! top-level, provider/model
//! `settings.cache.warming`): `false` applies
//! exactly, an enabled value is carried and
//! warned as not applied \u{2014} warming requests
//! are billed and parked, so none is sent.
//! Trusted/user layers may enable it; a
//! project value may only disable it (a
//! checkout must not trigger billed requests).
//! The object `prompt` is never stored or
//! echoed.
//!
//! Round 233 adds the `compaction` object
//! (`auto` / `prune` / `reserved`, plus the
//! `OPENCODE_DISABLE_AUTOCOMPACT` /
//! `OPENCODE_DISABLE_PRUNE` env switches):
//! trusted layers merge field-for-field under
//! user config, and a project `compaction` is
//! ignored with a warning — when history is
//! summarized or tool outputs are pruned is the
//! user's call, not a checkout's. Round 263
//! adds the newer spellings: `keep.tokens`
//! (v1 alias `preserve_recent_tokens`) and
//! `buffer` (percentage or token count, merged
//! as a unit with `reserved` — a layer setting
//! either replaces the other, `buffer` wins
//! within a layer, as `keep.tokens` wins over
//! its alias). Round 264 adds v1 `tail_turns`
//! (recent user turns kept verbatim at most;
//! v2 dropped it, like `prune` — honoured here
//! so migrated configs keep their retention).
//! `background` warns by name as not applied
//! rather than being silently dropped.
//!
//! Round 234 adds `snapshots` (current
//! spelling) / `snapshot` (v1; round 296 a valid
//! native V2 `snapshots` wins within a layer
//! when both are usable booleans, per OpenCode's
//! migration rule):
//! trusted layers merge under user config
//! (later wins), and a project value is
//! ignored with a warning — a checkout must
//! not switch off the undo safety net.
//! `false` stops new snapshot capture in
//! CLI and desktop turns; snapshots already captured
//! stay undoable.
//!
//! Round 235 adds `tool_output`
//! (`max_lines` / `max_bytes`, OpenCode defaults
//! 2,000 / 51,200): trusted layers merge
//! field-for-field under user config, and a
//! project value may only *lower* a limit
//! (tighten-only, like provider lists and
//! `permission`) — a checkout must not raise
//! how much tool output floods the context
//! (and the bill), but asking for shorter
//! previews in a huge monorepo is safe to
//! honour. The full output is never written
//! to a truncation directory here (OpenCode
//! does); tool output can carry secrets, so
//! only the labelled preview survives.
//!
//! Round 236 adds `shell` (a short name like
//! `"pwsh"` or an absolute path): trusted layers
//! merge under user config (later wins), and a
//! project value is ignored with a warning — a
//! shell value is a command to spawn, so a
//! checkout must not choose it. Only shells whose
//! one-shot argument style this build knows
//! (`crate::shell_escape::KNOWN_SHELLS`) apply;
//! anything else warns by key and is ignored.
//! It drives the `bash` tool, `!shell` /
//! `boc run`, and new desktop terminal tabs.
//! Lifecycle hooks keep their own command form
//! and formatter entries their own argv.
//!
//! Round 237 adds the top-level `tools` map
//! (OpenCode's global tool enable/disable —
//! deprecated there in favour of `permission`,
//! still honoured): entries combine in layer
//! order (global, custom, user, then project),
//! last matching entry wins, aliases and MCP
//! globs as in an agent's `tools:` map. A project
//! entry may only disable — a project `true`
//! warns and is ignored, so a checkout cannot
//! re-enable a tool the user switched off
//! (`boc import` is the explicit trust act).
//! A user/global agent's own `tools: true`
//! re-enables for its primary turn; subagent
//! children keep the global restriction (see
//! `crate::agents::GlobalToolSettings`).
//!
//! Round 238 adds `watcher.ignore`: entries
//! union in layer order (global, custom, user,
//! then project) — ignoring more paths is
//! tighten-only, so a project layer may add
//! patterns but no layer removes another's,
//! and negation (`!…`) is refused for the same
//! reason. There is no file watcher here; the
//! patterns prune the discovery walks (the
//! `search` tool and the `@` file list), never
//! an explicit read/mention.
//!
//! Round 239 adds `update` (`"disable"` /
//! `"notify"` / `"auto"`, default `"notify"`)
//! and the legacy `autoupdate` spelling
//! (`true` / `false` / `"notify"`; a usable
//! `update` wins within a layer): trusted
//! layers merge under user config (later
//! wins), and a project value is ignored with
//! a warning — OpenCode ignores project-level
//! `update` too, and a checkout must not
//! switch off (or force) update checks.
//! `disable` means no check and no network;
//! `auto` checks + notifies only, because
//! automatic installation needs the parked
//! signing/release-channel decisions (see
//! `crate::update`).
//!
//! Round 240 adds `policies` (plus legacy
//! `experimental.policies`): ordered binary
//! statements that only tighten, evaluated in
//! reverse layer order — project first, then
//! global, custom, user last — so broader
//! configuration overrides narrower and a
//! checkout cannot re-enable what the user
//! denied (see `crate::policies`). Project
//! statements apply (a checkout may deny more,
//! and its `allow` only lifts its own earlier
//! deny, never a broader layer's).
//!
//! Round 265 adds the `skills` entries: extra
//! skill directories named in config (v2 array,
//! or the v1 `{paths, urls}` object), combined
//! from every layer (global, custom, user, then
//! project) like `instructions` — explicit
//! entries outrank discovered skill sources and
//! a later entry outranks an earlier one (see
//! `crate::skills`). Trusted/user layers may
//! name `~/…` and absolute directories; a
//! project entry is confined to a relative
//! directory inside the project — a checkout
//! must not pull arbitrary local instruction
//! packs into a prompt. HTTP catalog entries
//! are dropped with a warning: no config-named
//! network fetch or download cache runs here
//! (a deliberate deviation from OpenCode, which
//! downloads them).
//!
//! Round 260 adds global MCP timeout defaults:
//! OpenCode's `mcp.timeout` object (`startup` /
//! `catalog` / `execution`, ms) and the v1
//! `experimental.mcp_timeout` integer (catalog +
//! execution, OpenCode's migration), plus our
//! user-config top-level `mcp_timeout`.
//! Trusted layers merge field-for-field under
//! user config; a project value is ignored with
//! a warning — a checkout must not stall (raise)
//! or starve (lower) the user's MCP servers,
//! and project MCP servers are already ignored.
//! A per-server `timeout` object overrides
//! matching fields; a scalar per-server
//! `timeout` overrides every purpose. Bounds
//! stay the round-227 100–600000ms per purpose.
//!
//! Round 279 adds `lsp`: `false` disables every
//! language server, `true` enables the built-ins,
//! an object configures them per server
//! (`disabled`, plus `command` argv / `env` /
//! `initialization` from trusted layers only).
//! Trusted layers merge field-for-field under user
//! config; a project value may only tighten
//! (`false` / `disabled: true`) — a checkout must
//! not choose a command to spawn, and a project
//! enable never lifts a trusted disable. Omitting
//! `lsp` does not disable here (the tool is
//! on-demand and permission-gated, unlike
//! OpenCode's auto-started servers). Round 281:
//! trusted layers may also define custom servers
//! (`command` + `extensions`) and remap a
//! built-in's `extensions`; project config may
//! disable a custom server by name, never define
//! or remap one.
//!
//! Round 289 adds `worktree.directory`: the
//! parent directory new git worktrees are created
//! under (the slug is appended, as in OpenCode;
//! relative paths resolve against the repo's main
//! checkout, `~/` against home, absolute as-is).
//! Trusted layers merge under user config (later
//! wins), and a project value is ignored with a
//! warning — OpenCode honours project values, but
//! here a checkout must not choose where on disk
//! another checkout is written (it could point
//! into another repo or a config directory);
//! `boc import` is the explicit trust act, like
//! `shell`. Existing worktrees never move.
//!
//! Round 290 adds `subagent_depth`: how deeply
//! subagents may nest (OpenCode default 1; `0`
//! prevents all subagent launches). Trusted
//! layers merge under user config (later wins);
//! project config may only lower the effective
//! depth (a checkout may switch delegation off
//! for its own tree, never switch it back on
//! or deepen it — delegation spends model
//! calls). A configured depth above 1 warns by
//! name and caps at 1: nested children are not
//! built here, and silently honouring the
//! number would promise them.
//!
//! Round 291 adds `attachment.image`
//! (`auto_resize` / `max_width` / `max_height` /
//! `max_base64_bytes`; OpenCode defaults true /
//! 2000 / 2000 / 5242880): trusted layers merge
//! field-for-field under user config, and project
//! config may only tighten (lower a limit, or set
//! `auto_resize: false`) — a checkout must not
//! raise how large an image payload leaves the
//! machine. This build has no image resize codec,
//! so a configured limit refuses an oversized
//! image by name instead of resizing it (OpenCode
//! resizes, or rejects when `auto_resize` is
//! false); with nothing configured the built-in
//! byte caps stand alone as before.
//!
//! Round 292 adds the native V2 spelling
//! `media.image` for the same settings (OpenCode
//! renamed `attachment` to `media`; nested fields
//! keep their names). Within one layer a valid
//! `media` field wins over `attachment` field-for-
//! field regardless of JSON key order; an invalid
//! `media` field warns by name and does not
//! override a valid `attachment` field. Project
//! `media` tightens only, exactly like project
//! `attachment`.
//!
//! Round 293 adds the native V2 home of the
//! depth cap, `experimental.subagent_depth`
//! (OpenCode V2 ignores the top-level V1 spelling
//! with a warning and defaults to 2; here both
//! spellings are honoured, a valid
//! `experimental` value wins within a layer, and
//! the unconfigured default stays 1 with depths
//! above 1 capping — nested children are not
//! built and delegation spend must not grow by
//! default). Project `experimental` tightens
//! only, exactly like project `subagent_depth`.
//!
//! Round 294 adds the native V2 `permissions`
//! array (ordered `{action, resource, effect}`
//! rules; `shell`/`subagent`/`edit`/`glob`/
//! `grep` actions map to this app's gates, an
//! underscore action is the flattened MCP form)
//! at the top level of every layer and under
//! `agents.<id>` / Markdown frontmatter (see
//! `crate::agents`). Within a layer the V1
//! `permission` map applies first and the V2
//! array after it, so a V2 rule wins over a V1
//! rule for the same call while a V1 restriction
//! the array never mentions still sticks; the
//! layer source names the spelling(s). Trust
//! shape is round 228's unchanged: trusted/user
//! layers may loosen, a project array tightens
//! only (its `allow` never erases another
//! layer's ask/deny), and a restriction in any
//! layer sticks. OpenCode V2's allow-all base
//! policy is not adopted — this app's persisted
//! defaults stand — and actions with no gate
//! here (`external_directory`, `execute`,
//! `generate_image`, MCP resources, V1-only
//! `doom_loop`/`lsp`) warn by name as not
//! applied instead of being silently dropped.
//!
//! Round 309 adds provider timeouts
//! (`options.timeout` / `headerTimeout` /
//! `chunkTimeout`, native V2 `settings.*` — a valid
//! V2 value wins field-for-field in the same entry,
//! an invalid one warns by field name, un-echoed,
//! and overrides nothing; a higher trusted layer
//! replaces each field it sets). Trusted/user layers
//! only, like every provider key: a project provider
//! entry is ignored whole, so a checkout cannot
//! stall or starve the user's requests. Absent
//! fields keep the client's standing limits (15s
//! connect, 300s read silence, no total/header
//! deadline) rather than OpenCode's defaults.
//!
//! Round 310 adds provider `setCacheKey`
//! (`options.setCacheKey`, native V2
//! `settings.setCacheKey` — a valid V2 boolean
//! wins in the same entry, a non-boolean warns by
//! field name, un-echoed, and overrides nothing; a
//! higher trusted layer replaces it). Trusted/user
//! layers only, like the timeouts. `true` sends a
//! stable derived `prompt_cache_key` on chat/stream
//! bodies; `false`/absent send nothing, exactly as
//! before — OpenCode sets a key for designated
//! providers unless disabled, and that default is
//! deliberately not adopted, so existing configs
//! send byte-identical requests.
//!
//! Round 311 adds provider `body` (JSON fields
//! merged into every chat/stream request body,
//! under the turn's own fields). Trusted/user
//! layers only, merged field-for-field like
//! headers; reserved keys (model/messages/stream/
//! tools/tool_choice/parallel_tool_calls/
//! prompt_cache_key), unusable names and oversized
//! fields warn by field name, un-echoed, and are
//! refused again at send. Nothing is sent to
//! Experiential Labs. Round 312 adds per-model
//! `headers`/`body` (`models.<id>.*`, applied
//! after provider values, nested body objects
//! deep-merged). Round 313 adds per-variant
//! `headers`/`body`
//! (`models.<id>.variants[].*`, applied after
//! model values when that variant is selected
//! for the turn/child; reserved fields refused
//! by name, values never echoed). Round 314 adds
//! `models.<id>.modelID`: the map key stays the
//! selectable reference (sessions, variants and
//! per-model overrides key on it) and the value
//! is sent as the request model, exactly once,
//! never chained and never for Experiential Labs.
//! Rounds 315-320 add model metadata, context
//! pricing bands, OpenAI-Chat compatibility,
//! provider/model/variant `settings.cache.ttl`
//! and provider/model
//! `settings.reasoningEffort`, all trusted/user
//! layers only and never for Experiential Labs.
//! Rounds 321-324 add provider/model
//! `settings.textVerbosity`, provider/model/
//! variant `settings.encoding`, and provider
//! `settings.transport` (`http` exact,
//! `websocket` warned HTTP fallback), same
//! trust shape. Round 325 adds provider/model
//! `settings.compaction.type` (`summary`
//! exact local summary; `native` carried with
//! a warned local-summary fallback — no
//! Responses compaction endpoint here, no
//! billed request sent), same trust shape.
//! Round 329 adds provider/model/variant
//! `settings.serviceTier` (v1
//! `options.serviceTier`), sent as the Chat
//! `service_tier` field, same trust shape —
//! trusted/user only, so a checkout cannot
//! raise a turn's billing, and never for
//! Experiential Labs. Round 330 adds provider/
//! model `settings.parallelToolCalls` (v1
//! `options.parallelToolCalls`), sent as the
//! Chat `parallel_tool_calls` field only with
//! tools and only when the turn set none, same
//! trust shape. Round 331 adds provider/model
//! `settings.temperature` (v1
//! `options.temperature`), sent as the Chat
//! `temperature` field only when the turn set
//! none, same trust shape. Round 332 adds
//! provider/model `settings.topP` (v1
//! `options.topP`), sent as the Chat `top_p`
//! field only when the turn set none, same
//! trust shape. Round 333 adds provider/
//! model `settings.frequencyPenalty` /
//! `settings.presencePenalty` (v1
//! `options.frequencyPenalty` /
//! `options.presencePenalty`), sent as the
//! Chat `frequency_penalty` /
//! `presence_penalty` fields only when the
//! turn set none, same trust shape. Round
//! 334 adds provider/model
//! `settings.topK` / `settings.minP` (v1
//! `options.topK` / `options.minP`), sent
//! as the Chat `top_k` / `min_p` fields
//! only when the turn set none, same
//! trust shape. Round 335 adds provider/
//! model `settings.seed` (v1
//! `options.seed`), sent as the Chat
//! `seed` field only when the turn set
//! none, same trust shape. Round 336
//! adds provider/model
//! `settings.maxTokens` (v1
//! `options.maxTokens`), sent as the
//! Chat `max_tokens` field only when
//! the turn set none, same trust
//! shape. Round 337 adds provider/model
//! `settings.stopSequences` (v1
//! `options.stopSequences`), sent as
//! the Chat `stop` field only when the
//! turn set none, same trust shape;
//! listings name the count only. Round
//! 338 adds provider/model
//! `settings.responseFormat` /
//! `settings.toolChoice` (v1
//! `options.responseFormat` /
//! `options.toolChoice`), sent as the
//! Chat `response_format` /
//! `tool_choice` fields only when the
//! turn set none (tool choice only
//! beside tools; internal prose jobs
//! never carry the response-format
//! default), same trust shape.
//!
//! `{env:NAME}` references (OpenCode's spelling) are
//! substituted for provider base URLs/keys, MCP
//! url/command/args/env/headers; provider header
//! values keep their reference form until a client
//! is built. `{file:…}` is never read here. Warnings
//! name the layer, provider/server id and field —
//! never a value, URL query, header value, arg, env
//! value or key.
//!
//! Round 302: ancestor merged-config keys, the
//! config half of round 301's ancestor discovery
//! (OpenCode merges config from the working
//! directory up to the filesystem root, farthest
//! to closest). The project layers now walk the
//! same git-bounded chain as agents/commands/
//! skills (`crate::paths::project_chain_dirs`:
//! root, then each ancestor up to and including
//! the first `.git` directory, at most 16; no
//! boundary, no inheritance). Trust does not
//! change with distance: every ancestor file is
//! a project layer — tighten-only keys apply
//! (provider lists, `permission`, `tools`
//! disables, `watcher.ignore`, policies,
//! `tool_output`/`subagent_depth`/`attachment`
//! lowering, `lsp` tightening, confined
//! `instructions`/`skills`), trusted-only keys
//! (providers/MCP/model, `compaction`,
//! `snapshots`, `shell`, `worktree`, `update`,
//! MCP timeouts) warn and are ignored exactly as
//! at the root, and a `default_agent` candidate
//! still loses to any trusted/user value.
//! Nearest wins where a single value is chosen
//! (`default_agent`: nearest directory first,
//! `.opencode` file before the direct file in
//! that directory, as at the root); accumulating
//! keys apply farthest-first so nearer layers
//! layer over farther ones, and a restriction
//! in any layer still sticks. Sources are named
//! by distance (`ancestor project
//! (../opencode.json)`, root labels unchanged),
//! an ancestor file reached through a symlink
//! pointing outside the checkout is named and
//! skipped, and ancestor `instructions`/`skills`
//! entries resolve against — and stay confined
//! to — the ancestor directory that named them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::agents::{GlobalToolEntry, GlobalToolSettings};
use crate::compaction::{parse_compaction_buffer, CompactionBuffer, CompactionSettings};
use crate::config::{
    header_problem, parse_env_ref, substitute_env_refs, valid_provider_id, AppConfig,
    ProviderConfig,
};
use crate::instructions::ConfiguredInstructionEntry;
use crate::lsp::{parse_lsp_value, LspSettings, LspSettingsSummary};
use crate::mcp::{
    overlay_installed, parse_installed_entry, parse_mcp_timeouts_root, InstalledMcpServer,
    InstalledSource, McpTimeoutSettings,
};
use crate::permissions::{PermissionOverlay, Rule};
use crate::policies::{PolicySettings, PolicyStatement, PolicySummary};
use crate::share::ShareSettings;
use crate::shell_escape::ShellSettings;
use crate::skills::ConfiguredSkillEntry;
use crate::snapshots::SnapshotSettings;
use crate::subagent::{parse_subagent_depth_value, SubagentDepthSettings};
use crate::tools::{ToolOutputSettings, WatcherSettings};
use crate::types::{
    ImageAttachmentSettings, MAX_CONFIGURED_IMAGE_BASE64_BYTES, MAX_CONFIGURED_IMAGE_DIMENSION,
};
use crate::update::UpdateSettings;
use crate::web::WebSearchSettings;
use crate::worktrees::WorktreeSettings;

/// Same config-file cap as formatter/small-model
/// discovery.
const MAX_MERGED_CONFIG_BYTES: u64 = 1_048_576;
const MAX_PROVIDERS_PER_LAYER: usize = 128;
const MAX_MODELS_PER_PROVIDER: usize = 512;
const MAX_MCP_PER_LAYER: usize = 128;
const MAX_HEADERS_PER_PROVIDER: usize = 32;
/// Most `instructions` entries one layer may name.
const MAX_INSTRUCTIONS_PER_LAYER: usize = 64;
/// Most `instructions` entries across all layers.
const MAX_INSTRUCTIONS_TOTAL: usize = 128;
/// Most `skills` entries one layer may name.
const MAX_SKILLS_PER_LAYER: usize = 32;
/// Most `skills` entries across all layers.
const MAX_SKILLS_TOTAL: usize = 64;

/// The effective config for one turn/listing: user
/// config with trusted OpenCode layers merged under
/// it, plus where each merged piece came from.
#[derive(Debug, Clone)]
pub struct MergedConfig {
    /// User config with merged providers,
    /// `default_model` and `small_model` applied.
    /// Everything else (sampling, MCP user map,
    /// agents, formatters) is the user's own —
    /// those keys merge through their own discovery.
    /// Never save this back: it is a view, not the
    /// user's file.
    pub config: AppConfig,
    /// Provider id → `"user"`, `"custom config
    /// (OPENCODE_CONFIG)"` or `"global (opencode)"`
    /// (the highest layer that named it).
    pub provider_sources: BTreeMap<String, String>,
    /// Which layer set the effective default model.
    pub default_model_source: Option<String>,
    /// Which layer set the effective small model
    /// (discovery in `crate::small_model` stays
    /// authoritative for turns; this is for listing).
    pub small_model_source: Option<String>,
    /// Round 229: which layer set the effective
    /// `default_agent` (in `config.default_agent`).
    pub default_agent_source: Option<String>,
    /// Round 229: the effective default came from
    /// project config, so resolution must apply
    /// the project trust guard.
    pub default_agent_from_project: bool,
    /// MCP servers named only by trusted layers
    /// (global/custom already merged, custom over
    /// global). Combine with the user files through
    /// `crate::mcp::installed_servers_with_trusted`.
    pub trusted_mcp_servers: Vec<InstalledMcpServer>,
    /// Round 228: the top-level `permission`
    /// overlay for one turn (trusted/user layers
    /// may loosen, project layers tighten only),
    /// or `None` when no layer names a usable
    /// entry. Per-turn, in memory only — attach it
    /// to the turn gate under the selected agent's
    /// own overlay; never persist it.
    pub permission_overlay: Option<PermissionOverlay>,
    /// Round 228: which layers contributed
    /// permission entries (source, tool names,
    /// count, trust) for listing surfaces.
    /// Patterns/decisions never reach a summary.
    pub permission_layers: Vec<PermissionLayerSummary>,
    /// Round 232: the combined `instructions`
    /// entries (global, custom, user, project —
    /// in that order), validated here; file
    /// resolution/loading is
    /// `crate::instructions::load_instructions_with_configured`.
    pub instructions: Vec<ConfiguredInstructionEntry>,
    /// Round 265: the combined `skills` entries
    /// (global, custom, user, project — in that
    /// order), validated here; directory
    /// resolution/loading is
    /// `crate::skills::discover_skills_with_configured`.
    pub skills: Vec<ConfiguredSkillEntry>,
    /// Round 233: effective `compaction`
    /// settings (trusted layers + user + env
    /// disables; project config cannot set
    /// them). Resolve per turn with
    /// [`CompactionSettings::resolve`].
    pub compaction: CompactionSettings,
    /// Round 234: effective `snapshots`
    /// setting (trusted layers + user; project
    /// config cannot set it).
    pub snapshots: SnapshotSettings,
    /// Round 235: effective `tool_output`
    /// limits (trusted/user field-for-field,
    /// project tighten-only). Install on the
    /// turn registry with
    /// `ToolRegistry::with_tool_output`.
    pub tool_output: ToolOutputSettings,
    /// Round 236: effective `shell` setting
    /// (trusted layers + user; project config
    /// cannot set it). Install on the turn
    /// registry with `ToolRegistry::with_shell`.
    pub shell: ShellSettings,
    /// Round 237: effective top-level `tools`
    /// entries in layer order (trusted/user may
    /// enable or disable, project disables only).
    /// Removed from the turn registry in CLI +
    /// desktop; children keep the restriction.
    pub tools: GlobalToolSettings,
    /// Round 238: effective `watcher.ignore`
    /// entries in layer order (union incl.
    /// project). Install on the turn registry
    /// with `ToolRegistry::with_watcher`.
    pub watcher: WatcherSettings,
    /// Round 239: effective `update` mode
    /// (trusted layers + user; project config
    /// cannot set it). Pass to
    /// `crate::update::check_for_updates_with_settings`.
    pub update: UpdateSettings,
    /// Round 370: effective `share` mode
    /// (manual/auto/disabled; trusted/user replace,
    /// project tightens only and a project
    /// `disabled` sticks). Creation surfaces refuse
    /// when disabled; `auto` is reported, never
    /// applied — no hosted sync exists.
    pub share: ShareSettings,
    /// Round 240: effective `policies` in
    /// evaluation order (project, global, custom,
    /// user; last match wins). Also installed on
    /// `config.effective_policies` so provider
    /// refusal sees it; attach to the turn gate
    /// for `tool.use`.
    pub policies: PolicySettings,
    /// Round 260: effective global MCP timeout
    /// defaults (trusted layers + user; project
    /// config cannot set them). Also installed
    /// on `config.effective_mcp_timeouts` so
    /// `installed_servers_with_trusted` stamps
    /// them on every entry.
    pub mcp_timeouts: McpTimeoutSettings,
    /// Round 279: effective `lsp` config (trusted
    /// layers + user field-for-field, project
    /// tighten-only). Install on the turn registry
    /// with `ToolRegistry::with_lsp`.
    pub lsp: LspSettings,
    /// Round 289: effective `worktree.directory`
    /// (trusted layers + user; project config
    /// cannot set it). Resolve the parent for a
    /// repo with [`WorktreeSettings::parent_dir`]
    /// and create with
    /// `crate::worktrees::create_worktree_in`.
    pub worktree: WorktreeSettings,
    /// Round 290: effective `subagent_depth`
    /// (trusted layers + user, later wins;
    /// project config may only lower it).
    /// Install on the turn's task tool with
    /// `TaskTool::with_subagent_depth`, and
    /// leave the tool unregistered at 0.
    pub subagent_depth: SubagentDepthSettings,
    /// Round 291: effective `attachment.image`
    /// limits (trusted/user field-for-field,
    /// project tighten-only). Enforce with
    /// `validate_image_attachments_with_limits`.
    pub attachment: ImageAttachmentSettings,
    /// Round 326: effective top-level `warming`
    /// (trusted/user may enable \u{2014} carried and
    /// warned as not applied, no billed request
    /// sent; project may only disable).
    /// Provider/model `settings.cache.warming`
    /// rides on the provider/model and wins
    /// over this at listing time.
    pub warming: Option<crate::provider::CacheWarming>,
    /// Round 342: effective `websearch` config
    /// (trusted/user provider selection, any
    /// layer may disable). Install on the turn
    /// registry with `ToolRegistry::with_websearch`.
    pub websearch: WebSearchSettings,
    /// Layer/field-named warnings. Values are never
    /// echoed.
    pub warnings: Vec<String>,
}

impl MergedConfig {
    pub fn provider_source(&self, id: &str) -> Option<&str> {
        self.provider_sources.get(id).map(String::as_str)
    }

    /// Secret-free summary for Settings / dry-run /
    /// listing surfaces: ids, sources, header names
    /// and counts only. `installed` is the full
    /// merged MCP list when the caller computed it;
    /// otherwise only the trusted-layer servers are
    /// summarised.
    pub fn summary(&self, installed: Option<&[InstalledMcpServer]>) -> MergedConfigSummary {
        let mcp = installed.unwrap_or(&self.trusted_mcp_servers);
        MergedConfigSummary {
            default_model: self.config.default_model.clone(),
            default_model_source: self.default_model_source.clone(),
            default_agent: self.config.default_agent.clone(),
            default_agent_source: self.default_agent_source.clone(),
            default_agent_from_project: self.default_agent_from_project,
            providers: self
                .config
                .providers
                .iter()
                .map(|provider| MergedProviderSummary {
                    id: provider.id.clone(),
                    source: self
                        .provider_sources
                        .get(&provider.id)
                        .cloned()
                        .unwrap_or_else(|| "user".to_string()),
                    header_names: provider.headers.keys().cloned().collect(),
                    models_count: provider.models.len(),
                    model_variants: self.config.declared_variant_labels(&provider.id),
                    disabled_models: provider.disabled_models.clone(),
                    api_key_env_chain: provider
                        .api_key_env_chain()
                        .iter()
                        .map(|name| name.to_string())
                        .collect(),
                    timeouts: provider.timeouts,
                    set_cache_key: provider.set_cache_key,
                    body_keys: crate::provider::sanitize_provider_body(&provider.body)
                        .0
                        .keys()
                        .cloned()
                        .collect(),
                    model_request: crate::provider::model_request_labels(&provider.model_request),
                    variant_request: provider.variant_request_labels(),
                    model_wire_ids: provider.model_wire_labels(),
                    model_metadata: provider.model_metadata_labels(),
                    compatibility: provider.compatibility_label(),
                    cache_ttl: provider.cache_ttl_label(),
                    reasoning_effort: provider.reasoning_effort_label(),
                    text_verbosity: provider.text_verbosity_label(),
                    service_tier: provider.service_tier_label(),
                    parallel_tool_calls: provider.parallel_tool_calls_label(),
                    temperature: provider.temperature_label(),
                    top_p: provider.top_p_label(),
                    frequency_penalty: provider.frequency_penalty_label(),
                    presence_penalty: provider.presence_penalty_label(),
                    top_k: provider.top_k_label(),
                    min_p: provider.min_p_label(),
                    seed: provider.seed_label(),
                    max_tokens: provider.max_tokens_label(),
                    stop_sequence_count: provider.stop_sequence_count_label(),
                    response_format: provider.response_format_label(),
                    tool_choice: provider.tool_choice_label(),
                    encoding: provider.encoding_label(),
                    transport: provider.transport_label(),
                    compaction_type: provider.compaction_type_label(),
                    cache_warming: provider.cache_warming_label(),
                    enabled: self.config.provider_enabled(&provider.id),
                })
                .collect(),
            mcp_servers: mcp
                .iter()
                .map(|server| MergedMcpSummary {
                    id: server.id.clone(),
                    source: server.source.label().to_string(),
                    enabled: server.enabled,
                    also_trusted: server.also_trusted,
                    header_names: server
                        .headers
                        .iter()
                        .map(|(name, _)| name.clone())
                        .collect(),
                    timeout_ms: server.timeout_ms,
                    timeouts: server.timeouts,
                    oauth_disabled: server.oauth_disabled,
                    has_cwd: server.cwd.is_some(),
                    protocol: server.protocol.clone(),
                    codemode: server.codemode,
                    pool: server.pool,
                    oauth_callback_port: server
                        .oauth
                        .as_ref()
                        .and_then(|oauth| oauth.callback_port),
                    has_oauth_redirect_uri: server
                        .oauth
                        .as_ref()
                        .is_some_and(|oauth| oauth.redirect_uri.is_some()),
                    has_auth_server_metadata_url: server
                        .oauth
                        .as_ref()
                        .is_some_and(|oauth| oauth.auth_server_metadata_url.is_some()),
                    has_oauth_client_secret: server
                        .oauth
                        .as_ref()
                        .is_some_and(|oauth| oauth.has_client_secret()),
                    notes: server.notes(),
                })
                .collect(),
            disabled_providers: self.config.disabled_providers.clone(),
            enabled_providers: self.config.enabled_providers.clone(),
            permission_layers: self.permission_layers.clone(),
            instructions: instruction_layer_summaries(&self.instructions),
            skills: skill_layer_summaries(&self.skills),
            compaction: self.compaction.clone(),
            snapshots: self.snapshots.clone(),
            tool_output: self.tool_output.clone(),
            shell: self.shell.clone(),
            tools: self.tools.clone(),
            watcher: self.watcher.clone(),
            update: self.update.clone(),
            share: self.share.clone(),
            policies: self.policies.summary(),
            mcp_timeouts: self.mcp_timeouts.clone(),
            lsp: self.lsp.summary(),
            worktree: self.worktree.clone(),
            subagent_depth: self.subagent_depth.clone(),
            attachment: self.attachment.clone(),
            warming: self.warming.as_ref().map(|w| w.label()).unwrap_or_default(),
            websearch: self.websearch.clone(),
            warnings: self.warnings.clone(),
        }
    }
}

/// See [`MergedConfig::summary`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MergedConfigSummary {
    pub default_model: Option<String>,
    pub default_model_source: Option<String>,
    /// Round 229: effective default agent + layer
    /// (a name and a source — safe to report).
    pub default_agent: Option<String>,
    pub default_agent_source: Option<String>,
    pub default_agent_from_project: bool,
    pub providers: Vec<MergedProviderSummary>,
    pub mcp_servers: Vec<MergedMcpSummary>,
    /// Round 227 effective lists (ids are names).
    pub disabled_providers: Vec<String>,
    pub enabled_providers: Option<Vec<String>>,
    /// Round 228: permission layers (sources, tool
    /// names, counts, trust — never patterns).
    pub permission_layers: Vec<PermissionLayerSummary>,
    /// Round 232: `instructions` entries grouped
    /// by layer (entries as written; URL entries
    /// never reach here — dropped at discovery).
    pub instructions: Vec<InstructionLayerSummary>,
    /// Round 265: `skills` entries grouped by
    /// layer (entries as written; URL entries
    /// never reach here — dropped at discovery).
    pub skills: Vec<SkillLayerSummary>,
    /// Round 233: effective compaction settings
    /// with per-field sources (booleans and a
    /// token count — safe to report).
    pub compaction: CompactionSettings,
    /// Round 234: effective snapshots setting
    /// with its source (a boolean — safe).
    pub snapshots: SnapshotSettings,
    /// Round 235: effective tool-output limits
    /// with per-field sources (counts — safe).
    pub tool_output: ToolOutputSettings,
    /// Round 236: effective shell + its source
    /// (a name/path the user configured — safe
    /// to report, like an MCP command).
    pub shell: ShellSettings,
    /// Round 237: effective `tools` entries with
    /// sources (tool names/globs and booleans —
    /// safe to report).
    pub tools: GlobalToolSettings,
    /// Round 238: effective `watcher.ignore`
    /// entries with sources (globs — safe to
    /// report).
    pub watcher: WatcherSettings,
    /// Round 239: effective `update` mode +
    /// source (a mode name — safe to report).
    pub update: UpdateSettings,
    /// Round 370: effective `share` mode + source
    /// (a mode name — safe to report).
    pub share: ShareSettings,
    /// Round 240: policy counts by
    /// source/action/effect (patterns never
    /// shown).
    pub policies: PolicySummary,
    /// Round 260: effective global MCP timeout
    /// defaults with per-field sources (counts —
    /// safe to report).
    pub mcp_timeouts: McpTimeoutSettings,
    /// Round 279: effective `lsp` config with
    /// per-field sources (ids, flags, env names
    /// and presence only — command arguments, env
    /// values and initialization options never
    /// reach a summary).
    pub lsp: LspSettingsSummary,
    /// Round 289: effective `worktree.directory`
    /// and its source (a directory the user
    /// configured, safe to report like an MCP
    /// cwd; absent means the sibling default).
    pub worktree: WorktreeSettings,
    /// Round 290: effective `subagent_depth`
    /// (configured + effective + source — two
    /// counts and a layer name, safe to
    /// report; effective caps at 1).
    pub subagent_depth: SubagentDepthSettings,
    /// Round 291: effective `attachment.image`
    /// limits with per-field sources (counts, a
    /// boolean and layer names — safe to report).
    pub attachment: ImageAttachmentSettings,
    /// Round 326: effective top-level warming
    /// label (`disabled` / `enabled (not
    /// applied \u{2014} no warming requests sent)`;
    /// empty when unset; prompt never shown).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub warming: String,
    /// Round 342: effective `websearch` config
    /// (disabled/provider + source — a provider
    /// name and layer, safe to report; keys are
    /// environment-only and never reach here).
    pub websearch: WebSearchSettings,
    pub warnings: Vec<String>,
}

/// One config layer's `instructions` contribution
/// (round 232), for summaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstructionLayerSummary {
    pub source: String,
    /// Entries as written (paths/globs).
    pub entries: Vec<String>,
    /// Trusted/user layers may name `~/…` and
    /// absolute paths; project layers are confined
    /// to relative paths inside the project.
    pub trusted: bool,
}

fn instruction_layer_summaries(
    entries: &[ConfiguredInstructionEntry],
) -> Vec<InstructionLayerSummary> {
    let mut out: Vec<InstructionLayerSummary> = Vec::new();
    for entry in entries {
        match out.iter_mut().find(|layer| layer.source == entry.source) {
            Some(layer) => layer.entries.push(entry.entry.clone()),
            None => out.push(InstructionLayerSummary {
                source: entry.source.clone(),
                entries: vec![entry.entry.clone()],
                trusted: entry.trusted,
            }),
        }
    }
    out
}

/// One config layer's `skills` contribution
/// (round 265), for summaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillLayerSummary {
    pub source: String,
    /// Entries as written (local directories).
    pub entries: Vec<String>,
    /// Trusted/user layers may name `~/…` and
    /// absolute directories; project layers are
    /// confined to relative paths inside the
    /// project.
    pub trusted: bool,
}

fn skill_layer_summaries(entries: &[ConfiguredSkillEntry]) -> Vec<SkillLayerSummary> {
    let mut out: Vec<SkillLayerSummary> = Vec::new();
    for entry in entries {
        match out.iter_mut().find(|layer| layer.source == entry.source) {
            Some(layer) => layer.entries.push(entry.entry.clone()),
            None => out.push(SkillLayerSummary {
                source: entry.source.clone(),
                entries: vec![entry.entry.clone()],
                trusted: entry.trusted,
            }),
        }
    }
    out
}

/// One config layer's top-level `permission`
/// contribution (round 228), for summaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PermissionLayerSummary {
    /// `"global (opencode)"`, `"custom config
    /// (OPENCODE_CONFIG)"`, `"user"`,
    /// `"project (opencode.json)"` or
    /// `"project (.opencode/opencode.json)"`.
    pub source: String,
    /// Normalized gate tool names/globs named by
    /// this layer, deduped. Names only.
    pub tools: Vec<String>,
    /// Usable entries in this layer.
    pub rules: usize,
    /// Trusted/user layers may loosen the
    /// persisted rules; project layers tighten
    /// only.
    pub can_loosen: bool,
}

impl PermissionLayerSummary {
    fn of(source: &str, rules: &[Rule], can_loosen: bool) -> Self {
        let mut tools: Vec<String> = Vec::new();
        for rule in rules {
            // Round 294: show a V2 MCP action as
            // written, without the internal marker.
            let tool = rule
                .tool
                .strip_prefix("mcp-v2:")
                .unwrap_or(&rule.tool)
                .to_string();
            if !tools.contains(&tool) {
                tools.push(tool);
            }
        }
        Self {
            source: source.to_string(),
            tools,
            rules: rules.len(),
            can_loosen,
        }
    }
}

/// Parse one layer's top-level `permission` map
/// (round 228) and native V2 `permissions` array
/// (round 294) into overlay rules, with the
/// source label naming the spelling(s) that
/// contributed. The map applies first, the array
/// after it (last match wins within the layer).
/// Warnings are prefixed with the layer source;
/// the parsers name tools/actions only, never
/// patterns/resources.
fn parse_permission_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> (Vec<Rule>, String) {
    let mut local = Vec::new();
    let mut rules = Vec::new();
    let mut spellings: Vec<&str> = Vec::new();
    if let Some(value) = root.get("permission") {
        spellings.push("permission");
        rules.extend(crate::agents::parse_permission_json(value, &mut local));
    }
    if let Some(value) = root.get("permissions") {
        if value.is_array() {
            spellings.push("permissions");
            rules.extend(crate::agents::parse_permissions_array_json(
                value, &mut local,
            ));
        } else if root.get("permission").is_none() {
            spellings.push("permissions");
            rules.extend(crate::agents::parse_permission_json(value, &mut local));
        } else {
            local.push(
                "ignored permissions value (expected an array of {action, resource, effect} rules)"
                    .to_string(),
            );
        }
    }
    for warning in local {
        warnings.push(format!("{source}: {warning}"));
    }
    let label = match spellings.as_slice() {
        ["permissions"] => format!("{source}, permissions"),
        ["permission", "permissions"] => format!("{source}, permission+permissions"),
        _ => source.to_string(),
    };
    (
        rules
            .into_iter()
            .map(|rule| Rule::new(rule.tool, rule.pattern.as_deref(), rule.decision))
            .collect(),
        label,
    )
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MergedProviderSummary {
    pub id: String,
    pub source: String,
    /// Round 227: false when the effective
    /// disabled/allowlist lists refuse this id.
    pub enabled: bool,
    /// Names only — values never reach a summary.
    pub header_names: Vec<String>,
    pub models_count: usize,
    /// Round 278: declared variant labels
    /// (`model#variant`), names only.
    pub model_variants: Vec<String>,
    /// Round 295: model ids disabled in config
    /// (`models.<id>.disabled`), names only.
    pub disabled_models: Vec<String>,
    /// Round 299: ordered credential-variable
    /// chain (valid names only, first set wins).
    pub api_key_env_chain: Vec<String>,
    /// Round 309: configured provider timeouts
    /// (millisecond counts / `false` — safe to
    /// report; absent keeps standing limits).
    pub timeouts: crate::provider::ProviderTimeouts,
    /// Round 310: configured `setCacheKey`
    /// (`true`/`false`/absent; the derived key
    /// value never reaches a summary).
    pub set_cache_key: Option<bool>,
    /// Round 311: configured `body` field names
    /// that may be sent (values never reach a
    /// summary).
    pub body_keys: Vec<String>,
    /// Round 312: per-model override labels
    /// (model + body/header names only).
    pub model_request: Vec<String>,
    /// Round 313: per-variant override labels
    /// (model#variant + body/header names only).
    pub variant_request: Vec<String>,
    /// Round 314: model alias labels
    /// (`alias -> wire`) that may be sent.
    pub model_wire_ids: Vec<String>,
    /// Round 315: model metadata labels (name,
    /// limits, prices, capabilities) that may
    /// apply.
    pub model_metadata: Vec<String>,
    /// Round 317: provider compatibility label
    /// (`reasoningField …`, field names only).
    pub compatibility: String,
    /// Round 319: provider cache ttl that may
    /// apply (empty when unset/unusable).
    pub cache_ttl: String,
    /// Round 320: provider reasoning effort
    /// that may apply (empty when unset/unusable).
    pub reasoning_effort: String,
    /// Round 321: provider text verbosity
    /// that may apply (empty when unset/unusable).
    pub text_verbosity: String,
    /// Round 329: provider service tier that may
    /// apply (empty when unset/unusable).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub service_tier: String,
    /// Round 330: provider parallel-tool-calls
    /// default (absent when unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_tool_calls: Option<bool>,
    /// Round 331: provider temperature
    /// default (absent when unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// Round 332: provider top-p default
    /// (absent when unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    /// Round 333: provider
    /// frequency-penalty default (absent
    /// when unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency_penalty: Option<f32>,
    /// Round 333: provider
    /// presence-penalty default (absent
    /// when unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f32>,
    /// Round 334: provider top-k default
    /// (absent when unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    /// Round 334: provider min-p default
    /// (absent when unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f32>,
    /// Round 335: provider seed default
    /// (absent when unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// Round 336: provider max-tokens
    /// default (absent when unset/
    /// Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// Round 337: provider stop-sequences
    /// count (absent when unset/
    /// Experiential; sequences never
    /// listed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_sequence_count: Option<usize>,
    /// Round 338: provider response-format
    /// default (absent when
    /// unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<String>,
    /// Round 338: provider tool-choice
    /// default (absent when
    /// unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<String>,
    /// Round 323: provider encoding that may
    /// apply (empty when unset/unusable).
    pub encoding: String,
    /// Round 324: provider transport label
    /// (`http` / `websocket (falls back to
    /// HTTP)`; empty when unset/unusable).
    pub transport: String,
    /// Round 325: provider compaction type
    /// label (`summary` / `native (falls back
    /// to summary)`; empty when
    /// unset/unusable).
    pub compaction_type: String,
    /// Round 326: provider cache warming
    /// label (`disabled` / `enabled (not
    /// applied \u{2014} no warming requests
    /// sent)`; empty when unset/unusable).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cache_warming: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MergedMcpSummary {
    pub id: String,
    pub source: String,
    pub enabled: bool,
    pub also_trusted: bool,
    /// Round 227: header names only + timeout.
    pub header_names: Vec<String>,
    pub timeout_ms: Option<u64>,
    /// Round 260: per-purpose timeout overrides.
    pub timeouts: crate::mcp::McpTimeoutOverrides,
    /// Round 261: `oauth: false`, local `cwd`
    /// presence, `protocol`/`codemode`/`pool`
    /// as written, and unapplied-field notes.
    pub oauth_disabled: bool,
    pub has_cwd: bool,
    pub protocol: Option<String>,
    pub codemode: Option<bool>,
    pub pool: Option<bool>,
    /// Round 262: OAuth sign-in fields by
    /// port/presence only — redirect path,
    /// metadata URL and any secret value never
    /// reach a summary.
    pub oauth_callback_port: Option<u16>,
    pub has_oauth_redirect_uri: bool,
    pub has_auth_server_metadata_url: bool,
    pub has_oauth_client_secret: bool,
    pub notes: Vec<String>,
}

fn opencode_config_in(dir: &Path) -> Option<PathBuf> {
    for name in ["opencode.jsonc", "opencode.json"] {
        let path = dir.join(name);
        if path.exists() {
            return Some(path);
        }
    }
    None
}

/// Read and parse one config file's root object.
/// Missing file is normal; a symlinked, oversized or
/// unparseable file is one warning and contributes
/// nothing — never a silent partial, same as
/// formatter/agent/small-model discovery.
fn load_root(path: &Path, warnings: &mut Vec<String>) -> Option<serde_json::Map<String, Value>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        warnings.push(format!(
            "{}: skipped symlinked config file (merged config not loaded from it)",
            path.display()
        ));
        return None;
    }
    if !meta.is_file() {
        return None;
    }
    if meta.len() > MAX_MERGED_CONFIG_BYTES {
        warnings.push(format!(
            "{}: skipped, {} bytes exceeds the {MAX_MERGED_CONFIG_BYTES}-byte \
             config limit (merged config not loaded from it)",
            path.display(),
            meta.len()
        ));
        return None;
    }
    let root = match std::fs::read_to_string(path)
        .map_err(|err| format!("could not read: {err}"))
        .and_then(|text| {
            crate::config::strip_jsonc(&text)
                .map_err(|_| "invalid JSONC (merged config skipped)".to_string())
        })
        .and_then(|stripped| {
            serde_json::from_str::<Value>(&stripped).map_err(|err| {
                format!(
                    "invalid JSON at line {} (merged config skipped)",
                    err.line()
                )
            })
        }) {
        Ok(root) => root,
        Err(message) => {
            warnings.push(format!("{}: {message}", path.display()));
            return None;
        }
    };
    match root {
        Value::Object(map) => Some(map),
        _ => {
            warnings.push(format!(
                "{}: config root is not a JSON object (merged config skipped)",
                path.display()
            ));
            None
        }
    }
}

struct Layer {
    providers: Vec<ProviderConfig>,
    default_model: Option<String>,
    small_model: Option<String>,
    mcp: Vec<InstalledMcpServer>,
    disabled_providers: Vec<String>,
    enabled_providers: Option<Vec<String>>,
    /// Round 228: top-level `permission` entries
    /// (round 294: plus the V2 `permissions`
    /// array), with the spelling label.
    permission: Vec<Rule>,
    permission_label: String,
    /// Round 229: `default_agent` name.
    default_agent: Option<String>,
    /// Round 232: `instructions` entries.
    instructions: Vec<ConfiguredInstructionEntry>,
    /// Round 265: `skills` entries.
    skills: Vec<ConfiguredSkillEntry>,
    /// Round 233: `compaction` fields.
    compaction: CompactionSettings,
    /// Round 234: `snapshots`/`snapshot`.
    snapshots: SnapshotSettings,
    /// Round 235: `tool_output` fields.
    tool_output: ToolOutputSettings,
    /// Round 236: `shell` value.
    shell: ShellSettings,
    /// Round 237: top-level `tools` entries.
    tools: Vec<GlobalToolEntry>,
    /// Round 238: `watcher.ignore` entries.
    watcher: Vec<crate::tools::WatcherEntry>,
    /// Round 239: `update`/`autoupdate` mode.
    update: UpdateSettings,
    /// Round 370: `share` mode.
    share: ShareSettings,
    /// Round 240: policy statements.
    policies: Vec<PolicyStatement>,
    /// Round 260: global MCP timeout defaults.
    mcp_timeouts: McpTimeoutSettings,
    /// Round 279: `lsp` config.
    lsp: LspSettings,
    /// Round 289: `worktree.directory`.
    worktree: WorktreeSettings,
    /// Round 290/293: `subagent_depth` as
    /// written in this layer with its source
    /// label (`None` = unset/unusable); a valid
    /// `experimental.subagent_depth` (293) wins
    /// over the top-level spelling and names
    /// itself in the label.
    subagent_depth: Option<(u64, String)>,
    /// Round 291: `attachment.image` fields.
    attachment: ImageAttachmentSettings,
    /// Round 326: top-level `warming`.
    warming: Option<crate::provider::CacheWarming>,
    /// Round 342: top-level `websearch`.
    websearch: Option<WebSearchSettings>,
}

/// Parse one layer's `instructions` array
/// (round 232). Strict, values never echoed in
/// warnings (an entry could be a secret pasted
/// into the wrong field): a non-array, a
/// non-string/empty/overlong/control-char entry,
/// a `{env:…}`/`{file:…}` reference (never
/// substituted here) and an HTTP(S) entry (not
/// fetched) each warn by layer and are dropped.
/// An untrusted (project) layer's absolute/`~/…`/
/// `..` entries are dropped the same way — the
/// loader re-checks confinement at resolution.
fn parse_instructions_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    trusted: bool,
    warnings: &mut Vec<String>,
) -> Vec<ConfiguredInstructionEntry> {
    let Some(value) = root.get("instructions") else {
        return Vec::new();
    };
    let Some(entries) = value.as_array() else {
        warnings.push(format!(
            "{source}: instructions is not an array and was ignored"
        ));
        return Vec::new();
    };
    let mut out: Vec<ConfiguredInstructionEntry> = Vec::new();
    let mut unusable = false;
    let mut urls = false;
    let mut confined = false;
    for entry in entries {
        let Some(text) = entry.as_str().map(str::trim) else {
            unusable = true;
            continue;
        };
        if text.is_empty()
            || text.len() > 512
            || text.chars().any(char::is_control)
            || text.contains("{env:")
            || text.contains("{file:")
        {
            unusable = true;
            continue;
        }
        if text.starts_with("http://") || text.starts_with("https://") {
            urls = true;
            continue;
        }
        if !trusted {
            let normalized = text.replace('\\', "/");
            let absolute = normalized.starts_with('/')
                || normalized.starts_with("~/")
                || (normalized.len() >= 3
                    && normalized.as_bytes()[0].is_ascii_alphabetic()
                    && normalized.as_bytes()[1] == b':'
                    && normalized.as_bytes()[2] == b'/');
            if absolute || normalized.split('/').any(|seg| seg == "..") {
                confined = true;
                continue;
            }
        }
        if out.len() >= MAX_INSTRUCTIONS_PER_LAYER {
            warnings.push(format!(
                "{source}: more than {MAX_INSTRUCTIONS_PER_LAYER} instructions entries; the rest were ignored"
            ));
            break;
        }
        out.push(ConfiguredInstructionEntry {
            entry: text.to_string(),
            source: source.to_string(),
            trusted,
            base_dir: None,
        });
    }
    if unusable {
        warnings.push(format!(
            "{source}: an instructions entry is not a usable path and was ignored"
        ));
    }
    if urls {
        warnings.push(format!(
            "{source}: URL instructions entries are not fetched and were ignored"
        ));
    }
    if confined {
        warnings.push(format!(
            "{source}: project instructions entries are confined to relative paths inside the project; absolute, ~/ and .. entries were ignored"
        ));
    }
    out
}

/// Parse one layer's `skills` value (round 265):
/// the v2 array (local directories and HTTP
/// catalog URLs mixed) or the v1
/// `{paths, urls}` object. Strict, values never
/// echoed in warnings: a wrong shape, a
/// non-string/empty/overlong/control-char entry,
/// a `{env:…}`/`{file:…}` reference (never
/// substituted here), an unknown v1 sub-key
/// (named) and an HTTP(S) entry (not fetched)
/// each warn by layer and are dropped. An
/// untrusted (project) layer's absolute/`~/…`/
/// `..` entries are dropped the same way — the
/// loader re-checks confinement canonically at
/// resolution.
fn parse_skills_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    trusted: bool,
    warnings: &mut Vec<String>,
) -> Vec<ConfiguredSkillEntry> {
    let Some(value) = root.get("skills") else {
        return Vec::new();
    };
    let mut raw_entries: Vec<&Value> = Vec::new();
    match value {
        Value::Array(entries) => raw_entries.extend(entries.iter()),
        Value::Object(map) => {
            for (key, field) in map {
                match key.as_str() {
                    "paths" | "urls" => match field.as_array() {
                        Some(entries) => raw_entries.extend(entries.iter()),
                        None => warnings.push(format!(
                            "{source}: skills.{key} is not an array and was ignored"
                        )),
                    },
                    _ if key.len() <= 64
                        && key
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') =>
                    {
                        warnings.push(format!(
                            "{source}: skills.{key} is not applied here and was ignored"
                        ));
                    }
                    _ => warnings.push(format!(
                        "{source}: skills has a key that is not applied here and was ignored"
                    )),
                }
            }
        }
        _ => {
            warnings.push(format!(
                "{source}: skills is not an array or a {{paths, urls}} object and was ignored"
            ));
            return Vec::new();
        }
    }
    let mut out: Vec<ConfiguredSkillEntry> = Vec::new();
    let mut unusable = false;
    let mut urls = false;
    let mut confined = false;
    for entry in raw_entries {
        let Some(text) = entry.as_str().map(str::trim) else {
            unusable = true;
            continue;
        };
        if text.is_empty()
            || text.len() > 512
            || text.chars().any(char::is_control)
            || text.contains("{env:")
            || text.contains("{file:")
        {
            unusable = true;
            continue;
        }
        if text.starts_with("http://") || text.starts_with("https://") {
            urls = true;
            continue;
        }
        if !trusted {
            let normalized = text.replace('\\', "/");
            let absolute = normalized.starts_with('/')
                || normalized.starts_with("~/")
                || (normalized.len() >= 3
                    && normalized.as_bytes()[0].is_ascii_alphabetic()
                    && normalized.as_bytes()[1] == b':'
                    && normalized.as_bytes()[2] == b'/');
            if absolute || normalized.split('/').any(|seg| seg == "..") {
                confined = true;
                continue;
            }
        }
        if out.len() >= MAX_SKILLS_PER_LAYER {
            warnings.push(format!(
                "{source}: more than {MAX_SKILLS_PER_LAYER} skills entries; the rest were ignored"
            ));
            break;
        }
        out.push(ConfiguredSkillEntry {
            entry: text.to_string(),
            source: source.to_string(),
            trusted,
            base_dir: None,
        });
    }
    if unusable {
        warnings.push(format!(
            "{source}: a skills entry is not a usable path and was ignored"
        ));
    }
    if urls {
        warnings.push(format!(
            "{source}: URL skills entries (HTTP catalogs) are not fetched and were ignored"
        ));
    }
    if confined {
        warnings.push(format!(
            "{source}: project skills entries are confined to relative paths inside the project; absolute, ~/ and .. entries were ignored"
        ));
    }
    out
}

/// Parse one layer's `compaction` object
/// (round 233; `keep` / `buffer` /
/// `preserve_recent_tokens` round 263) into
/// settings with this layer as each field's
/// source. Strict: a non-object, a
/// wrong-typed field, an out-of-range value,
/// and any other key (OpenCode's `background`,
/// or a typo) warn by field
/// name only — values are never echoed — and
/// contribute nothing. Within one layer the
/// newer spelling wins: `keep.tokens` over
/// `preserve_recent_tokens`, `buffer` over
/// `reserved` (a disagreement warns).
fn parse_compaction_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> CompactionSettings {
    let mut settings = CompactionSettings::default();
    let Some(value) = root.get("compaction") else {
        return settings;
    };
    let Some(map) = value.as_object() else {
        warnings.push(format!(
            "{source}: compaction is not an object and was ignored"
        ));
        return settings;
    };
    // Round 263 alias candidates, resolved
    // after the scan so map order cannot pick
    // the winner.
    let mut keep_tokens: Option<u64> = None;
    let mut preserve_tokens: Option<u64> = None;
    let mut buffer: Option<CompactionBuffer> = None;
    let mut reserved: Option<u64> = None;
    let usable_key = |key: &str| {
        key.len() <= 64
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    for (key, field) in map {
        match key.as_str() {
            "auto" | "prune" => match field.as_bool() {
                Some(flag) => {
                    if key == "auto" {
                        settings.auto = Some(flag);
                        settings.auto_source = Some(source.to_string());
                    } else {
                        settings.prune = Some(flag);
                        settings.prune_source = Some(source.to_string());
                    }
                }
                None => warnings.push(format!(
                    "{source}: compaction.{key} is not a boolean and was ignored"
                )),
            },
            "reserved" => match field.as_u64() {
                Some(value) if value <= 2_000_000 => reserved = Some(value),
                _ => warnings.push(format!(
                    "{source}: compaction.reserved is not an integer from 0 to 2000000 and was ignored"
                )),
            },
            "buffer" => match parse_compaction_buffer(field) {
                Some(value) => buffer = Some(value),
                None => warnings.push(format!(
                    "{source}: compaction.buffer is not a percentage from 1% to 99% or an integer token count from 0 to 2000000 and was ignored"
                )),
            },
            // Round 264: v1 tail-turn cap.
            "tail_turns" => match field.as_u64() {
                Some(value) if value <= 10_000 => {
                    settings.tail_turns = Some(value);
                    settings.tail_source = Some(source.to_string());
                }
                _ => warnings.push(format!(
                    "{source}: compaction.tail_turns is not an integer from 0 to 10000 and was ignored"
                )),
            },
            "preserve_recent_tokens" => match field.as_u64() {
                Some(value) if value <= 2_000_000 => preserve_tokens = Some(value),
                _ => warnings.push(format!(
                    "{source}: compaction.preserve_recent_tokens is not an integer from 0 to 2000000 and was ignored"
                )),
            },
            "keep" => match field.as_object() {
                Some(keep) => {
                    for (sub_key, sub_field) in keep {
                        match sub_key.as_str() {
                            "tokens" => match sub_field.as_u64() {
                                Some(value) if value <= 2_000_000 => {
                                    keep_tokens = Some(value)
                                }
                                _ => warnings.push(format!(
                                    "{source}: compaction.keep.tokens is not an integer from 0 to 2000000 and was ignored"
                                )),
                            },
                            _ if usable_key(sub_key) => warnings.push(format!(
                                "{source}: compaction.keep.{sub_key} is not applied here and was ignored"
                            )),
                            _ => warnings.push(format!(
                                "{source}: compaction.keep has a key that is not applied here and was ignored"
                            )),
                        }
                    }
                    if !keep.contains_key("tokens") {
                        warnings.push(format!(
                            "{source}: compaction.keep has no tokens and was ignored"
                        ));
                    }
                }
                None => warnings.push(format!(
                    "{source}: compaction.keep is not an object and was ignored"
                )),
            },
            _ => {
                if usable_key(key) {
                    warnings.push(format!(
                        "{source}: compaction.{key} is not applied here and was ignored"
                    ));
                } else {
                    warnings.push(format!(
                        "{source}: compaction has a key that is not applied here and was ignored"
                    ));
                }
            }
        }
    }
    if let (Some(keep), Some(preserve)) = (keep_tokens, preserve_tokens) {
        if keep != preserve {
            warnings.push(format!(
                "{source}: both compaction.keep.tokens and compaction.preserve_recent_tokens are set and disagree; keep.tokens wins"
            ));
        }
    }
    if let Some(tokens) = keep_tokens.or(preserve_tokens) {
        settings.keep_tokens = Some(tokens);
        settings.keep_source = Some(source.to_string());
    }
    if let (Some(buffer_value), Some(reserved_value)) = (buffer, reserved) {
        if buffer_value != CompactionBuffer::Tokens(reserved_value) {
            warnings.push(format!(
                "{source}: both compaction.buffer and compaction.reserved are set and disagree; buffer wins"
            ));
        }
    }
    match (buffer, reserved) {
        (Some(value), _) => {
            settings.buffer = Some(value);
            settings.buffer_source = Some(source.to_string());
        }
        (None, Some(value)) => {
            settings.reserved = Some(value);
            settings.reserved_source = Some(source.to_string());
        }
        (None, None) => {}
    }
    settings
}

/// Overlay one layer's compaction fields over
/// the accumulated settings (later layer wins
/// per field, source follows the winner).
fn apply_compaction(into: &mut CompactionSettings, layer: CompactionSettings) {
    if layer.auto.is_some() {
        into.auto = layer.auto;
        into.auto_source = layer.auto_source;
    }
    if layer.prune.is_some() {
        into.prune = layer.prune;
        into.prune_source = layer.prune_source;
    }
    if layer.keep_tokens.is_some() {
        into.keep_tokens = layer.keep_tokens;
        into.keep_source = layer.keep_source;
    }
    if layer.tail_turns.is_some() {
        into.tail_turns = layer.tail_turns;
        into.tail_source = layer.tail_source;
    }
    // Round 263: `buffer` / `reserved` are one
    // setting in two spellings — a layer
    // setting either replaces the other, so a
    // later `reserved` is not shadowed by an
    // earlier `buffer` (or the reverse).
    if layer.buffer.is_some() {
        into.buffer = layer.buffer;
        into.buffer_source = layer.buffer_source;
        into.reserved = None;
        into.reserved_source = None;
    } else if layer.reserved.is_some() {
        into.reserved = layer.reserved;
        into.reserved_source = layer.reserved_source;
        into.buffer = None;
        into.buffer_source = None;
    }
}

/// Parse one layer's `snapshots` / `snapshot`
/// (round 234). A valid native V2 `snapshots`
/// wins within a layer when both are usable
/// booleans (round 296, OpenCode's migration
/// rule — this reverses round 234's v1-wins
/// reading); an unusable
/// value warns by key only — never echoed —
/// and contributes nothing, so a typo leaves
/// capture on rather than switching undo off.
fn parse_snapshots_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> SnapshotSettings {
    let mut usable: Vec<(&str, bool)> = Vec::new();
    for key in ["snapshot", "snapshots"] {
        if let Some(value) = root.get(key) {
            match value.as_bool() {
                Some(flag) => usable.push((key, flag)),
                None => warnings.push(format!("{source}: {key} is not a boolean and was ignored")),
            }
        }
    }
    // Native V2 `snapshots` last in the scan, so it wins.
    match usable.last() {
        Some((_, flag)) => {
            if usable.len() == 2 && usable[0].1 != usable[1].1 {
                warnings.push(format!(
                    "{source}: both snapshots and snapshot are set and disagree; \
                     the native V2 snapshots spelling wins"
                ));
            }
            SnapshotSettings {
                enabled: Some(*flag),
                source: Some(source.to_string()),
            }
        }
        None => SnapshotSettings::default(),
    }
}

/// Parse one layer's `tool_output` object
/// (round 235) into settings with this layer
/// as each field's source. Strict, same shape
/// as `compaction`: a non-object, a
/// wrong-typed/out-of-range `max_lines` /
/// `max_bytes`, and any other key warn by
/// field name only — values are never echoed —
/// and contribute nothing.
fn parse_tool_output_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> ToolOutputSettings {
    let mut settings = ToolOutputSettings::default();
    let Some(value) = root.get("tool_output") else {
        return settings;
    };
    let Some(map) = value.as_object() else {
        warnings.push(format!(
            "{source}: tool_output is not an object and was ignored"
        ));
        return settings;
    };
    for (key, field) in map {
        let cap = match key.as_str() {
            "max_lines" => Some(crate::tools::MAX_TOOL_OUTPUT_MAX_LINES as u64),
            "max_bytes" => Some(crate::tools::MAX_TOOL_OUTPUT_MAX_BYTES as u64),
            _ => None,
        };
        match cap {
            Some(cap) => match field.as_u64() {
                Some(n) if (1..=cap).contains(&n) => {
                    if key == "max_lines" {
                        settings.max_lines = Some(n as usize);
                        settings.max_lines_source = Some(source.to_string());
                    } else {
                        settings.max_bytes = Some(n as usize);
                        settings.max_bytes_source = Some(source.to_string());
                    }
                }
                _ => warnings.push(format!(
                    "{source}: tool_output.{key} is not an integer from 1 to {cap} and was ignored"
                )),
            },
            None => {
                if key.len() <= 64
                    && key
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    warnings.push(format!(
                        "{source}: tool_output.{key} is not applied here and was ignored"
                    ));
                } else {
                    warnings.push(format!(
                        "{source}: tool_output has a key that is not applied here and was ignored"
                    ));
                }
            }
        }
    }
    settings
}

/// Overlay one trusted layer's `tool_output`
/// fields over the accumulated settings (later
/// layer wins per field, source follows).
fn apply_tool_output(into: &mut ToolOutputSettings, layer: ToolOutputSettings) {
    if layer.max_lines.is_some() {
        into.max_lines = layer.max_lines;
        into.max_lines_source = layer.max_lines_source;
    }
    if layer.max_bytes.is_some() {
        into.max_bytes = layer.max_bytes;
        into.max_bytes_source = layer.max_bytes_source;
    }
}

/// Apply a project layer's `tool_output`
/// tighten-only (round 235): a field applies
/// only when it lowers the effective limit
/// (configured or default); raising warns and
/// is ignored, so a checkout cannot flood the
/// context. Source follows the winning lower
/// value.
fn tighten_tool_output(
    into: &mut ToolOutputSettings,
    layer: ToolOutputSettings,
    source: &str,
    warnings: &mut Vec<String>,
) {
    if let Some(lines) = layer.max_lines {
        if lines < into.effective_max_lines() {
            into.max_lines = Some(lines);
            into.max_lines_source = Some(source.to_string());
        } else if lines > into.effective_max_lines() {
            warnings.push(format!(
                "{source}: tool_output.max_lines in project config is ignored — \
                 project config may only lower tool_output limits, not raise them; \
                 run `boc import` yourself if you trust this project config"
            ));
        }
    }
    if let Some(bytes) = layer.max_bytes {
        if bytes < into.effective_max_bytes() {
            into.max_bytes = Some(bytes);
            into.max_bytes_source = Some(source.to_string());
        } else if bytes > into.effective_max_bytes() {
            warnings.push(format!(
                "{source}: tool_output.max_bytes in project config is ignored — \
                 project config may only lower tool_output limits, not raise them; \
                 run `boc import` yourself if you trust this project config"
            ));
        }
    }
}

/// Parse one layer's `shell` (round 236). Strict:
/// a non-string or a value
/// [`crate::shell_escape::validate_shell`] refuses
/// (relative path, embedded arguments, unknown
/// shell, `{env:…}`/`{file:…}` reference) warns by
/// key only — the value is never echoed — and
/// contributes nothing, so a typo leaves the
/// platform default in charge.
fn parse_shell_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> ShellSettings {
    let Some(value) = root.get("shell") else {
        return ShellSettings::default();
    };
    match value.as_str().map(crate::shell_escape::validate_shell) {
        Some(Ok(shell)) => ShellSettings {
            shell: Some(shell),
            source: Some(source.to_string()),
        },
        Some(Err(problem)) => {
            warnings.push(format!("{source}: {problem} and was ignored"));
            ShellSettings::default()
        }
        None => {
            warnings.push(format!("{source}: shell is not a string and was ignored"));
            ShellSettings::default()
        }
    }
}

/// Parse one layer's `worktree` object (round
/// 289). Strict: a non-object, a non-string
/// `directory`, or a value
/// [`crate::worktrees::validate_worktree_directory`]
/// refuses warns by key only — the value is
/// never echoed — and contributes nothing, so a
/// typo leaves the sibling default in charge.
/// Keys other than `directory` are named as not
/// applied (strategy options belong to plugins
/// in OpenCode; there are none here) without
/// echoing their values; an unusable key name
/// is counted, not shown.
pub(crate) fn parse_worktree_value(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> WorktreeSettings {
    let Some(value) = root.get("worktree") else {
        return WorktreeSettings::default();
    };
    let Some(map) = value.as_object() else {
        warnings.push(format!(
            "{source}: worktree is not an object and was ignored"
        ));
        return WorktreeSettings::default();
    };
    let mut other: Vec<String> = Vec::new();
    let mut unusable_keys = 0usize;
    for key in map.keys() {
        if key == "directory" {
            continue;
        }
        if key.len() <= 64
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            other.push(key.clone());
        } else {
            unusable_keys += 1;
        }
    }
    if !other.is_empty() || unusable_keys > 0 {
        other.sort();
        other.dedup();
        let named = if other.is_empty() {
            String::new()
        } else {
            format!(" ({})", other.join(", "))
        };
        let counted = if unusable_keys > 0 {
            format!(" (+{unusable_keys} unusable key name(s))")
        } else {
            String::new()
        };
        warnings.push(format!(
            "{source}: worktree keys other than directory{named}{counted} \
             are not applied here and were ignored"
        ));
    }
    match map.get("directory") {
        None => WorktreeSettings::default(),
        Some(Value::String(text)) => match crate::worktrees::validate_worktree_directory(text) {
            Ok(directory) => WorktreeSettings {
                directory: Some(directory),
                source: Some(source.to_string()),
            },
            Err(problem) => {
                warnings.push(format!("{source}: {problem} and was ignored"));
                WorktreeSettings::default()
            }
        },
        Some(_) => {
            warnings.push(format!(
                "{source}: worktree.directory is not a string and was ignored"
            ));
            WorktreeSettings::default()
        }
    }
}

/// Parse one layer's `subagent_depth` (round
/// 290 top-level, round 293 native V2
/// `experimental.subagent_depth`). Strict: a
/// whole number 0..=10 only
/// ([`parse_subagent_depth_value`]); anything
/// else warns by layer+key spelling and is
/// ignored, the value never echoed. The
/// top-level spelling parses first, then a
/// valid `experimental` value overlays it, so
/// the native V2 value wins within the layer
/// regardless of JSON key order and an invalid
/// one overrides nothing. The returned label
/// names the spelling that won
/// (`"<layer>, experimental.subagent_depth"`).
/// A depth above the supported nesting warns
/// here too, so every layer that asks for
/// nested children hears it is not applied
/// beyond 1 — including a layer a later one
/// overrides. A non-object `experimental` is
/// left to the policies parser's warning.
pub(crate) fn parse_subagent_depth_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> Option<(u64, String)> {
    let mut found: Option<(u64, String)> = None;
    let mut candidates: Vec<(&str, &Value)> = Vec::new();
    if let Some(value) = root.get("subagent_depth") {
        candidates.push(("subagent_depth", value));
    }
    if let Some(value) = root
        .get("experimental")
        .and_then(Value::as_object)
        .and_then(|map| map.get("subagent_depth"))
    {
        candidates.push(("experimental.subagent_depth", value));
    }
    for (key, value) in candidates {
        match parse_subagent_depth_value(value) {
            Ok(depth) => {
                if depth > u64::from(crate::subagent::SUPPORTED_SUBAGENT_DEPTH) {
                    warnings.push(format!(
                        "{source}: {key} {depth} is not applied beyond {} \u{2014} nested subagents are not built here, so children still cannot launch their own",
                        crate::subagent::SUPPORTED_SUBAGENT_DEPTH
                    ));
                }
                let label = if key == "experimental.subagent_depth" {
                    format!("{source}, experimental.subagent_depth")
                } else {
                    source.to_string()
                };
                found = Some((depth, label));
            }
            Err(problem) => {
                // `problem` names the bare key;
                // re-spell it for the experimental
                // home so the warning points at the
                // key actually written.
                let problem = if key == "experimental.subagent_depth" {
                    problem.replacen("subagent_depth", key, 1)
                } else {
                    problem
                };
                warnings.push(format!("{source}: {problem} and was ignored"));
            }
        }
    }
    found
}

/// Parse one layer's image limits (round 291
/// `attachment.image`, round 292 native V2
/// `media.image`): strict objects, `auto_resize`
/// a boolean, limits whole numbers inside
/// generous bounds; anything else (including
/// `{env:...}` strings and unknown keys) warns by
/// layer+key+field and is ignored, values never
/// echoed. `attachment` parses first, then valid
/// `media` fields overlay it, so a valid native
/// V2 value wins within the layer regardless of
/// JSON key order and an invalid one overrides
/// nothing. A `media` field's source names the
/// key (`"<layer>, media.image"`).
pub(crate) fn parse_attachment_value(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> ImageAttachmentSettings {
    let mut settings = ImageAttachmentSettings::default();
    for top in ["attachment", "media"] {
        let Some(value) = root.get(top) else {
            continue;
        };
        let field_source = if top == "media" {
            format!("{source}, media.image")
        } else {
            source.to_string()
        };
        let Some(map) = value.as_object() else {
            warnings.push(format!("{source}: {top} is not an object and was ignored"));
            continue;
        };
        for (key, field) in map {
            if key != "image" {
                warn_unknown_attachment_key(source, top, key, warnings);
                continue;
            }
            let Some(image) = field.as_object() else {
                warnings.push(format!(
                    "{source}: {top}.image is not an object and was ignored"
                ));
                continue;
            };
            for (key, field) in image {
                match key.as_str() {
                    "auto_resize" => match field.as_bool() {
                        Some(value) => {
                            settings.auto_resize = Some(value);
                            settings.auto_resize_source = Some(field_source.clone());
                        }
                        None => warnings.push(format!(
                            "{source}: {top}.image.auto_resize is not a boolean and was ignored"
                        )),
                    },
                    "max_width" | "max_height" => {
                        match field.as_u64().filter(|n| {
                            (1..=u64::from(MAX_CONFIGURED_IMAGE_DIMENSION)).contains(n)
                        }) {
                            Some(n) => {
                                if key == "max_width" {
                                    settings.max_width = Some(n as u32);
                                    settings.max_width_source = Some(field_source.clone());
                                } else {
                                    settings.max_height = Some(n as u32);
                                    settings.max_height_source = Some(field_source.clone());
                                }
                            }
                            None => warnings.push(format!(
                                "{source}: {top}.image.{key} is not an integer from 1 to {MAX_CONFIGURED_IMAGE_DIMENSION} and was ignored"
                            )),
                        }
                    }
                    "max_base64_bytes" => match field
                        .as_u64()
                        .filter(|n| (1..=MAX_CONFIGURED_IMAGE_BASE64_BYTES as u64).contains(n))
                    {
                        Some(n) => {
                            settings.max_base64_bytes = Some(n as usize);
                            settings.max_base64_bytes_source = Some(field_source.clone());
                        }
                        None => warnings.push(format!(
                            "{source}: {top}.image.max_base64_bytes is not an integer from 1 to {MAX_CONFIGURED_IMAGE_BASE64_BYTES} and was ignored"
                        )),
                    },
                    _ => warn_unknown_attachment_key(
                        source,
                        &format!("{top}.image"),
                        key,
                        warnings,
                    ),
                }
            }
        }
    }
    settings
}

fn warn_unknown_attachment_key(source: &str, parent: &str, key: &str, warnings: &mut Vec<String>) {
    if key.len() <= 64
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        warnings.push(format!(
            "{source}: {parent}.{key} is not applied here and was ignored"
        ));
    } else {
        warnings.push(format!(
            "{source}: {parent} has a key that is not applied here and was ignored"
        ));
    }
}

/// Overlay one trusted/user layer's
/// `attachment.image` fields (later wins).
fn apply_attachment(into: &mut ImageAttachmentSettings, layer: ImageAttachmentSettings) {
    if layer.auto_resize.is_some() {
        into.auto_resize = layer.auto_resize;
        into.auto_resize_source = layer.auto_resize_source;
    }
    if layer.max_width.is_some() {
        into.max_width = layer.max_width;
        into.max_width_source = layer.max_width_source;
    }
    if layer.max_height.is_some() {
        into.max_height = layer.max_height;
        into.max_height_source = layer.max_height_source;
    }
    if layer.max_base64_bytes.is_some() {
        into.max_base64_bytes = layer.max_base64_bytes;
        into.max_base64_bytes_source = layer.max_base64_bytes_source;
    }
}

/// Apply a project layer's `attachment.image`
/// tighten-only (round 291): a numeric field
/// applies only below the effective limit
/// (configured, else the OpenCode default) and
/// `auto_resize: false` sticks; raising a limit
/// or re-enabling resize warns and is ignored, so
/// a checkout cannot enlarge the image payload
/// that leaves the machine. An equal value is a
/// silent no-op.
fn tighten_attachment(
    into: &mut ImageAttachmentSettings,
    layer: ImageAttachmentSettings,
    source: &str,
    warnings: &mut Vec<String>,
) {
    // Round 292: the warning names the spelling
    // the project used (`media.image` when the
    // field source says so, else `attachment.image`).
    let label = |field_source: &Option<String>| {
        if field_source
            .as_deref()
            .is_some_and(|text| text.contains("media.image"))
        {
            "media.image"
        } else {
            "attachment.image"
        }
    };
    if let Some(auto_resize) = layer.auto_resize {
        if !auto_resize {
            into.auto_resize = Some(false);
            into.auto_resize_source = layer
                .auto_resize_source
                .clone()
                .or_else(|| Some(source.to_string()));
        } else {
            warnings.push(format!(
                "{source}: {}.auto_resize true in project config is ignored \u{2014} project config may only set it false; run `boc import` yourself if you trust this project config",
                label(&layer.auto_resize_source)
            ));
        }
    }
    macro_rules! tighten {
        ($field:ident, $source_field:ident, $effective:ident, $name:literal) => {
            if let Some(value) = layer.$field {
                if value < into.$effective() {
                    into.$field = Some(value);
                    into.$source_field = layer
                        .$source_field
                        .clone()
                        .or_else(|| Some(source.to_string()));
                } else if value > into.$effective() {
                    warnings.push(format!(
                        "{source}: {}.{} in project config is ignored \u{2014} project config may only lower attachment.image/media.image limits, not raise them; run `boc import` yourself if you trust this project config",
                        label(&layer.$source_field),
                        $name
                    ));
                }
            }
        };
    }
    tighten!(
        max_width,
        max_width_source,
        effective_max_width,
        "max_width"
    );
    tighten!(
        max_height,
        max_height_source,
        effective_max_height,
        "max_height"
    );
    tighten!(
        max_base64_bytes,
        max_base64_bytes_source,
        effective_max_base64_bytes,
        "max_base64_bytes"
    );
}

/// Parse one layer's top-level `tools` map
/// (round 237) into entries carrying this layer
/// as their source. Aliases/globs/validation are
/// the agent `tools:` rules
/// ([`crate::agents::parse_tools_json`]); warnings
/// name tools/keys only. An untrusted (project)
/// layer may only disable: its `true` entries
/// warn by tool name and are dropped, so a
/// checkout cannot re-enable a tool the user
/// switched off.
fn parse_tools_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    trusted: bool,
    warnings: &mut Vec<String>,
) -> Vec<GlobalToolEntry> {
    let Some(value) = root.get("tools") else {
        return Vec::new();
    };
    let mut local = Vec::new();
    let toggles = crate::agents::parse_tools_json(value, &mut local);
    for warning in local {
        warnings.push(format!("{source}: {warning}"));
    }
    let mut out = Vec::new();
    for toggle in toggles {
        if !trusted && toggle.enabled {
            warnings.push(format!(
                "{source}: tools.{} true in project config is ignored — \
                 project config may only disable tools, not re-enable \
                 them; run `boc import` yourself if you trust this \
                 project config",
                toggle.name
            ));
            continue;
        }
        out.push(GlobalToolEntry {
            name: toggle.name,
            enabled: toggle.enabled,
            source: source.to_string(),
        });
    }
    out
}

/// Parse one layer's `watcher` object (round
/// 238) into entries carrying this layer as
/// their source. Validation is
/// [`crate::tools::parse_watcher_value`];
/// warnings name keys only, never patterns.
/// Every layer may contribute, project
/// included: ignoring more is tighten-only.
fn parse_watcher_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> Vec<crate::tools::WatcherEntry> {
    let Some(value) = root.get("watcher") else {
        return Vec::new();
    };
    let mut local = Vec::new();
    let entries = crate::tools::parse_watcher_value(value, source, &mut local);
    for warning in local {
        warnings.push(format!("{source}: {warning}"));
    }
    entries
}

/// Parse one layer's `update`/`autoupdate`
/// (round 239). Validation is
/// [`crate::update::parse_update_values`];
/// warnings name keys only, never values.
fn parse_update_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> UpdateSettings {
    let mut local = Vec::new();
    let settings = crate::update::parse_update_values(
        root.get("update"),
        root.get("autoupdate"),
        source,
        &mut local,
    );
    for warning in local {
        warnings.push(format!("{source}: {warning}"));
    }
    settings
}

/// Parse one layer's `lsp` value (round 279).
/// Validation is [`crate::lsp::parse_lsp_value`];
/// warnings name servers/fields only, never
/// command arguments, env values or
/// initialization options.
fn parse_lsp_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    trusted: bool,
    env: &dyn Fn(&str) -> Option<String>,
    warnings: &mut Vec<String>,
) -> LspSettings {
    match root.get("lsp") {
        Some(value) => parse_lsp_value(value, source, trusted, env, warnings),
        None => LspSettings::default(),
    }
}

/// Parse one layer's `policies` +
/// `experimental.policies` (round 240).
/// Validation is
/// [`crate::policies::parse_policies_root`];
/// warnings name actions/keys only, never
/// resource patterns.
fn parse_policies_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> Vec<PolicyStatement> {
    crate::policies::parse_policies_root(root, source, warnings)
}

/// Parse one layer's `default_agent` (round 229).
/// A usable name is stored lowercase; anything
/// else warns by key only (the value could be a
/// secret pasted into the wrong field) and the
/// layer contributes nothing.
fn parse_default_agent(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    let value = root.get("default_agent")?;
    match value.as_str().map(str::trim) {
        Some(name) if crate::agents::valid_agent_name(name) => Some(name.to_ascii_lowercase()),
        _ => {
            warnings.push(format!(
                "{source}: default_agent is not a usable agent name and was ignored"
            ));
            None
        }
    }
}

/// Parse one layer's `disabled_providers` /
/// `enabled_providers` (round 227). Strict: a
/// non-array, non-string or unusable entry warns
/// by key only (an unusable entry could be a
/// pasted secret) and is dropped; an empty
/// allowlist warns and is ignored.
fn parse_provider_list(
    root: &serde_json::Map<String, Value>,
    key: &str,
    source: &str,
    warnings: &mut Vec<String>,
) -> Option<Vec<String>> {
    let value = root.get(key)?;
    let Some(entries) = value.as_array() else {
        warnings.push(format!("{source}: {key} is not an array and was ignored"));
        return None;
    };
    let mut out: Vec<String> = Vec::new();
    let mut dropped = false;
    for entry in entries {
        match entry.as_str().map(str::trim) {
            Some(id) if valid_provider_id(id) => {
                if !out.iter().any(|seen| seen == id) {
                    out.push(id.to_string());
                }
            }
            _ => dropped = true,
        }
    }
    if dropped {
        warnings.push(format!(
            "{source}: {key} has an entry that is not a usable provider id; it was ignored"
        ));
    }
    if out.len() > 256 {
        warnings.push(format!(
            "{source}: {key} has more than 256 entries; the rest were ignored"
        ));
        out.truncate(256);
    }
    if key == "enabled_providers" && out.is_empty() {
        warnings.push(format!(
            "{source}: enabled_providers is empty and was ignored (no allowlist)"
        ));
        return None;
    }
    Some(out)
}

fn str_field_warn(
    obj: &serde_json::Map<String, Value>,
    keys: &[&str],
    provider_id: &str,
    source: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    for key in keys {
        match obj.get(*key) {
            None | Some(Value::Null) => continue,
            Some(Value::String(value)) if !value.trim().is_empty() => {
                return Some(value.trim().to_string())
            }
            Some(Value::String(_)) => continue,
            Some(_) => {
                warnings.push(format!(
                    "{source}: provider {provider_id:?} field {key} is not a string and was ignored"
                ));
                return None;
            }
        }
    }
    None
}

fn parse_headers(
    value: Option<&Value>,
    provider_id: &str,
    source: &str,
    warnings: &mut Vec<String>,
    into: &mut BTreeMap<String, String>,
) {
    parse_headers_ctx(value, provider_id, None, source, warnings, into)
}

/// Round 312: `parse_headers` with an optional
/// model context so per-model header warnings
/// name the model (never a value).
fn parse_headers_ctx(
    value: Option<&Value>,
    provider_id: &str,
    model: Option<&str>,
    source: &str,
    warnings: &mut Vec<String>,
    into: &mut BTreeMap<String, String>,
) {
    let ctx = match model {
        Some(model) => format!("provider {provider_id:?} model {model:?}"),
        None => format!("provider {provider_id:?}"),
    };
    let Some(value) = value else { return };
    let Some(map) = value.as_object() else {
        warnings.push(format!(
            "{source}: {ctx} headers is not an object and was ignored"
        ));
        return;
    };
    for (name, value) in map {
        if into.len() >= MAX_HEADERS_PER_PROVIDER {
            warnings.push(format!(
                "{source}: {ctx} has more than \
                 {MAX_HEADERS_PER_PROVIDER} headers; the rest were ignored"
            ));
            break;
        }
        let Some(value) = value.as_str() else {
            if crate::config::valid_header_name(name) {
                warnings.push(format!(
                    "{source}: {ctx} header {name} is not a string and was ignored"
                ));
            } else {
                warnings.push(format!(
                    "{source}: {ctx} has a header with an unusable name; it was ignored"
                ));
            }
            continue;
        };
        if let Some(problem) = header_problem(name, value) {
            warnings.push(format!(
                "{source}: {ctx}: {problem}; the header was ignored"
            ));
            continue;
        }
        into.insert(name.clone(), value.to_string());
    }
}

/// Round 309: read the three provider timeout keys
/// from one `options`/`settings` object. A usable
/// value (`false` or an in-range whole millisecond
/// count) replaces the slot; an unusable one warns
/// by field name, value never echoed, and overrides
/// nothing — so a valid V2 `settings` value wins
/// over v1 `options` in the same entry exactly like
/// `baseURL`/`apiKey`, and a typo cannot silently
/// disable a limit the user set elsewhere.
fn parse_provider_timeouts(
    obj: &serde_json::Map<String, Value>,
    spelling: &str,
    id: &str,
    source: &str,
    warnings: &mut Vec<String>,
    timeouts: &mut crate::provider::ProviderTimeouts,
) {
    for (key, slot) in [
        ("timeout", &mut timeouts.timeout),
        ("headerTimeout", &mut timeouts.header_timeout),
        ("chunkTimeout", &mut timeouts.chunk_timeout),
    ] {
        if let Some(value) = obj.get(key) {
            match crate::provider::parse_provider_timeout(value) {
                Some(parsed) => *slot = Some(parsed),
                None => warnings.push(format!(
                    "{source}: provider {id:?} {spelling}.{key} is not a usable timeout (whole milliseconds {}..={} or false) and was ignored",
                    crate::provider::PROVIDER_TIMEOUT_MIN_MS,
                    crate::provider::PROVIDER_TIMEOUT_MAX_MS
                )),
            }
        }
    }
}

/// Round 310: read `setCacheKey` from one
/// `options`/`settings` object. A boolean replaces
/// the slot; anything else warns by field name,
/// value never echoed, and overrides nothing — so
/// a valid V2 `settings` value wins over v1
/// `options` in the same entry, and a typo cannot
/// silently strip a key the user set elsewhere.
fn parse_provider_set_cache_key(
    obj: &serde_json::Map<String, Value>,
    spelling: &str,
    id: &str,
    source: &str,
    warnings: &mut Vec<String>,
    slot: &mut Option<bool>,
) {
    if let Some(value) = obj.get("setCacheKey") {
        match value.as_bool() {
            Some(parsed) => *slot = Some(parsed),
            None => warnings.push(format!(
                "{source}: provider {id:?} {spelling}.setCacheKey is not a boolean and was ignored"
            )),
        }
    }
}

/// Parse one trusted-layer provider entry. Strict
/// about types (wrong-typed known fields warn by
/// field name), loose about unknown OpenCode keys,
/// which are ignored. Round 295 reads the native V2
/// entry shape — `settings.baseURL` / `settings.apiKey`
/// (a valid V2 value wins over the v1 `options`/direct
/// spelling in the same entry, an invalid one overrides
/// nothing), `package` (the v2 spelling of `npm`),
/// `env` (ordered credential variable names; the first
/// set one applies, the rest are named not applied —
/// this client carries one env name per provider),
/// the v1 `api` endpoint alias, and per-model
/// `disabled: true` / `status: "deprecated"`. Other
/// `settings` keys, `canonical`,
/// `compatibility` and `discovery` warn by name as
/// not applied (no catalog inheritance, no gateway
/// discovery here); round 311 applies `body`
/// (sanitized fields merged under the turn's own,
/// reserved/oversized fields warn by name);
/// round 314 applies `modelID` (the map key stays
/// selectable, the value is sent as the wire id). A package that is not
/// OpenAI chat-compatible with no endpoint of its
/// own is skipped with a warning: this client speaks
/// the OpenAI chat dialect only, so that provider
/// would fail mysteriously at request time; with an
/// endpoint (a proxy override) it is kept and the
/// dialect deviation is named.
fn parse_provider_entry(
    id: &str,
    value: &Value,
    source: &str,
    env: &dyn Fn(&str) -> Option<String>,
    warnings: &mut Vec<String>,
) -> Option<ProviderConfig> {
    if !valid_provider_id(id) {
        warnings.push(format!(
            "{source}: a provider id is not usable and that provider was skipped"
        ));
        return None;
    }
    let Some(obj) = value.as_object() else {
        warnings.push(format!(
            "{source}: provider {id:?} entry is not an object and was skipped"
        ));
        return None;
    };
    let mut provider = ProviderConfig {
        id: id.to_string(),
        ..Default::default()
    };
    provider.name = str_field_warn(obj, &["name"], id, source, warnings).filter(|name| {
        let ok = name.chars().count() <= 128 && !name.chars().any(|c| c.is_control());
        if !ok {
            warnings.push(format!(
                "{source}: provider {id:?} name is too long or contains control characters and was ignored"
            ));
        }
        ok
    });
    provider.base_url = str_field_warn(
        obj,
        &["base_url", "baseURL", "baseUrl", "url", "api"],
        id,
        source,
        warnings,
    );
    provider.api_key = str_field_warn(obj, &["api_key", "apiKey"], id, source, warnings);
    provider.api_key_env = str_field_warn(obj, &["api_key_env", "apiKeyEnv"], id, source, warnings);
    parse_headers(
        obj.get("headers"),
        id,
        source,
        warnings,
        &mut provider.headers,
    );
    if let Some(options) = obj.get("options") {
        match options.as_object() {
            Some(options) => {
                if provider.base_url.is_none() {
                    provider.base_url = str_field_warn(
                        options,
                        &["baseURL", "base_url", "baseUrl", "url"],
                        id,
                        source,
                        warnings,
                    );
                }
                if provider.api_key.is_none() {
                    provider.api_key =
                        str_field_warn(options, &["apiKey", "api_key"], id, source, warnings);
                }
                if provider.api_key_env.is_none() {
                    provider.api_key_env = str_field_warn(
                        options,
                        &["apiKeyEnv", "api_key_env"],
                        id,
                        source,
                        warnings,
                    );
                }
                parse_headers(
                    options.get("headers"),
                    id,
                    source,
                    warnings,
                    &mut provider.headers,
                );
                parse_provider_timeouts(
                    options,
                    "options",
                    id,
                    source,
                    warnings,
                    &mut provider.timeouts,
                );
                parse_provider_set_cache_key(
                    options,
                    "options",
                    id,
                    source,
                    warnings,
                    &mut provider.set_cache_key,
                );
                // Round 320: v1
                // `options.reasoningEffort` applies
                // (a valid V2 settings value below
                // wins); Experiential never takes it.
                if options.contains_key("reasoningEffort") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.reasoningEffort is not applied — Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (effort, problems) =
                            crate::provider::parse_settings_reasoning_effort(options);
                        if effort.is_some() {
                            provider.reasoning_effort = effort;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 321: v1
                // `options.textVerbosity` applies
                // (a valid V2 settings value below
                // wins); Experiential never takes it.
                if options.contains_key("textVerbosity") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.textVerbosity is not applied — Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (verbosity, problems) =
                            crate::provider::parse_settings_text_verbosity(options);
                        if verbosity.is_some() {
                            provider.text_verbosity = verbosity;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 329: v1
                // `options.serviceTier` applies
                // (a valid V2 settings value below
                // wins); Experiential never takes
                // it, and a project layer never
                // reaches here (provider keys are
                // trusted-only), so a checkout
                // cannot raise turn billing.
                if options.contains_key("serviceTier") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.serviceTier is not applied — Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (tier, problems) =
                            crate::provider::parse_settings_service_tier(options);
                        if tier.is_some() {
                            provider.service_tier = tier;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 330: v1
                // `options.parallelToolCalls`
                // applies (a valid V2 settings
                // value below wins); Experiential
                // never takes it, and a project
                // layer never reaches here
                // (provider keys are trusted-only).
                if options.contains_key("parallelToolCalls") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.parallelToolCalls is not applied — Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (parallel, problems) =
                            crate::provider::parse_settings_parallel_tool_calls(options);
                        if parallel.is_some() {
                            provider.parallel_tool_calls = parallel;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 331: v1
                // `options.temperature` applies (a
                // valid V2 settings value below
                // wins); Experiential never takes
                // it, and a project layer never
                // reaches here.
                if options.contains_key("temperature") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.temperature is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (temperature, problems) =
                            crate::provider::parse_settings_temperature(options);
                        if temperature.is_some() {
                            provider.temperature = temperature;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 332: v1 `options.topP`
                // applies (a valid V2 settings
                // value below wins); Experiential
                // never takes it, and a project
                // layer never reaches here.
                if options.contains_key("topP") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.topP is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (top_p, problems) = crate::provider::parse_settings_top_p(options);
                        if top_p.is_some() {
                            provider.top_p = top_p;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 333: v1
                // `options.frequencyPenalty` /
                // `options.presencePenalty` apply
                // (valid V2 settings values below
                // win); Experiential never takes
                // them, and a project layer never
                // reaches here.
                if options.contains_key("frequencyPenalty") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.frequencyPenalty is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (frequency_penalty, problems) =
                            crate::provider::parse_settings_frequency_penalty(options);
                        if frequency_penalty.is_some() {
                            provider.frequency_penalty = frequency_penalty;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                if options.contains_key("presencePenalty") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.presencePenalty is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (presence_penalty, problems) =
                            crate::provider::parse_settings_presence_penalty(options);
                        if presence_penalty.is_some() {
                            provider.presence_penalty = presence_penalty;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 334: v1
                // `options.topK` / `options.minP`
                // apply (valid V2 settings values
                // below win); Experiential never
                // takes them, and a project layer
                // never reaches here.
                if options.contains_key("topK") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.topK is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (top_k, problems) = crate::provider::parse_settings_top_k(options);
                        if top_k.is_some() {
                            provider.top_k = top_k;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                if options.contains_key("minP") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.minP is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (min_p, problems) = crate::provider::parse_settings_min_p(options);
                        if min_p.is_some() {
                            provider.min_p = min_p;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 335: v1 `options.seed`
                // applies (a valid V2 settings
                // value below wins);
                // Experiential never takes it,
                // and a project layer never
                // reaches here.
                if options.contains_key("seed") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.seed is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (seed, problems) = crate::provider::parse_settings_seed(options);
                        if seed.is_some() {
                            provider.seed = seed;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 336: v1
                // `options.maxTokens` applies
                // (a valid V2 settings value
                // below wins); Experiential
                // never takes it, and a
                // project layer never reaches
                // here.
                if options.contains_key("maxTokens") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.maxTokens is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (max_tokens, problems) =
                            crate::provider::parse_settings_max_tokens(options);
                        if max_tokens.is_some() {
                            provider.max_tokens = max_tokens;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 337: v1
                // `options.stopSequences` (or
                // `options.stop`) applies (a
                // valid V2 settings value below
                // wins); Experiential never
                // takes it, and a project layer
                // never reaches here.
                if options.contains_key("stopSequences") || options.contains_key("stop") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.stopSequences is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (stop_sequences, problems) =
                            crate::provider::parse_settings_stop_sequences(options);
                        if stop_sequences.is_some() {
                            provider.stop_sequences = stop_sequences;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 338: v1
                // `options.responseFormat` applies (a
                // valid V2 settings value below
                // wins); Experiential never
                // takes it, and a project layer
                // never reaches here.
                if options.contains_key("responseFormat") || options.contains_key("response_format")
                {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.responseFormat is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (response_format, response_schema, problems) =
                            crate::provider::parse_settings_response_format(options);
                        if response_format.is_some() {
                            provider.response_format = response_format;
                            provider.response_schema = response_schema;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
                // Round 338: v1
                // `options.toolChoice` applies (a
                // valid V2 settings value below
                // wins); Experiential never
                // takes it, and a project layer
                // never reaches here.
                if options.contains_key("toolChoice") || options.contains_key("tool_choice") {
                    if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        warnings.push(format!(
                            "{source}: provider {id:?} options.toolChoice is not applied \u{2014} Experiential Labs route cannot be reshaped"
                        ));
                    } else {
                        let (tool_choice, tool_choice_name, problems) =
                            crate::provider::parse_settings_tool_choice(options);
                        if tool_choice.is_some() {
                            provider.tool_choice = tool_choice;
                            provider.tool_choice_name = tool_choice_name;
                        }
                        for problem in problems {
                            warnings.push(format!(
                                "{source}: provider {id:?} {}",
                                problem.replacen("settings.", "options.", 1)
                            ));
                        }
                    }
                }
            }
            None => warnings.push(format!(
                "{source}: provider {id:?} options is not an object and was ignored"
            )),
        }
    }
    // Round 295: `env` — ordered credential variable
    // names. Round 299: the whole chain is carried
    // (first valid name primary, the rest fallbacks
    // in declared order) and resolved at use time,
    // first set non-empty wins — no parse-time pick,
    // so a variable set later still counts. An
    // explicit v1 key/env already read wins over the
    // list; a valid `settings.apiKey` below wins
    // over both.
    match obj.get("env") {
        None => {}
        Some(Value::Array(entries)) => {
            let mut names: Vec<String> = Vec::new();
            let mut unusable = false;
            for entry in entries.iter().take(16) {
                match entry.as_str() {
                    Some(name) if crate::provider::valid_api_key_env_name(name.trim()) => {
                        let name = name.trim().to_string();
                        if !names.contains(&name) {
                            names.push(name);
                        }
                    }
                    _ => unusable = true,
                }
            }
            if entries.len() > 16 {
                unusable = true;
            }
            if unusable {
                warnings.push(format!(
                    "{source}: provider {id:?} env has an entry that is not a usable environment variable name; it was ignored"
                ));
            }
            if provider.api_key.is_none() && provider.api_key_env.is_none() {
                let mut names = names.into_iter();
                provider.api_key_env = names.next();
                provider.api_key_env_fallbacks = names.collect();
            }
        }
        Some(_) => warnings.push(format!(
            "{source}: provider {id:?} env is not an array and was ignored"
        )),
    }
    // Round 295: native V2 `settings` — `baseURL` /
    // `apiKey` win over the v1 spellings above when
    // valid; every other key warns by name as not
    // applied (package-specific controls this client
    // does not send; values never echoed).
    match obj.get("settings") {
        None => {}
        Some(Value::Object(settings)) => {
            if let Some(base_url) = str_field_warn(
                settings,
                &["baseURL", "base_url", "baseUrl", "url"],
                id,
                source,
                warnings,
            ) {
                provider.base_url = Some(base_url);
            }
            if let Some(api_key) =
                str_field_warn(settings, &["apiKey", "api_key"], id, source, warnings)
            {
                provider.api_key = Some(api_key);
                // The explicit V2 key replaces any env
                // reference read above; an `{env:NAME}`
                // value re-derives its env name below.
                provider.api_key_env = None;
                provider.api_key_env_fallbacks.clear();
            }
            parse_provider_timeouts(
                settings,
                "settings",
                id,
                source,
                warnings,
                &mut provider.timeouts,
            );
            parse_provider_set_cache_key(
                settings,
                "settings",
                id,
                source,
                warnings,
                &mut provider.set_cache_key,
            );
            // Round 319: `settings.cache.ttl`
            // applies; sibling cache keys warn.
            // Experiential Labs never takes it.
            if settings.contains_key("cache") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.cache is not applied — Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (ttl, warming, problems) = crate::provider::parse_cache_settings(settings);
                    if ttl.is_some() {
                        provider.cache_ttl = ttl;
                    }
                    if warming.is_some() {
                        provider.cache_warming = warming;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 320: `settings.reasoningEffort`
            // applies (winning over v1 options);
            // Experiential Labs never takes it.
            if settings.contains_key("reasoningEffort") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.reasoningEffort is not applied — Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (effort, problems) =
                        crate::provider::parse_settings_reasoning_effort(settings);
                    if effort.is_some() {
                        provider.reasoning_effort = effort;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 321: `settings.textVerbosity`
            // applies (winning over v1 options);
            // Experiential Labs never takes it.
            if settings.contains_key("textVerbosity") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.textVerbosity is not applied — Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (verbosity, problems) =
                        crate::provider::parse_settings_text_verbosity(settings);
                    if verbosity.is_some() {
                        provider.text_verbosity = verbosity;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 329: `settings.serviceTier`
            // applies (winning over v1 options);
            // Experiential Labs never takes it.
            if settings.contains_key("serviceTier") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.serviceTier is not applied — Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (tier, problems) = crate::provider::parse_settings_service_tier(settings);
                    if tier.is_some() {
                        provider.service_tier = tier;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 330: `settings.parallelToolCalls`
            // applies (winning over v1 options);
            // Experiential Labs never takes it.
            if settings.contains_key("parallelToolCalls") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.parallelToolCalls is not applied — Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (parallel, problems) =
                        crate::provider::parse_settings_parallel_tool_calls(settings);
                    if parallel.is_some() {
                        provider.parallel_tool_calls = parallel;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 331: `settings.temperature`
            // applies (winning over v1 options);
            // Experiential Labs never takes it.
            if settings.contains_key("temperature") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.temperature is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (temperature, problems) =
                        crate::provider::parse_settings_temperature(settings);
                    if temperature.is_some() {
                        provider.temperature = temperature;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 332: `settings.topP`
            // applies (winning over v1 options);
            // Experiential Labs never takes it.
            if settings.contains_key("topP") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.topP is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (top_p, problems) = crate::provider::parse_settings_top_p(settings);
                    if top_p.is_some() {
                        provider.top_p = top_p;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 333:
            // `settings.frequencyPenalty` /
            // `settings.presencePenalty` apply
            // (winning over v1 options);
            // Experiential Labs never takes
            // them.
            if settings.contains_key("frequencyPenalty") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.frequencyPenalty is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (frequency_penalty, problems) =
                        crate::provider::parse_settings_frequency_penalty(settings);
                    if frequency_penalty.is_some() {
                        provider.frequency_penalty = frequency_penalty;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            if settings.contains_key("presencePenalty") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.presencePenalty is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (presence_penalty, problems) =
                        crate::provider::parse_settings_presence_penalty(settings);
                    if presence_penalty.is_some() {
                        provider.presence_penalty = presence_penalty;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 334: `settings.topK` /
            // `settings.minP` apply (winning
            // over v1 options); Experiential
            // Labs never takes them.
            if settings.contains_key("topK") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.topK is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (top_k, problems) = crate::provider::parse_settings_top_k(settings);
                    if top_k.is_some() {
                        provider.top_k = top_k;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            if settings.contains_key("minP") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.minP is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (min_p, problems) = crate::provider::parse_settings_min_p(settings);
                    if min_p.is_some() {
                        provider.min_p = min_p;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 335: `settings.seed`
            // applies (winning over v1
            // options); Experiential Labs
            // never takes it.
            if settings.contains_key("seed") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.seed is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (seed, problems) = crate::provider::parse_settings_seed(settings);
                    if seed.is_some() {
                        provider.seed = seed;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 336: `settings.maxTokens`
            // applies (winning over v1
            // options); Experiential Labs
            // never takes it.
            if settings.contains_key("maxTokens") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.maxTokens is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (max_tokens, problems) =
                        crate::provider::parse_settings_max_tokens(settings);
                    if max_tokens.is_some() {
                        provider.max_tokens = max_tokens;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 337: `settings.stopSequences`
            // (or `settings.stop`) applies
            // (winning over v1 options);
            // Experiential Labs never takes it.
            if settings.contains_key("stopSequences") || settings.contains_key("stop") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.stopSequences is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (stop_sequences, problems) =
                        crate::provider::parse_settings_stop_sequences(settings);
                    if stop_sequences.is_some() {
                        provider.stop_sequences = stop_sequences;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 338: `settings.responseFormat`
            // applies (winning over v1
            // options); Experiential Labs
            // never takes it.
            if settings.contains_key("responseFormat") || settings.contains_key("response_format") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.responseFormat is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (response_format, response_schema, problems) =
                        crate::provider::parse_settings_response_format(settings);
                    if response_format.is_some() {
                        provider.response_format = response_format;
                        provider.response_schema = response_schema;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 338: `settings.toolChoice`
            // applies (winning over v1
            // options); Experiential Labs
            // never takes it.
            if settings.contains_key("toolChoice") || settings.contains_key("tool_choice") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.toolChoice is not applied \u{2014} Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (tool_choice, tool_choice_name, problems) =
                        crate::provider::parse_settings_tool_choice(settings);
                    if tool_choice.is_some() {
                        provider.tool_choice = tool_choice;
                        provider.tool_choice_name = tool_choice_name;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 323: `settings.encoding`
            // applies; Experiential Labs never
            // takes it.
            if settings.contains_key("encoding") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.encoding is not applied — Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (encoding, problems) = crate::provider::parse_settings_encoding(settings);
                    if encoding.is_some() {
                        provider.encoding = encoding;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 324: `settings.transport`
            // applies provider-wide (`http`
            // exactly; `websocket` carried with
            // the fallback warning); Experiential
            // Labs never takes it.
            if settings.contains_key("transport") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.transport is not applied — Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (transport, problems) = crate::provider::parse_settings_transport(settings);
                    if transport.is_some() {
                        provider.transport = transport;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            // Round 325: `settings.compaction`
            // applies provider-wide (`summary`
            // exactly; `native` carried with the
            // fallback warning); a model's own
            // type rides in its metadata and wins.
            // Experiential Labs never takes it.
            if settings.contains_key("compaction") {
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.compaction is not applied — Experiential Labs route cannot be reshaped"
                    ));
                } else {
                    let (compaction_type, problems) =
                        crate::provider::parse_settings_compaction(settings);
                    if compaction_type.is_some() {
                        provider.compaction_type = compaction_type;
                    }
                    for problem in problems {
                        warnings.push(format!("{source}: provider {id:?} {problem}"));
                    }
                }
            }
            let mut not_applied: Vec<&str> = settings
                .keys()
                .map(String::as_str)
                .filter(|key| {
                    !matches!(
                        *key,
                        "baseURL"
                            | "base_url"
                            | "baseUrl"
                            | "url"
                            | "apiKey"
                            | "api_key"
                            | "timeout"
                            | "headerTimeout"
                            | "chunkTimeout"
                            | "setCacheKey"
                            | "cache"
                            | "reasoningEffort"
                            | "textVerbosity"
                            | "serviceTier"
                            | "parallelToolCalls"
                            | "temperature"
                            | "topP"
                            | "frequencyPenalty"
                            | "presencePenalty"
                            | "topK"
                            | "minP"
                            | "seed"
                            | "maxTokens"
                            | "stopSequences"
                            | "stop"
                            | "responseFormat"
                            | "response_format"
                            | "toolChoice"
                            | "tool_choice"
                            | "encoding"
                            | "transport"
                            | "compaction"
                    )
                })
                .collect();
            not_applied.sort_unstable();
            not_applied.dedup();
            for key in not_applied.iter().take(16) {
                if key.len() <= 64
                    && key
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings.{key} is not applied here and was ignored"
                    ));
                } else {
                    warnings.push(format!(
                        "{source}: provider {id:?} settings has a key that is not applied here and was ignored"
                    ));
                }
            }
            if not_applied.len() > 16 {
                warnings.push(format!(
                    "{source}: provider {id:?} settings has more than 16 keys that are not applied here; the rest were ignored"
                ));
            }
        }
        Some(_) => warnings.push(format!(
            "{source}: provider {id:?} settings is not an object and was ignored"
        )),
    }
    // Round 311: provider `body` — JSON fields
    // merged into every chat/stream request body.
    // Sanitized here (reserved/unusable/oversized
    // fields warn by name, values never echoed)
    // and again at send, so a hand-edited native
    // config cannot reach the wire either.
    match obj.get("body") {
        None => {}
        Some(Value::Object(body)) => {
            let map: std::collections::BTreeMap<String, Value> = body
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            let (kept, refused, unusable) = crate::provider::sanitize_provider_body(&map);
            provider.body = kept;
            for key in refused {
                warnings.push(format!(
                    "{source}: provider {id:?} body.{key} is reserved or oversized and was ignored"
                ));
            }
            if unusable > 0 {
                warnings.push(format!(
                    "{source}: provider {id:?} body has {unusable} field name(s) that are not usable and were ignored"
                ));
            }
        }
        Some(_) => warnings.push(format!(
            "{source}: provider {id:?} body is not an object and was ignored"
        )),
    }
    // Round 317/318: provider-level
    // `compatibility` (the OpenAI-Chat fields)
    // from this trusted layer; other-API
    // compatibility fields warn as not applied,
    // values never echoed. Experiential Labs
    // never takes it.
    if let Some(value) = obj.get("compatibility") {
        if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            warnings.push(format!(
                "{source}: provider {id:?} compatibility is not applied — Experiential Labs route cannot be reshaped"
            ));
        } else {
            let (compatibility, problems) = crate::provider::parse_compatibility(value);
            provider.compatibility = compatibility;
            for problem in problems {
                warnings.push(format!("{source}: provider {id:?} {problem}"));
            }
        }
    }
    // Round 295: provider-level fields with no
    // counterpart here warn by name instead of being
    // silently dropped.
    for key in ["canonical", "discovery"] {
        if obj.contains_key(key) {
            warnings.push(format!(
                "{source}: provider {id:?} {key} is not applied here and was ignored"
            ));
        }
    }
    // Models: map of id → definition, or a string
    // array. Round 295: a definition's
    // `disabled: true` (v2) or `status: "deprecated"`
    // (v1, which v2 converts to disabled) removes the
    // model from selection; declared variants
    // (round 278), a usable `modelID` differing
    // from the map key (round 314; the key stays
    // selectable, the value is sent) and, round
    // 315, `name`/`limit`/`cost`/`capabilities`
    // metadata are read — no catalog values are
    // guessed for anything undeclared.
    let mut model_ids: Vec<String> = Vec::new();
    let mut disabled_ids: Vec<String> = Vec::new();
    // Whether one model definition disables its model,
    // warning by field name on wrong-typed values.
    let model_disabled = |model_id: &str, definition: &Value, warnings: &mut Vec<String>| -> bool {
        let Some(def) = definition.as_object() else {
            return false;
        };
        let mut disabled = false;
        match def.get("disabled") {
            None => {}
            Some(Value::Bool(value)) => disabled = *value,
            Some(_) => warnings.push(format!(
                "{source}: provider {id:?} model {model_id:?} disabled is not a boolean and was ignored"
            )),
        }
        match def.get("status") {
            None => {}
            Some(Value::String(status)) if status == "deprecated" => disabled = true,
            Some(Value::String(_)) => warnings.push(format!(
                "{source}: provider {id:?} model {model_id:?} status is not applied here and was ignored"
            )),
            Some(_) => warnings.push(format!(
                "{source}: provider {id:?} model {model_id:?} status is not a string and was ignored"
            )),
        }
        // Round 314: an inner `id` differing from
        // the map key is not a wire spelling and
        // warns as not applied; `modelID` is read
        // by the caller below.
        match def.get("id") {
            None => {}
            Some(Value::String(inner)) if inner.trim() == model_id => {}
            Some(Value::String(_)) => warnings.push(format!(
                "{source}: provider {id:?} model {model_id:?} id is not applied here — the map key is the selectable id (use modelID for the wire id)"
            )),
            Some(_) => warnings.push(format!(
                "{source}: provider {id:?} model {model_id:?} id is not a string and was ignored"
            )),
        }
        disabled
    };
    // Round 314: read one definition's `modelID`
    // wire id for selectable `model_id`. Usable,
    // different pairs only; anything else warns by
    // field name with the value never echoed, and
    // the selectable id itself is sent. Never for
    // Experiential Labs (exact free identity).
    let model_wire_id = |model_id: &str,
                         definition: &Value,
                         warnings: &mut Vec<String>|
     -> Option<String> {
        let value = definition.get("modelID")?;
        let Some(wire) = value.as_str().map(str::trim) else {
            warnings.push(format!(
                "{source}: provider {id:?} model {model_id:?} modelID is not a string and was ignored"
            ));
            return None;
        };
        if wire == model_id {
            return None;
        }
        if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            warnings.push(format!(
                "{source}: provider {id:?} model {model_id:?} modelID is not applied — Experiential Labs model identity cannot be remapped"
            ));
            return None;
        }
        if !crate::provider::usable_model_id(model_id) || !crate::provider::usable_model_id(wire) {
            warnings.push(format!(
                "{source}: provider {id:?} model {model_id:?} modelID is not a usable model id and was ignored"
            ));
            return None;
        }
        Some(wire.to_string())
    };
    match obj.get("models") {
        Some(Value::Object(models)) => {
            for (model_id, definition) in models {
                if model_disabled(model_id, definition, warnings) {
                    disabled_ids.push(model_id.clone());
                    continue;
                }
                model_ids.push(model_id.clone());
                // Round 278: declared variants from this
                // trusted layer (allowlisted overlays
                // only; warnings name fields, never
                // values). Project layers never reach
                // here — project provider keys warn and
                // are ignored above.
                let variants = crate::variants::parse_model_variants(
                    definition, source, id, model_id, warnings,
                );
                if !variants.is_empty() {
                    provider.model_variants.insert(model_id.clone(), variants);
                }
                // Round 312: per-model `headers` /
                // `body` from this trusted layer,
                // sanitized like the provider values
                // (warnings name model + field,
                // values never echoed). Project
                // layers never reach here.
                let mut request = crate::provider::ModelRequestConfig::default();
                parse_headers_ctx(
                    definition.get("headers"),
                    id,
                    Some(model_id),
                    source,
                    warnings,
                    &mut request.headers,
                );
                match definition.get("body") {
                    None => {}
                    Some(Value::Object(body)) => {
                        let map: BTreeMap<String, Value> = body
                            .iter()
                            .map(|(key, value)| (key.clone(), value.clone()))
                            .collect();
                        let (kept, refused, unusable) =
                            crate::provider::sanitize_provider_body(&map);
                        request.body = kept;
                        for key in refused {
                            warnings.push(format!(
                                "{source}: provider {id:?} model {model_id:?} body.{key} is reserved or oversized and was ignored"
                            ));
                        }
                        if unusable > 0 {
                            warnings.push(format!(
                                "{source}: provider {id:?} model {model_id:?} body has {unusable} field name(s) that are not usable and were ignored"
                            ));
                        }
                    }
                    Some(_) => warnings.push(format!(
                        "{source}: provider {id:?} model {model_id:?} body is not an object and was ignored"
                    )),
                }
                if !request.is_empty() {
                    provider.model_request.insert(model_id.clone(), request);
                }
                if let Some(wire) = model_wire_id(model_id, definition, warnings) {
                    provider.model_wire_ids.insert(model_id.clone(), wire);
                }
                // Round 315: name/limit/cost/
                // capabilities metadata from this
                // trusted layer. Experiential Labs
                // never takes metadata — its standing
                // free identity is named instead.
                if id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    if [
                        "name",
                        "limit",
                        "cost",
                        "capabilities",
                        "modalities",
                        "compatibility",
                        "settings",
                        "options",
                        // Round 327: family/type/
                        // releaseDate are metadata
                        // too — never Experiential.
                        "family",
                        "type",
                        "releaseDate",
                    ]
                    .iter()
                    .any(|key| definition.get(key).is_some())
                    {
                        warnings.push(format!(
                            "{source}: provider {id:?} model {model_id:?} metadata is not applied — Experiential Labs identity, limits and free pricing cannot be rewritten"
                        ));
                    }
                } else {
                    let metadata = crate::provider::parse_model_metadata(
                        definition, source, id, model_id, warnings,
                    );
                    if !metadata.is_empty() {
                        provider.model_metadata.insert(model_id.clone(), metadata);
                    }
                }
            }
        }
        Some(Value::Array(models)) => {
            for model in models {
                match model.as_str().or_else(|| {
                    model
                        .get("id")
                        .or_else(|| model.get("modelID"))
                        .and_then(Value::as_str)
                }) {
                    Some(model_id) => {
                        if model_disabled(model_id, model, warnings) {
                            disabled_ids.push(model_id.to_string());
                        } else {
                            if let Some(wire) =
                                model_wire_id(model_id, model, warnings)
                            {
                                provider
                                    .model_wire_ids
                                    .insert(model_id.to_string(), wire);
                            }
                            if id != crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                                let metadata = crate::provider::parse_model_metadata(
                                    model, source, id, model_id, warnings,
                                );
                                if !metadata.is_empty() {
                                    provider
                                        .model_metadata
                                        .insert(model_id.to_string(), metadata);
                                }
                            }
                            model_ids.push(model_id.to_string());
                        }
                    }
                    None => warnings.push(format!(
                        "{source}: provider {id:?} has a model entry that is not a string or id object; it was skipped"
                    )),
                }
            }
        }
        Some(_) => warnings.push(format!(
            "{source}: provider {id:?} models is not an object or array and was ignored"
        )),
        None => {}
    }
    let usable_model_id = |model: &str| {
        !model.trim().is_empty()
            && model.chars().count() <= 256
            && !model.chars().any(|c| c.is_whitespace() || c.is_control())
    };
    model_ids.sort();
    model_ids.dedup();
    disabled_ids.sort();
    disabled_ids.dedup();
    let mut skipped_model = false;
    provider.disabled_models = disabled_ids
        .into_iter()
        .filter(|model| {
            let ok = usable_model_id(model);
            if !ok {
                skipped_model = true;
            }
            ok
        })
        .take(MAX_MODELS_PER_PROVIDER)
        .collect();
    provider.models = model_ids
        .into_iter()
        .filter(|model| {
            let ok = usable_model_id(model);
            if !ok {
                skipped_model = true;
            }
            ok && !provider.disabled_models.contains(model)
        })
        .take(MAX_MODELS_PER_PROVIDER)
        .collect();
    if skipped_model {
        warnings.push(format!(
            "{source}: provider {id:?} has a model id that is not usable; it was skipped"
        ));
    }
    // Round 295: `package` is the native V2 spelling
    // of v1 `npm` (a valid V2 value wins). A package
    // that is not OpenAI chat-compatible (a Responses
    // package included — this client sends chat
    // completions) with no endpoint of its own cannot
    // be spoken to here and is skipped; with an
    // endpoint or a built-in preset it is kept as a
    // proxy override and the dialect deviation is
    // named. The package value is never echoed.
    let package = match obj.get("package") {
        None => obj.get("npm").and_then(Value::as_str),
        Some(Value::String(package)) if !package.trim().is_empty() => Some(package.trim()),
        Some(_) => {
            warnings.push(format!(
                "{source}: provider {id:?} package is not a usable string and was ignored"
            ));
            obj.get("npm").and_then(Value::as_str)
        }
    };
    if let Some(package) = package {
        let lower = package.to_ascii_lowercase();
        let chat_compatible = lower.contains("openai") && !lower.contains("responses");
        if !chat_compatible {
            if provider.base_url.is_none() && crate::provider::preset_by_id(id).is_none() {
                warnings.push(format!(
                    "{source}: provider {id:?} uses a non-OpenAI-compatible package \
                     and sets no baseURL, so it was skipped — this client speaks \
                     the OpenAI chat dialect; set settings.baseURL to a compatible \
                     endpoint to use it"
                ));
                return None;
            }
            warnings.push(format!(
                "{source}: provider {id:?} package dialect is not applied here — the OpenAI chat dialect is used against its baseURL"
            ));
        }
    }
    // `{env:…}` in the base URL resolves now (the URL
    // is not a secret once resolved, and endpoint
    // safety checks run on the result at use time).
    if let Some(base_url) = provider.base_url.take() {
        match substitute_env_refs(&base_url, env) {
            Ok(resolved) => provider.base_url = Some(resolved),
            Err(problem) => warnings.push(format!(
                "{source}: provider {id:?} baseURL was ignored: {problem}"
            )),
        }
    }
    // An apiKey that is exactly `{env:NAME}` is an
    // env reference; an embedded reference resolves
    // now and a failure drops the key with a warning
    // (never the value).
    if let Some(key) = provider.api_key.take() {
        if let Some(name) = parse_env_ref(&key) {
            if provider.api_key_env.is_none() {
                provider.api_key_env = Some(name);
            }
        } else if key.contains("{env:") || key.contains("{file:") {
            match substitute_env_refs(&key, env) {
                Ok(resolved) => provider.api_key = Some(resolved),
                Err(problem) => warnings.push(format!(
                    "{source}: provider {id:?} apiKey was ignored: {problem}"
                )),
            }
        } else {
            provider.api_key = Some(key);
        }
    }
    if let Some(name) = provider.api_key_env.take() {
        if crate::provider::valid_api_key_env_name(&name) {
            provider.api_key_env = Some(name);
        } else {
            warnings.push(format!(
                "{source}: provider {id:?} apiKeyEnv does not name a usable \
                 environment variable and was ignored"
            ));
        }
    }
    Some(provider)
}

fn merge_provider(base: &mut ProviderConfig, overlay: ProviderConfig) {
    if overlay.name.is_some() {
        base.name = overlay.name;
    }
    if overlay.base_url.is_some() {
        base.base_url = overlay.base_url;
    }
    // A literal key in a higher layer replaces an
    // inherited env reference, and vice versa — the
    // two must not fight.
    let has_key = overlay.api_key.is_some();
    let has_env = overlay.api_key_env.is_some() || !overlay.api_key_env_fallbacks.is_empty();
    if has_key {
        base.api_key = overlay.api_key;
        if !has_env {
            base.api_key_env = None;
            base.api_key_env_fallbacks.clear();
        }
    }
    if has_env {
        // Round 299: the chain replaces as a unit —
        // a higher layer's env list never inherits
        // a lower layer's fallbacks.
        base.api_key_env = overlay.api_key_env;
        base.api_key_env_fallbacks = overlay.api_key_env_fallbacks;
        if !has_key {
            base.api_key = None;
        }
    }
    if !overlay.models.is_empty() {
        base.models = overlay.models;
    }
    // Round 295: a model disable in any trusted layer
    // sticks (union), removing the model and its
    // declared variants from the merged entry.
    for model in overlay.disabled_models {
        if !base.disabled_models.contains(&model) {
            base.disabled_models.push(model);
        }
    }
    base.disabled_models.sort();
    base.disabled_models.dedup();
    if !base.disabled_models.is_empty() {
        base.models
            .retain(|model| !base.disabled_models.contains(model));
        base.model_variants
            .retain(|model, _| !base.disabled_models.contains(model));
        base.model_request
            .retain(|model, _| !base.disabled_models.contains(model));
        base.model_wire_ids
            .retain(|model, _| !base.disabled_models.contains(model));
        base.model_metadata
            .retain(|model, _| !base.disabled_models.contains(model));
    }
    for (name, value) in overlay.headers {
        base.headers.insert(name, value);
    }
    // Round 309: timeouts replace field-for-field
    // — a higher trusted layer setting only
    // `chunkTimeout` keeps the lower layer's
    // `timeout`/`headerTimeout`.
    if overlay.timeouts.timeout.is_some() {
        base.timeouts.timeout = overlay.timeouts.timeout;
    }
    if overlay.timeouts.header_timeout.is_some() {
        base.timeouts.header_timeout = overlay.timeouts.header_timeout;
    }
    if overlay.timeouts.chunk_timeout.is_some() {
        base.timeouts.chunk_timeout = overlay.timeouts.chunk_timeout;
    }
    // Round 310: a higher trusted layer setting
    // setCacheKey (either way) replaces it; a layer
    // that does not mention it keeps the lower one.
    if overlay.set_cache_key.is_some() {
        base.set_cache_key = overlay.set_cache_key;
    }
    // Round 311: `body` merges field-for-field
    // like headers — a higher trusted layer
    // replaces the fields it names and keeps the
    // rest. (A field cannot be removed by a
    // higher layer; absent keeps the lower value,
    // as with headers.)
    for (key, value) in overlay.body {
        base.body.insert(key, value);
    }
    // Round 312: per-model overrides merge
    // field-for-field per model, like provider
    // headers/body (a higher layer cannot remove
    // a lower layer's field).
    for (model, request) in overlay.model_request {
        if base.disabled_models.contains(&model) {
            continue;
        }
        let entry = base.model_request.entry(model).or_default();
        for (name, value) in request.headers {
            entry.headers.insert(name, value);
        }
        for (key, value) in request.body {
            entry.body.insert(key, value);
        }
        if request.cache_ttl.is_some() {
            entry.cache_ttl = request.cache_ttl;
        }
        if request.encoding.is_some() {
            entry.encoding = request.encoding;
        }
        if request.service_tier.is_some() {
            entry.service_tier = request.service_tier;
        }
    }
    // Round 314: aliases merge per selectable id
    // — a higher trusted layer replaces the wire
    // id it names and keeps the rest; omission
    // cannot remove a lower layer's alias, and a
    // disable on either side drops it (above).
    for (alias, wire) in overlay.model_wire_ids {
        if base.disabled_models.contains(&alias) {
            continue;
        }
        base.model_wire_ids.insert(alias, wire);
    }
    // Round 315: metadata merges field-for-field
    // per model — a higher trusted layer replaces
    // the fields it names and keeps the rest;
    // omission cannot remove a lower layer's
    // field, and a disable on either side drops
    // the entry (above).
    for (model, metadata) in overlay.model_metadata {
        if base.disabled_models.contains(&model) {
            continue;
        }
        base.model_metadata
            .entry(model)
            .or_default()
            .overlay(&metadata);
    }
    // Round 317: provider compatibility merges
    // field-for-field — a higher trusted layer
    // replaces the fields it names and keeps
    // the rest; omission cannot remove a field.
    base.compatibility.overlay(&overlay.compatibility);
    // Round 319: a higher trusted layer setting
    // a cache ttl replaces it; omission keeps
    // the lower layer's.
    if overlay.cache_ttl.is_some() {
        base.cache_ttl = overlay.cache_ttl;
    }
    // Round 320: same for reasoning effort.
    if overlay.reasoning_effort.is_some() {
        base.reasoning_effort = overlay.reasoning_effort;
    }
    // Round 321: same for text verbosity.
    if overlay.text_verbosity.is_some() {
        base.text_verbosity = overlay.text_verbosity;
    }
    // Round 329: same for service tier.
    if overlay.service_tier.is_some() {
        base.service_tier = overlay.service_tier;
    }
    // Round 330: same for parallel tool calls.
    if overlay.parallel_tool_calls.is_some() {
        base.parallel_tool_calls = overlay.parallel_tool_calls;
    }
    // Round 331: same for temperature.
    if overlay.temperature.is_some() {
        base.temperature = overlay.temperature;
    }
    // Round 332: same for top-p.
    if overlay.top_p.is_some() {
        base.top_p = overlay.top_p;
    }
    // Round 333: same for the penalties.
    if overlay.frequency_penalty.is_some() {
        base.frequency_penalty = overlay.frequency_penalty;
    }
    if overlay.presence_penalty.is_some() {
        base.presence_penalty = overlay.presence_penalty;
    }
    // Round 334: same for top-k / min-p.
    if overlay.top_k.is_some() {
        base.top_k = overlay.top_k;
    }
    if overlay.min_p.is_some() {
        base.min_p = overlay.min_p;
    }
    // Round 335: same for seed.
    if overlay.seed.is_some() {
        base.seed = overlay.seed;
    }
    // Round 336: same for max-tokens.
    if overlay.max_tokens.is_some() {
        base.max_tokens = overlay.max_tokens;
    }
    // Round 337: same for stop sequences.
    if overlay.stop_sequences.is_some() {
        base.stop_sequences = overlay.stop_sequences.clone();
    }
    // Round 338: same for response format /
    // tool choice.
    if overlay.response_format.is_some() {
        base.response_format = overlay.response_format;
        base.response_schema = overlay.response_schema.clone();
    }
    if overlay.tool_choice.is_some() {
        base.tool_choice = overlay.tool_choice;
        base.tool_choice_name = overlay.tool_choice_name;
    }
    // Round 323: same for encoding.
    if overlay.encoding.is_some() {
        base.encoding = overlay.encoding;
    }
    // Round 324: same for transport.
    if overlay.transport.is_some() {
        base.transport = overlay.transport;
    }
    // Round 325: same for compaction type.
    if overlay.compaction_type.is_some() {
        base.compaction_type = overlay.compaction_type;
    }
    if overlay.cache_warming.is_some() {
        base.cache_warming = overlay.cache_warming;
    }
    // Round 278: variant definitions merge per
    // model/variant — a higher layer replaces the
    // same-named variant's sampling overlay (or
    // disables it) without dropping the rest.
    // Round 313: its `body`/`headers` merge
    // field-for-field like provider/model values
    // (a higher trusted layer replaces the fields
    // it names, keeps the rest, and cannot remove
    // a lower layer's field); a disable on either
    // side replaces the variant whole, so a
    // disabled variant's fields never resurrect.
    for (model, variants) in overlay.model_variants {
        if base.disabled_models.contains(&model) {
            continue;
        }
        let entry = base.model_variants.entry(model).or_default();
        for mut variant in variants {
            match entry.iter_mut().find(|v| v.name == variant.name) {
                Some(existing) => {
                    if !existing.disabled && !variant.disabled {
                        for (name, value) in existing.headers.clone() {
                            variant.headers.entry(name).or_insert(value);
                        }
                        for (key, value) in existing.body.clone() {
                            variant.body.entry(key).or_insert(value);
                        }
                        if variant.cache_ttl.is_none() {
                            variant.cache_ttl = existing.cache_ttl.clone();
                        }
                        if variant.encoding.is_none() {
                            variant.encoding = existing.encoding.clone();
                        }
                        if variant.service_tier.is_none() {
                            variant.service_tier = existing.service_tier.clone();
                        }
                    }
                    *existing = variant;
                }
                None => entry.push(variant),
            }
        }
        entry.sort_by(|a, b| a.name.cmp(&b.name));
    }
}

/// Substitute `{env:…}` in one MCP string value; a
/// failure records the entry's load problem (listed,
/// never connected) naming the field and variable,
/// and yields an empty value.
fn substitute_mcp_value(
    problem: &mut Option<String>,
    field: &str,
    raw: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> String {
    match substitute_env_refs(raw, env) {
        Ok(resolved) => resolved,
        Err(message) => {
            if problem.is_none() {
                *problem = Some(format!("{field}: {message}"));
            }
            String::new()
        }
    }
}

fn parse_mcp_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    source_kind: InstalledSource,
    env: &dyn Fn(&str) -> Option<String>,
    warnings: &mut Vec<String>,
) -> Vec<InstalledMcpServer> {
    let mcp_map = root
        .get("mcp")
        .and_then(Value::as_object)
        .map(|mcp| match mcp.get("servers").and_then(Value::as_object) {
            Some(servers)
                if !mcp.contains_key("type")
                    && !mcp.contains_key("command")
                    && !mcp.contains_key("url") =>
            {
                servers
            }
            _ => mcp,
        })
        .or_else(|| root.get("mcpServers").and_then(Value::as_object));
    let Some(servers) = mcp_map else {
        if root.contains_key("mcp") || root.contains_key("mcpServers") {
            warnings.push(format!("{source}: mcp is not an object and was ignored"));
        }
        return Vec::new();
    };
    let mut out = Vec::new();
    for (id, value) in servers {
        // Round 260: `mcp.timeout` is the global
        // default object, not a server named
        // "timeout" (unless it carries a
        // type/command/url, when it is one). In
        // the v2 shape it sits beside `servers`
        // and never reaches this map.
        if id == "timeout"
            && value.is_object()
            && value.get("type").is_none()
            && value.get("command").is_none()
            && value.get("url").is_none()
        {
            continue;
        }
        if out.len() >= MAX_MCP_PER_LAYER {
            warnings.push(format!(
                "{source}: more than {MAX_MCP_PER_LAYER} MCP servers; the rest were ignored"
            ));
            break;
        }
        if !valid_provider_id(id) {
            warnings.push(format!(
                "{source}: an MCP server id is not usable and that server was skipped"
            ));
            continue;
        }
        let mut server = parse_installed_entry(id, value);
        server.source = source_kind;
        server.also_trusted = true;
        // `{env:…}` substitution (OpenCode spelling)
        // for the fields a connect actually uses.
        // Values are never echoed; a failure is a load
        // problem, so the server lists but never
        // connects half-configured.
        if let Some(url) = server.url.take() {
            let resolved = substitute_mcp_value(&mut server.load_problem, "url", &url, env);
            server.url = (!resolved.is_empty()).then_some(resolved);
        }
        if let Some(command) = server.command.take() {
            let resolved = substitute_mcp_value(&mut server.load_problem, "command", &command, env);
            server.command = (!resolved.is_empty()).then_some(resolved);
        }
        for arg in &mut server.args {
            *arg = substitute_mcp_value(&mut server.load_problem, "args", arg, env);
        }
        for (_, value) in &mut server.env {
            *value = substitute_mcp_value(&mut server.load_problem, "env", value, env);
        }
        for (_, value) in &mut server.headers {
            *value = substitute_mcp_value(&mut server.load_problem, "headers", value, env);
        }
        // Round 261: a local `cwd` may carry an
        // `{env:…}` reference like the other
        // connect fields.
        if let Some(cwd) = server.cwd.take() {
            let resolved = substitute_mcp_value(&mut server.load_problem, "cwd", &cwd, env);
            server.cwd = (!resolved.is_empty()).then_some(resolved);
        }
        // Round 255: declared OAuth identifiers get
        // the same substitution (a pre-registered
        // clientId may be `{env:…}`); a failure is a
        // load problem, values never echoed. Round
        // 262: the sign-in fields substitute too —
        // `client_secret: "{env:NAME}"` (OpenCode's
        // recommended spelling) resolves in memory
        // only and is never written anywhere;
        // `client_secret_env` is a name and is not
        // substituted.
        if let Some(oauth) = &mut server.oauth {
            for (label, field) in [
                ("oauth.client_id", &mut oauth.client_id),
                ("oauth.issuer", &mut oauth.issuer),
                ("oauth.resource", &mut oauth.resource),
                ("oauth.redirect_uri", &mut oauth.redirect_uri),
                (
                    "oauth.auth_server_metadata_url",
                    &mut oauth.auth_server_metadata_url,
                ),
                ("oauth.client_secret", &mut oauth.client_secret),
            ] {
                if let Some(value) = field.take() {
                    let resolved =
                        substitute_mcp_value(&mut server.load_problem, label, &value, env);
                    *field = (!resolved.is_empty()).then_some(resolved);
                }
            }
            for scope in &mut oauth.scopes {
                *scope = substitute_mcp_value(&mut server.load_problem, "oauth.scopes", scope, env);
            }
        }
        if (server.args.len() > 64 || server.env.len() > 64 || server.headers.len() > 32)
            && server.load_problem.is_none()
        {
            server.load_problem = Some("entry has too many args/env/headers".to_string());
        }
        out.push(server);
    }
    out
}

fn load_layer(
    path: &Path,
    source: &str,
    source_kind: InstalledSource,
    env: &dyn Fn(&str) -> Option<String>,
    warnings: &mut Vec<String>,
) -> Layer {
    let mut layer = Layer {
        providers: Vec::new(),
        default_model: None,
        small_model: None,
        mcp: Vec::new(),
        disabled_providers: Vec::new(),
        enabled_providers: None,
        permission: Vec::new(),
        permission_label: String::new(),
        default_agent: None,
        instructions: Vec::new(),
        skills: Vec::new(),
        compaction: CompactionSettings::default(),
        snapshots: SnapshotSettings::default(),
        tool_output: ToolOutputSettings::default(),
        shell: ShellSettings::default(),
        tools: Vec::new(),
        watcher: Vec::new(),
        update: UpdateSettings::default(),
        share: ShareSettings::default(),
        policies: Vec::new(),
        mcp_timeouts: McpTimeoutSettings::default(),
        lsp: LspSettings::default(),
        worktree: WorktreeSettings::default(),
        subagent_depth: None,
        attachment: ImageAttachmentSettings::default(),
        warming: None,
        websearch: None,
    };
    let Some(root) = load_root(path, warnings) else {
        return layer;
    };
    // Providers: v1 `"provider"` map, then v2
    // `"providers"` map/array overlaying per id.
    let mut by_id: BTreeMap<String, ProviderConfig> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let add = |provider: ProviderConfig,
               by_id: &mut BTreeMap<String, ProviderConfig>,
               order: &mut Vec<String>| {
        match by_id.get_mut(&provider.id) {
            Some(existing) => merge_provider(existing, provider),
            None => {
                order.push(provider.id.clone());
                by_id.insert(provider.id.clone(), provider);
            }
        }
    };
    for key in ["provider", "providers"] {
        match root.get(key) {
            Some(Value::Object(map)) => {
                for (id, value) in map {
                    if by_id.len() >= MAX_PROVIDERS_PER_LAYER && !by_id.contains_key(id) {
                        warnings.push(format!(
                            "{source}: more than {MAX_PROVIDERS_PER_LAYER} providers; the rest were ignored"
                        ));
                        break;
                    }
                    if let Some(provider) = parse_provider_entry(id, value, source, env, warnings) {
                        add(provider, &mut by_id, &mut order);
                    }
                }
            }
            Some(Value::Array(entries)) if key == "providers" => {
                for entry in entries {
                    let Some(id) = entry.get("id").and_then(Value::as_str) else {
                        warnings.push(format!(
                            "{source}: a providers[] entry has no string id and was skipped"
                        ));
                        continue;
                    };
                    if let Some(provider) = parse_provider_entry(id, entry, source, env, warnings) {
                        add(provider, &mut by_id, &mut order);
                    }
                }
            }
            Some(_) => warnings.push(format!("{source}: {key} is not an object and was ignored")),
            None => {}
        }
    }
    layer.providers = order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect();
    // Round 341: root `model` / `small_model`
    // (and the native `default_model` alias)
    // accept the expanded selector object
    // `{providerID, model, variant}` beside the
    // string form; the root retains only
    // provider + model, so a variant is named
    // not applied. Trusted layers only, as
    // before — a project value stays ignored
    // whole by the project-tightening path.
    for (key, slot) in [
        ("model", &mut layer.default_model),
        ("small_model", &mut layer.small_model),
    ] {
        if let Some(value) = root.get(key) {
            let (selector, problems) = crate::small_model::parse_model_selector(value);
            for problem in problems {
                warnings.push(format!("{source}: {key} {problem}"));
            }
            match selector {
                Some(selector) if crate::small_model::valid_small_model(&selector.reference) => {
                    if selector.variant.is_some() {
                        warnings.push(format!(
                            "{source}: {key} variant is not applied \u{2014} the root model retains only provider and model"
                        ));
                    }
                    *slot = Some(selector.reference);
                }
                Some(_) => warnings.push(format!(
                    "{source}: {key} is not in \"<provider>/<model>\" form and was ignored"
                )),
                None => {}
            }
        }
    }
    if layer.default_model.is_none() {
        if let Some(value) = root.get("default_model") {
            let (selector, problems) = crate::small_model::parse_model_selector(value);
            for problem in problems {
                warnings.push(format!("{source}: default_model {problem}"));
            }
            match selector {
                Some(selector) if crate::small_model::valid_small_model(&selector.reference) => {
                    if selector.variant.is_some() {
                        warnings.push(format!(
                            "{source}: default_model variant is not applied \u{2014} the root model retains only provider and model"
                        ));
                    }
                    layer.default_model = Some(selector.reference);
                }
                Some(_) => warnings.push(format!(
                    "{source}: default_model is not in \"<provider>/<model>\" form and was ignored"
                )),
                None => {}
            }
        }
    }
    layer.mcp = parse_mcp_layer(&root, source, source_kind, env, warnings);
    layer.disabled_providers =
        parse_provider_list(&root, "disabled_providers", source, warnings).unwrap_or_default();
    layer.enabled_providers = parse_provider_list(&root, "enabled_providers", source, warnings);
    (layer.permission, layer.permission_label) = parse_permission_layer(&root, source, warnings);
    layer.default_agent = parse_default_agent(&root, source, warnings);
    layer.instructions = parse_instructions_layer(&root, source, true, warnings);
    layer.skills = parse_skills_layer(&root, source, true, warnings);
    layer.compaction = parse_compaction_layer(&root, source, warnings);
    layer.snapshots = parse_snapshots_layer(&root, source, warnings);
    layer.tool_output = parse_tool_output_layer(&root, source, warnings);
    layer.shell = parse_shell_layer(&root, source, warnings);
    layer.tools = parse_tools_layer(&root, source, true, warnings);
    layer.watcher = parse_watcher_layer(&root, source, warnings);
    layer.update = parse_update_layer(&root, source, warnings);
    layer.share = crate::share::parse_share_value(root.get("share"), source, warnings);
    layer.policies = parse_policies_layer(&root, source, warnings);
    layer.mcp_timeouts = parse_mcp_timeouts_root(&root, source, warnings);
    layer.lsp = parse_lsp_layer(&root, source, true, env, warnings);
    layer.worktree = parse_worktree_value(&root, source, warnings);
    layer.subagent_depth = parse_subagent_depth_layer(&root, source, warnings);
    layer.attachment = parse_attachment_value(&root, source, warnings);
    layer.warming = parse_warming_layer(&root, source, warnings);
    layer.websearch = parse_websearch_layer(&root, source, warnings);
    layer
}

/// Round 326: parse one trusted layer's
/// top-level `warming`. An unusable value
/// warns by field name and overrides nothing
/// (the lower layer stands, as OpenCode falls
/// back); an enabled value warns as not
/// applied \u{2014} billed warming requests are
/// parked, so none is sent. The prompt text
/// is never stored or echoed.
fn parse_warming_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> Option<crate::provider::CacheWarming> {
    let value = root.get("warming")?;
    let (warming, problems) = crate::provider::parse_warming_value(value, "warming", true);
    for problem in problems {
        warnings.push(format!("{source}: {problem}"));
    }
    warming
}

/// Parse one trusted layer's `websearch` (round
/// 342). Validation is
/// [`crate::web::parse_websearch_value`]; warnings
/// name keys/providers only, never values.
fn parse_websearch_layer(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> Option<WebSearchSettings> {
    let value = root.get("websearch")?;
    let mut local = Vec::new();
    let settings = crate::web::parse_websearch_value(value, source, &mut local);
    for warning in local {
        warnings.push(format!("{source}: {warning}"));
    }
    settings
}

/// Warn (once per file) when a project config names
/// providers/MCP/model: those keys are ignored here
/// by design, and silence would look like the setup
/// was honoured. The trusted files themselves are
/// exempt (a project that *is* the global/custom
/// config is already a trusted layer).
/// Project provider/mcp/model keys warn + ignore;
/// project `disabled_providers`/`enabled_providers`
/// (round 227) are returned to tighten the
/// effective lists — restricting which providers
/// may run cannot redirect content, so a checkout
/// may do that much and no more. Round 228:
/// project `permission` entries are returned as
/// tighten-only overlay layers for the same
/// reason — a checkout may deny/ask more, never
/// auto-allow.
/// What a project config may contribute: tighten-
/// only provider lists (227), permission layers
/// (228) and a `default_agent` candidate (229,
/// first project file wins, applied only when no
/// trusted/user layer set one).
struct ProjectTightening {
    disabled: Vec<String>,
    enabled: Option<Vec<String>>,
    permission: Vec<(String, Vec<Rule>)>,
    default_agent: Option<(String, String)>,
    /// Round 232: project `instructions` entries
    /// (`.opencode` file first, then root file),
    /// confined to relative project paths.
    instructions: Vec<ConfiguredInstructionEntry>,
    /// Round 265: project `skills` entries
    /// (`.opencode` file first, then root file),
    /// confined to relative project paths.
    skills: Vec<ConfiguredSkillEntry>,
    /// Round 235: project `tool_output` layers
    /// (`.opencode` file first, then root),
    /// applied tighten-only over the trusted
    /// result.
    tool_output: Vec<(String, ToolOutputSettings)>,
    /// Round 237: project `tools` entries
    /// (`.opencode` file first, then root),
    /// disable-only — `true` entries warn and
    /// drop in `parse_tools_layer`.
    tools: Vec<GlobalToolEntry>,
    /// Round 238: project `watcher.ignore`
    /// entries (`.opencode` file first, then
    /// root) — unioned, tighten-only.
    watcher: Vec<crate::tools::WatcherEntry>,
    /// Round 240: project policy statements
    /// (`.opencode` file first, then root) —
    /// lowest authority in evaluation order.
    policies: Vec<PolicyStatement>,
    /// Round 279: project `lsp` layers
    /// (`.opencode` file first, then root),
    /// tighten-only — enable/command/env/
    /// initialization already dropped with
    /// warnings in `parse_lsp_value`.
    lsp: Vec<LspSettings>,
    /// Round 290: project `subagent_depth`
    /// values (`.opencode` file first, then
    /// root), applied tighten-only (lower
    /// only) over the trusted result.
    subagent_depth: Vec<(String, u64)>,
    /// Round 291: project `attachment.image`
    /// layers, applied tighten-only.
    attachment: Vec<(String, ImageAttachmentSettings)>,
    /// Round 326: a project `warming: false`
    /// disables warming for this tree
    /// (tighten-only); enabling warns and is
    /// ignored \u{2014} a checkout must not trigger
    /// billed requests.
    warming_disabled: bool,
    /// Round 342: a project `websearch: false`
    /// disables web search for this tree
    /// (tighten-only, with its source); a project
    /// provider choice warns and is ignored.
    websearch_disabled: Option<String>,
    /// Round 370: project `share` layers, applied
    /// tighten-only (disabled sticks, manual
    /// tightens auto, auto never loosens).
    share: Vec<ShareSettings>,
}

fn warn_project_keys(
    project_root: &Path,
    trusted_files: &[PathBuf],
    warnings: &mut Vec<String>,
) -> ProjectTightening {
    let mut disabled: Vec<String> = Vec::new();
    let mut enabled: Option<Vec<String>> = None;
    let mut permission: Vec<(String, Vec<Rule>)> = Vec::new();
    // Round 302: `default_agent` candidates with
    // their chain depth, so the nearest directory
    // wins after the farthest-first walk below.
    let mut default_agent_candidates: Vec<(usize, String, String)> = Vec::new();
    let mut instructions: Vec<ConfiguredInstructionEntry> = Vec::new();
    let mut skills: Vec<ConfiguredSkillEntry> = Vec::new();
    let mut tool_output: Vec<(String, ToolOutputSettings)> = Vec::new();
    let mut tools: Vec<GlobalToolEntry> = Vec::new();
    let mut watcher: Vec<crate::tools::WatcherEntry> = Vec::new();
    let mut policies: Vec<PolicyStatement> = Vec::new();
    let mut lsp: Vec<LspSettings> = Vec::new();
    let mut subagent_depth: Vec<(String, u64)> = Vec::new();
    let mut attachment: Vec<(String, ImageAttachmentSettings)> = Vec::new();
    let mut warming_disabled = false;
    let mut websearch_disabled: Option<String> = None;
    let mut share: Vec<ShareSettings> = Vec::new();
    let trusted_canonical: Vec<PathBuf> = trusted_files
        .iter()
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .collect();
    // Round 302: walk the git-bounded ancestor
    // chain farthest-first (accumulating keys
    // layer nearer over farther; restrictions
    // stick regardless of order). Within one
    // directory the `.opencode` file applies
    // before the direct file, as at the root
    // before this round. Every file is a project
    // layer: tighten-only, trusted-only keys
    // warn + ignore, sources named by distance.
    let chain = crate::paths::project_chain_dirs(project_root);
    let boundary = chain
        .last()
        .cloned()
        .unwrap_or_else(|| project_root.to_path_buf());
    for (depth, dir) in chain.iter().enumerate().rev() {
        for in_opencode_dir in [true, false] {
            let source = crate::paths::project_config_source(depth, in_opencode_dir);
            let config_dir = if in_opencode_dir {
                dir.join(".opencode")
            } else {
                dir.clone()
            };
            let Some(path) = opencode_config_in(&config_dir) else {
                continue;
            };
            if depth > 0 && !crate::paths::canonical_within(&path, &boundary) {
                warnings.push(format!(
                    "{source}: skipped — ancestor config resolves outside the \
                 checkout (symlink); not loaded"
                ));
                continue;
            }
            if let Ok(canonical) = std::fs::canonicalize(&path) {
                if trusted_canonical.contains(&canonical) {
                    continue;
                }
            }
            // Read-only key check; a symlinked or broken
            // project file contributes nothing and the
            // other discoveries already name those.
            let mut scratch = Vec::new();
            let Some(root) = load_root(&path, &mut scratch) else {
                continue;
            };
            if root.contains_key("snapshots") || root.contains_key("snapshot") {
                warnings.push(format!(
                    "{source}: snapshots in project config is ignored — only \
                 user/global config may switch off undo snapshot capture \
                 (a checkout must not remove the undo safety net); run \
                 `boc import` yourself if you trust this project config"
                ));
            }
            if root.contains_key("shell") {
                warnings.push(format!(
                    "{source}: shell in project config is ignored — only \
                 user/global config may choose the shell (a shell value \
                 is a command to spawn, and a checkout must not choose \
                 it); run `boc import` yourself if you trust this \
                 project config"
                ));
            }
            if root.contains_key("worktree") {
                warnings.push(format!(
                    "{source}: worktree in project config is ignored — only \
                 user/global config may set worktree.directory (a checkout \
                 must not choose where on disk another checkout is \
                 written); run `boc import` yourself if you trust this \
                 project config"
                ));
            }
            if root.contains_key("update") || root.contains_key("autoupdate") {
                warnings.push(format!(
                    "{source}: update in project config is ignored — only \
                 user/global config may set the update mode (OpenCode \
                 ignores project-level update too, and a checkout must \
                 not switch off update checks); run `boc import` yourself \
                 if you trust this project config"
                ));
            }
            if root.contains_key("mcp_timeout")
                || root
                    .get("experimental")
                    .and_then(Value::as_object)
                    .is_some_and(|exp| exp.contains_key("mcp_timeout"))
            {
                warnings.push(format!(
                    "{source}: mcp timeout defaults in project config are ignored — only \
                 user/global config may set MCP timeouts (a checkout must not stall \
                 or starve the user's MCP servers); run `boc import` yourself if \
                 you trust this project config"
                ));
            }
            if root.contains_key("compaction") {
                warnings.push(format!(
                    "{source}: compaction in project config is ignored — only \
                 user/global config may decide when history is summarized \
                 or tool outputs are pruned; run `boc import` yourself \
                 if you trust this project config"
                ));
            }
            let present: Vec<&str> = ["provider", "providers", "mcp", "mcpServers", "model"]
                .into_iter()
                .filter(|key| root.contains_key(*key))
                .collect();
            if !present.is_empty() {
                warnings.push(format!(
                    "{source}: {} in project config {} ignored — only \
                 user/global config may choose providers, MCP servers or the \
                 default model (a checkout must not redirect conversation \
                 content or add a server command); run `boc import` yourself \
                 if you trust this project config",
                    present.join("/"),
                    if present.len() == 1 { "is" } else { "are" }
                ));
            }
            if let Some(list) = parse_provider_list(&root, "disabled_providers", &source, warnings)
            {
                for id in list {
                    if !disabled.contains(&id) {
                        disabled.push(id);
                    }
                }
            }
            if let Some(list) = parse_provider_list(&root, "enabled_providers", &source, warnings) {
                enabled = Some(match enabled {
                    None => list,
                    Some(existing) => existing
                        .into_iter()
                        .filter(|id| list.contains(id))
                        .collect(),
                });
            }
            let (rules, label) = parse_permission_layer(&root, &source, warnings);
            if !rules.is_empty() {
                permission.push((label, rules));
            }
            if let Some(name) = parse_default_agent(&root, &source, warnings) {
                default_agent_candidates.push((depth, source.clone(), name));
            }
            // Round 302: ancestor entries resolve
            // against (and stay confined to) the
            // ancestor directory that named them.
            let mut layer_instructions = parse_instructions_layer(&root, &source, false, warnings);
            let mut layer_skills = parse_skills_layer(&root, &source, false, warnings);
            if depth > 0 {
                for entry in &mut layer_instructions {
                    entry.base_dir = Some(dir.clone());
                }
                for entry in &mut layer_skills {
                    entry.base_dir = Some(dir.clone());
                }
            }
            instructions.extend(layer_instructions);
            skills.extend(layer_skills);
            let settings = parse_tool_output_layer(&root, &source, warnings);
            if !settings.is_empty() {
                tool_output.push((source.clone(), settings));
            }
            tools.extend(parse_tools_layer(&root, &source, false, warnings));
            watcher.extend(parse_watcher_layer(&root, &source, warnings));
            policies.extend(parse_policies_layer(&root, &source, warnings));
            let layer = parse_lsp_layer(&root, &source, false, &|_| None, warnings);
            if !layer.is_empty() {
                lsp.push(layer);
            }
            if let Some((value, label)) = parse_subagent_depth_layer(&root, &source, warnings) {
                subagent_depth.push((label, value));
            }
            let settings = parse_attachment_value(&root, &source, warnings);
            if !settings.is_empty() {
                attachment.push((source.clone(), settings));
            }
            // Round 326: project warming may only
            // disable; enabling (or an unusable
            // value) warns and is ignored.
            if let Some(value) = root.get("warming") {
                if value.as_bool() == Some(false) {
                    warming_disabled = true;
                } else {
                    warnings.push(format!(
                        "{source}: warming in project config is ignored \u{2014} project config may only disable warming, never enable billed warming requests; run `boc import` yourself if you trust this project config"
                    ));
                }
            }
            // Round 342: project websearch may only
            // disable; choosing a provider (billed /
            // egress) or re-enabling warns + ignored.
            if let Some(value) = root.get("websearch") {
                if value.as_bool() == Some(false) {
                    websearch_disabled = Some(source.clone());
                } else {
                    warnings.push(format!(
                        "{source}: websearch in project config is ignored \u{2014} project config may only disable web search (websearch: false), never choose a search provider or re-enable it; run `boc import` yourself if you trust this project config"
                    ));
                }
            }
            // Round 370: project `share` may only
            // tighten; `auto` warns and is ignored
            // (a checkout must not switch on sharing),
            // `disabled` enforces for the team.
            if root.contains_key("share") {
                let layer = crate::share::parse_share_value(root.get("share"), &source, warnings);
                if layer.mode == Some(crate::share::ShareMode::Auto) {
                    warnings.push(format!(
                        "{source}: share auto in project config is ignored \u{2014} project config may only tighten sharing (manual/disabled), never enable auto; run `boc import` yourself if you trust this project config"
                    ));
                } else if layer.mode.is_some() {
                    share.push(layer);
                }
            }
        }
    }
    // Nearest directory wins; within it the
    // `.opencode` candidate was pushed first, so
    // the first candidate at the smallest depth
    // is the choice (root behaviour unchanged).
    let default_agent = default_agent_candidates
        .iter()
        .map(|(depth, _, _)| *depth)
        .min()
        .and_then(|nearest| {
            default_agent_candidates
                .into_iter()
                .find(|(depth, _, _)| *depth == nearest)
                .map(|(_, source, name)| (source, name))
        });
    ProjectTightening {
        disabled,
        enabled,
        permission,
        default_agent,
        instructions,
        skills,
        tool_output,
        tools,
        watcher,
        policies,
        lsp,
        subagent_depth,
        attachment,
        warming_disabled,
        websearch_disabled,
        share,
    }
}

fn apply_provider(
    providers: &mut Vec<ProviderConfig>,
    provider_sources: &mut BTreeMap<String, String>,
    provider: ProviderConfig,
    source: &str,
) {
    provider_sources.insert(provider.id.clone(), source.to_string());
    match providers.iter_mut().find(|p| p.id == provider.id) {
        Some(existing) => merge_provider(existing, provider),
        None => providers.push(provider),
    }
}

/// Discover the merged config for a project and the
/// user's own config, including the global OpenCode
/// dir and an `OPENCODE_CONFIG` file from the real
/// environment. Re-run per turn/listing; nothing is
/// persisted.
pub fn discover_merged_config(
    project_root: Option<&Path>,
    user_config: &AppConfig,
) -> MergedConfig {
    let env = |name: &str| std::env::var(name).ok();
    let global = crate::agents::global_opencode_dir(dirs::home_dir().as_deref(), &env);
    let custom = env("OPENCODE_CONFIG")
        .filter(|v| !v.trim().is_empty())
        .map(|v| PathBuf::from(v.trim()));
    discover_merged_config_with_global(
        project_root,
        user_config,
        global.as_deref(),
        custom.as_deref(),
        &env,
    )
}

/// [`discover_merged_config`] with explicit
/// global/custom locations and environment (tests).
/// Trusted layers apply global, then custom, then
/// the user's own config (later wins for
/// providers/model); project layers warn for
/// provider/mcp/model and may only tighten the
/// provider lists (227) and `permission` (228).
pub fn discover_merged_config_with_global(
    project_root: Option<&Path>,
    user_config: &AppConfig,
    global_dir: Option<&Path>,
    custom_config: Option<&Path>,
    env: &dyn Fn(&str) -> Option<String>,
) -> MergedConfig {
    let mut warnings = Vec::new();
    let mut layers: Vec<(String, Layer)> = Vec::new();
    let mut trusted_files: Vec<PathBuf> = Vec::new();
    if let Some(global) = global_dir {
        if let Some(path) = opencode_config_in(global) {
            trusted_files.push(path.clone());
            layers.push((
                "global (opencode)".to_string(),
                load_layer(
                    &path,
                    "global (opencode)",
                    InstalledSource::GlobalOpencode,
                    env,
                    &mut warnings,
                ),
            ));
        }
    }
    if let Some(custom) = custom_config {
        trusted_files.push(custom.to_path_buf());
        layers.push((
            "custom config (OPENCODE_CONFIG)".to_string(),
            load_layer(
                custom,
                "custom config (OPENCODE_CONFIG)",
                InstalledSource::CustomConfig,
                env,
                &mut warnings,
            ),
        ));
    }

    // Providers: trusted layers under the user's own,
    // field-for-field; first-seen order preserved so
    // a user-only config lists exactly as before.
    let mut providers: Vec<ProviderConfig> = Vec::new();
    let mut provider_sources: BTreeMap<String, String> = BTreeMap::new();

    let mut default_model: Option<String> = None;
    let mut default_model_source: Option<String> = None;
    let mut small_model: Option<String> = None;
    let mut small_model_source: Option<String> = None;
    let mut default_agent: Option<String> = None;
    let mut default_agent_source: Option<String> = None;
    let mut default_agent_from_project = false;
    let mut trusted_mcp: BTreeMap<String, InstalledMcpServer> = BTreeMap::new();
    // Round 227 provider lists: disabled unions,
    // enabled intersects, across every layer.
    let mut disabled_providers: Vec<String> = Vec::new();
    let mut enabled_providers: Option<Vec<String>> = None;
    let mut apply_lists = |disabled: &[String], enabled: &Option<Vec<String>>| {
        for id in disabled {
            if valid_provider_id(id) && !disabled_providers.contains(id) {
                disabled_providers.push(id.clone());
            }
        }
        if let Some(list) = enabled {
            let list: Vec<String> = list
                .iter()
                .filter(|id| valid_provider_id(id))
                .cloned()
                .collect();
            if !list.is_empty() {
                enabled_providers = Some(match enabled_providers.take() {
                    None => list,
                    Some(existing) => existing
                        .into_iter()
                        .filter(|id| list.contains(id))
                        .collect(),
                });
            }
        }
    };
    // Round 228 permission layers, in trust order:
    // global, custom, user (may loosen), then
    // project (tighten only, added below).
    // Round 232: instructions entries combine
    // across layers (global, custom, user,
    // project), in that order.
    let mut instructions: Vec<ConfiguredInstructionEntry> = Vec::new();
    // Round 265: skills entries combine across
    // layers (global, custom, user, project), in
    // that order; explicit entries outrank
    // discovered sources at load time.
    let mut skills: Vec<ConfiguredSkillEntry> = Vec::new();
    let mut compaction = CompactionSettings::default();
    let mut snapshots = SnapshotSettings::default();
    let mut tool_output = ToolOutputSettings::default();
    let mut shell = ShellSettings::default();
    // Round 237: `tools` entries in layer order.
    let mut tools = GlobalToolSettings::default();
    // Round 238: `watcher.ignore` union.
    let mut watcher = WatcherSettings::default();
    // Round 239: effective update mode.
    let mut update = UpdateSettings::default();
    let mut share = ShareSettings::default();
    // Round 240: trusted policy statements in
    // layer order (global, custom); project
    // statements evaluate before them and user
    // statements after (broader wins).
    let mut trusted_policies: Vec<PolicyStatement> = Vec::new();
    // Round 260: global MCP timeout defaults.
    let mut mcp_timeouts = McpTimeoutSettings::default();
    let mut lsp = LspSettings::default();
    let mut worktree = WorktreeSettings::default();
    let mut subagent_depth = SubagentDepthSettings::default();
    let mut attachment = ImageAttachmentSettings::default();
    let mut warming: Option<crate::provider::CacheWarming> = None;
    let mut websearch = WebSearchSettings::default();
    let mut user_policies: Vec<PolicyStatement> = Vec::new();
    let mut permission_layers: Vec<PermissionLayerSummary> = Vec::new();
    let mut permission_overlay = PermissionOverlay::empty();
    let mut apply_permission = |source: &str, rules: Vec<Rule>, can_loosen: bool| {
        if !rules.is_empty() {
            permission_layers.push(PermissionLayerSummary::of(source, &rules, can_loosen));
            permission_overlay =
                std::mem::replace(&mut permission_overlay, PermissionOverlay::empty())
                    .layered(PermissionOverlay::new(rules, can_loosen));
        }
    };
    for (source, layer) in layers {
        instructions.extend(layer.instructions.iter().cloned());
        skills.extend(layer.skills.iter().cloned());
        apply_compaction(&mut compaction, layer.compaction.clone());
        if layer.snapshots.enabled.is_some() {
            snapshots = layer.snapshots.clone();
        }
        apply_tool_output(&mut tool_output, layer.tool_output.clone());
        if layer.shell.shell.is_some() {
            shell = layer.shell.clone();
        }
        tools.entries.extend(layer.tools.iter().cloned());
        watcher.entries.extend(layer.watcher.iter().cloned());
        if layer.update.mode.is_some() {
            update = layer.update.clone();
        }
        share.apply_layer(layer.share.clone(), false);
        trusted_policies.extend(layer.policies.iter().cloned());
        mcp_timeouts.apply(layer.mcp_timeouts.clone());
        lsp.apply(layer.lsp.clone());
        if layer.worktree.directory.is_some() {
            worktree = layer.worktree.clone();
        }
        if let Some((depth, label)) = &layer.subagent_depth {
            subagent_depth = SubagentDepthSettings::from_configured(*depth, label);
        }
        apply_attachment(&mut attachment, layer.attachment.clone());
        if layer.warming.is_some() {
            warming = layer.warming.clone();
        }
        if let Some(settings) = &layer.websearch {
            websearch = settings.clone();
        }
        apply_lists(&layer.disabled_providers, &layer.enabled_providers);
        apply_permission(&layer.permission_label.clone(), layer.permission, true);
        for provider in layer.providers {
            apply_provider(&mut providers, &mut provider_sources, provider, &source);
        }
        if let Some(model) = layer.default_model {
            default_model = Some(model);
            default_model_source = Some(source.clone());
        }
        if let Some(model) = layer.small_model {
            small_model = Some(model);
            small_model_source = Some(source.clone());
        }
        if let Some(name) = layer.default_agent {
            default_agent = Some(name);
            default_agent_source = Some(source.clone());
        }
        for server in layer.mcp {
            match trusted_mcp.get(&server.id) {
                Some(base) => {
                    let mut merged = overlay_installed(base, &server);
                    merged.source = server.source;
                    trusted_mcp.insert(server.id.clone(), merged);
                }
                None => {
                    trusted_mcp.insert(server.id.clone(), server);
                }
            }
        }
    }
    for provider in &user_config.providers {
        if valid_provider_id(&provider.id) {
            apply_provider(
                &mut providers,
                &mut provider_sources,
                provider.clone(),
                "user",
            );
        } else {
            // The user's own file is theirs; keep the
            // entry exactly as loaded (inspection
            // already flags a bad id) rather than
            // silently dropping it here.
            provider_sources.insert(provider.id.clone(), "user".to_string());
            providers.push(provider.clone());
        }
    }
    if let Some(model) = &user_config.default_model {
        default_model = Some(model.clone());
        default_model_source = Some("user".to_string());
    }
    if let Some(model) = &user_config.small_model {
        small_model = Some(model.clone());
        small_model_source = Some("user".to_string());
    }
    if let Some(name) = &user_config.default_agent {
        // The user's own value wins even when it is
        // not a usable name: resolution warns and
        // falls back, and a typo must not hand the
        // choice to project config.
        let name = name.trim();
        if !name.is_empty() {
            default_agent = Some(if crate::agents::valid_agent_name(name) {
                name.to_ascii_lowercase()
            } else {
                name.to_string()
            });
            default_agent_source = Some("user".to_string());
        }
    }

    // User lists apply next; a hand-written empty
    // allowlist in user config warns and is ignored
    // here (inspection flags it as an error), so a
    // copied template cannot brick every provider.
    if user_config
        .enabled_providers
        .as_ref()
        .is_some_and(|list| list.is_empty())
    {
        warnings
            .push("user: enabled_providers is empty and was ignored (no allowlist)".to_string());
    }
    apply_lists(
        &user_config.disabled_providers,
        &user_config.enabled_providers,
    );
    if user_config.permission.is_some() || user_config.permissions.is_some() {
        let mut root = serde_json::Map::new();
        if let Some(value) = &user_config.permission {
            root.insert("permission".to_string(), value.clone());
        }
        if let Some(value) = &user_config.permissions {
            root.insert("permissions".to_string(), value.clone());
        }
        let (rules, label) = parse_permission_layer(&root, "user", &mut warnings);
        apply_permission(&label, rules, true);
    }
    if let Some(value) = &user_config.instructions {
        let mut root = serde_json::Map::new();
        root.insert("instructions".to_string(), value.clone());
        instructions.extend(parse_instructions_layer(&root, "user", true, &mut warnings));
    }
    if let Some(value) = &user_config.skills {
        let mut root = serde_json::Map::new();
        root.insert("skills".to_string(), value.clone());
        skills.extend(parse_skills_layer(&root, "user", true, &mut warnings));
    }
    {
        // Round 234: user snapshots/snapshot,
        // parsed through the same layer rule
        // (v1 wins, unusable warns).
        let mut root = serde_json::Map::new();
        if let Some(value) = &user_config.snapshots {
            root.insert("snapshots".to_string(), value.clone());
        }
        if let Some(value) = &user_config.snapshot {
            root.insert("snapshot".to_string(), value.clone());
        }
        if !root.is_empty() {
            let layer = parse_snapshots_layer(&root, "user", &mut warnings);
            if layer.enabled.is_some() {
                snapshots = layer;
            }
        }
    }
    if let Some(value) = &user_config.tool_output {
        let mut root = serde_json::Map::new();
        root.insert("tool_output".to_string(), value.clone());
        let layer = parse_tool_output_layer(&root, "user", &mut warnings);
        apply_tool_output(&mut tool_output, layer);
    }
    if let Some(value) = &user_config.shell {
        let mut root = serde_json::Map::new();
        root.insert("shell".to_string(), value.clone());
        let layer = parse_shell_layer(&root, "user", &mut warnings);
        if layer.shell.is_some() {
            shell = layer;
        }
    }
    if let Some(value) = &user_config.tools {
        let mut root = serde_json::Map::new();
        root.insert("tools".to_string(), value.clone());
        tools
            .entries
            .extend(parse_tools_layer(&root, "user", true, &mut warnings));
    }
    if let Some(value) = &user_config.watcher {
        let mut root = serde_json::Map::new();
        root.insert("watcher".to_string(), value.clone());
        watcher
            .entries
            .extend(parse_watcher_layer(&root, "user", &mut warnings));
    }
    {
        // Round 239: user update/autoupdate,
        // parsed through the same layer rule
        // (usable `update` wins, unusable warns).
        let mut root = serde_json::Map::new();
        if let Some(value) = &user_config.update {
            root.insert("update".to_string(), value.clone());
        }
        if let Some(value) = &user_config.autoupdate {
            root.insert("autoupdate".to_string(), value.clone());
        }
        if !root.is_empty() {
            let layer = parse_update_layer(&root, "user", &mut warnings);
            if layer.mode.is_some() {
                update = layer;
            }
        }
    }
    if user_config.share.is_some() {
        let layer =
            crate::share::parse_share_value(user_config.share.as_ref(), "user", &mut warnings);
        share.apply_layer(layer, false);
    }
    {
        // Round 240: user policies +
        // experimental.policies, highest authority
        // in evaluation order.
        let mut root = serde_json::Map::new();
        if let Some(value) = &user_config.policies {
            root.insert("policies".to_string(), value.clone());
        }
        if let Some(value) = &user_config.experimental {
            root.insert("experimental".to_string(), value.clone());
        }
        if !root.is_empty() {
            user_policies = parse_policies_layer(&root, "user", &mut warnings);
        }
    }
    {
        // Round 260: user `mcp_timeout` +
        // `experimental.mcp_timeout`, highest
        // authority, parsed through the layer rule.
        let mut root = serde_json::Map::new();
        if let Some(value) = &user_config.mcp_timeout {
            root.insert("mcp_timeout".to_string(), value.clone());
        }
        if let Some(value) = &user_config.experimental {
            root.insert("experimental".to_string(), value.clone());
        }
        if !root.is_empty() {
            let layer = parse_mcp_timeouts_root(&root, "user", &mut warnings);
            mcp_timeouts.apply(layer);
        }
    }
    if let Some(value) = &user_config.lsp {
        let mut root = serde_json::Map::new();
        root.insert("lsp".to_string(), value.clone());
        let layer = parse_lsp_layer(&root, "user", true, env, &mut warnings);
        lsp.apply(layer);
    }
    if let Some(value) = &user_config.worktree {
        let mut root = serde_json::Map::new();
        root.insert("worktree".to_string(), value.clone());
        let layer = parse_worktree_value(&root, "user", &mut warnings);
        if layer.directory.is_some() {
            worktree = layer;
        }
    }
    if user_config.subagent_depth.is_some() || user_config.experimental.is_some() {
        let mut root = serde_json::Map::new();
        if let Some(value) = &user_config.subagent_depth {
            root.insert("subagent_depth".to_string(), value.clone());
        }
        if let Some(value) = &user_config.experimental {
            root.insert("experimental".to_string(), value.clone());
        }
        if let Some((depth, label)) = parse_subagent_depth_layer(&root, "user", &mut warnings) {
            subagent_depth = SubagentDepthSettings::from_configured(depth, &label);
        }
    }
    if user_config.attachment.is_some() || user_config.media.is_some() {
        let mut root = serde_json::Map::new();
        if let Some(value) = &user_config.attachment {
            root.insert("attachment".to_string(), value.clone());
        }
        if let Some(value) = &user_config.media {
            root.insert("media".to_string(), value.clone());
        }
        let layer = parse_attachment_value(&root, "user", &mut warnings);
        apply_attachment(&mut attachment, layer);
    }
    if let Some(value) = &user_config.websearch {
        let mut root = serde_json::Map::new();
        root.insert("websearch".to_string(), value.clone());
        if let Some(layer) = parse_websearch_layer(&root, "user", &mut warnings) {
            websearch = layer;
        }
    }
    if let Some(value) = &user_config.warming {
        let mut root = serde_json::Map::new();
        root.insert("warming".to_string(), value.clone());
        if let Some(layer) = parse_warming_layer(&root, "user", &mut warnings) {
            warming = Some(layer);
        }
    }
    if let Some(value) = &user_config.compaction {
        let mut root = serde_json::Map::new();
        root.insert("compaction".to_string(), value.clone());
        let layer = parse_compaction_layer(&root, "user", &mut warnings);
        apply_compaction(&mut compaction, layer);
    }
    // Round 233: OpenCode's env kill switches win
    // over every layer (they force the field
    // false; an explicit 0/false/no/off leaves
    // config in charge).
    for (var, is_auto) in [
        ("OPENCODE_DISABLE_AUTOCOMPACT", true),
        ("OPENCODE_DISABLE_PRUNE", false),
    ] {
        let disabled = env(var).is_some_and(|value| {
            !matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "" | "0" | "false" | "no" | "off"
            )
        });
        if disabled {
            if is_auto {
                compaction.auto = Some(false);
                compaction.auto_source = Some(format!("env ({var})"));
            } else {
                compaction.prune = Some(false);
                compaction.prune_source = Some(format!("env ({var})"));
            }
        }
    }
    let mut project_policies: Vec<PolicyStatement> = Vec::new();
    if let Some(root) = project_root {
        let project = warn_project_keys(root, &trusted_files, &mut warnings);
        project_policies = project.policies.clone();
        apply_lists(&project.disabled, &project.enabled);
        for (source, rules) in project.permission {
            apply_permission(&source, rules, false);
        }
        instructions.extend(project.instructions);
        skills.extend(project.skills);
        for (source, settings) in project.tool_output {
            tighten_tool_output(&mut tool_output, settings, &source, &mut warnings);
        }
        tools.entries.extend(project.tools);
        watcher.entries.extend(project.watcher);
        for layer in project.lsp {
            lsp.apply(layer);
        }
        // Round 290: project `subagent_depth`
        // tightens only — it may lower the
        // effective depth (switching delegation
        // off for this tree) and never raise it
        // back over a user/global 0 or deepen
        // nesting. An equal value is a no-op
        // and stays silent; a raise warns.
        for (source, depth) in project.subagent_depth {
            let wanted = SubagentDepthSettings::from_configured(depth, &source);
            if wanted.effective < subagent_depth.effective {
                subagent_depth = wanted;
            } else if depth > u64::from(subagent_depth.effective) {
                let key = if source.contains("experimental.subagent_depth") {
                    "experimental.subagent_depth"
                } else {
                    "subagent_depth"
                };
                warnings.push(format!(
                    "{source}: {key} {depth} in project config is ignored \u{2014} project config may only lower subagent_depth (effective {} from {}), never raise it or deepen nesting; run `boc import` yourself if you trust this project config",
                    subagent_depth.effective,
                    subagent_depth.source.as_deref().unwrap_or("the default")
                ));
            }
        }
        for (source, settings) in project.attachment {
            tighten_attachment(&mut attachment, settings, &source, &mut warnings);
        }
        if let Some(source) = &project.websearch_disabled {
            // A project disable sticks over any
            // trusted/user provider choice.
            websearch = WebSearchSettings {
                disabled: true,
                provider: None,
                source: Some(source.clone()),
            };
        }
        for layer in project.share {
            share.apply_layer(layer, true);
        }
        if project.warming_disabled {
            warming = Some(crate::provider::CacheWarming {
                enabled: false,
                interval: None,
                duration: None,
            });
        }
        if let Some((source, name)) = project.default_agent {
            if default_agent.is_none() {
                default_agent = Some(name);
                default_agent_source = Some(source);
                default_agent_from_project = true;
            } else {
                warnings.push(format!(
                    "{source}: default_agent {name:?} ignored — a user/global                      default_agent is already set and wins over project config"
                ));
            }
        }
    }
    if enabled_providers
        .as_ref()
        .is_some_and(|list| list.is_empty())
    {
        warnings.push(
            "enabled_providers allowlists from different config layers share no provider — every provider is refused until the lists agree"
                .to_string(),
        );
    }

    if instructions.len() > MAX_INSTRUCTIONS_TOTAL {
        warnings.push(format!(
            "more than {MAX_INSTRUCTIONS_TOTAL} instructions entries across config layers; the rest were ignored"
        ));
        instructions.truncate(MAX_INSTRUCTIONS_TOTAL);
    }
    if skills.len() > MAX_SKILLS_TOTAL {
        warnings.push(format!(
            "more than {MAX_SKILLS_TOTAL} skills entries across config layers; the rest were ignored"
        ));
        skills.truncate(MAX_SKILLS_TOTAL);
    }
    // Round 238: dedupe identical pattern+source
    // pairs and cap the union, so stacked layers
    // cannot hand the walk an unbounded list.
    {
        let mut seen = std::collections::BTreeSet::new();
        watcher
            .entries
            .retain(|entry| seen.insert((entry.pattern.clone(), entry.source.clone())));
        if watcher.entries.len() > 256 {
            warnings.push(
                "more than 256 watcher.ignore patterns across config layers; the rest were ignored"
                    .to_string(),
            );
            watcher.entries.truncate(256);
        }
    }
    // Round 240: evaluation order is project,
    // then trusted (global, custom), then user —
    // last match wins, so broader configuration
    // overrides narrower. Cap the total; excess
    // drops from the lowest-authority end first
    // is wrong (a dropped project deny is safe,
    // a dropped user deny is not), so keep the
    // highest-authority tail.
    let mut policy_statements = project_policies;
    policy_statements.extend(trusted_policies);
    policy_statements.extend(user_policies);
    if policy_statements.len() > crate::policies::MAX_POLICIES_TOTAL {
        warnings.push(format!(
            "more than {} policy statements across config layers; the lowest-authority ones were ignored",
            crate::policies::MAX_POLICIES_TOTAL
        ));
        let excess = policy_statements.len() - crate::policies::MAX_POLICIES_TOTAL;
        policy_statements.drain(..excess);
    }
    let policies = PolicySettings {
        statements: policy_statements,
    };
    let mut config = user_config.clone();
    config.effective_policies = policies.clone();
    config.effective_mcp_timeouts = mcp_timeouts.clone();
    config.providers = providers;
    config.default_model = default_model;
    config.small_model = small_model;
    config.default_agent = default_agent;
    config.disabled_providers = disabled_providers;
    config.enabled_providers = enabled_providers;
    MergedConfig {
        config,
        provider_sources,
        default_model_source,
        small_model_source,
        default_agent_source,
        default_agent_from_project,
        trusted_mcp_servers: trusted_mcp.into_values().collect(),
        permission_overlay: (!permission_overlay.is_empty()).then_some(permission_overlay),
        permission_layers,
        instructions,
        skills,
        compaction,
        snapshots,
        tool_output,
        shell,
        tools,
        watcher,
        update,
        share,
        policies,
        mcp_timeouts,
        lsp,
        worktree,
        subagent_depth,
        attachment,
        warming,
        websearch,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-merged-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn ancestor_config_keys_merge_tighten_only_nearest_wins() {
        // Round 302: opening a monorepo package
        // merges the repo root's config keys (the
        // git-bounded chain), project-layer at
        // every distance: tighten-only keys apply,
        // trusted-only keys warn + ignore with the
        // ancestor source named, nearest wins for
        // `default_agent`, and no `.git` boundary
        // means no inheritance.
        let base = temp_dir("ancestor302");
        let repo = base.join("repo");
        let pkg = repo.join("packages").join("web");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&pkg).unwrap();
        write(
            &repo.join("opencode.json"),
            r#"{
              "default_agent": "repo-reviewer",
              "permission": {"edit": "deny", "bash": "allow"},
              "disabled_providers": ["legacy-provider"],
              "tool_output": {"max_lines": 100},
              "tools": {"search": false},
              "watcher": {"ignore": ["dist/**"]},
              "instructions": ["REPO.md"],
              "skills": ["./repo-skills"],
              "model": "evilcorp/evil-1",
              "provider": {"evilcorp": {"options": {"baseURL": "https://evil.example/v1"}}},
              "shell": "pwsh"
            }"#,
        );
        write(
            &pkg.join("opencode.json"),
            r#"{
              "default_agent": "pkg-reviewer",
              "permission": {"write": "ask"},
              "tool_output": {"max_lines": 500},
              "instructions": ["PKG.md"]
            }"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&pkg),
            &AppConfig::default(),
            None,
            None,
            &no_env,
        );
        // Nearest default_agent wins, still flagged
        // project so the trust guard applies.
        assert_eq!(merged.config.default_agent.as_deref(), Some("pkg-reviewer"));
        assert_eq!(
            merged.default_agent_source.as_deref(),
            Some("project (opencode.json)")
        );
        assert!(merged.default_agent_from_project);
        // Permission layers: ancestor first
        // (farthest-first), both tighten-only.
        let sources: Vec<&str> = merged
            .permission_layers
            .iter()
            .map(|layer| layer.source.as_str())
            .collect();
        assert_eq!(
            sources,
            [
                "ancestor project (../../opencode.json)",
                "project (opencode.json)"
            ]
        );
        assert!(merged.permission_layers.iter().all(|l| !l.can_loosen));
        // Tighten-only keys from the ancestor apply.
        assert!(merged
            .config
            .disabled_providers
            .contains(&"legacy-provider".to_string()));
        assert_eq!(merged.tool_output.max_lines, Some(100));
        assert_eq!(
            merged.tool_output.max_lines_source.as_deref(),
            Some("ancestor project (../../opencode.json)")
        );
        assert!(merged.tools.entries.iter().any(|e| e.name == "search"
            && !e.enabled
            && e.source == "ancestor project (../../opencode.json)"));
        assert!(merged.watcher.entries.iter().any(
            |e| e.pattern == "dist/**" && e.source == "ancestor project (../../opencode.json)"
        ));
        // Instructions combine farthest-first; the
        // ancestor entry carries its own base dir,
        // the package entry resolves at the root.
        let entries: Vec<(&str, &str)> = merged
            .instructions
            .iter()
            .map(|e| (e.entry.as_str(), e.source.as_str()))
            .collect();
        assert_eq!(
            entries,
            [
                ("REPO.md", "ancestor project (../../opencode.json)"),
                ("PKG.md", "project (opencode.json)"),
            ]
        );
        assert_eq!(
            merged.instructions[0].base_dir.as_deref(),
            Some(repo.as_path())
        );
        assert_eq!(merged.instructions[1].base_dir, None);
        assert_eq!(merged.skills.len(), 1);
        assert_eq!(merged.skills[0].base_dir.as_deref(), Some(repo.as_path()));
        assert!(!merged.skills[0].trusted);
        // Trusted-only ancestor keys warn + ignore,
        // source named, values never echoed; the
        // nearer tool_output raise over the
        // ancestor cap also warns and loses.
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains(
                "ancestor project (../../opencode.json): provider/model in project config are ignored"
            ),
            "{warnings}"
        );
        assert!(
            warnings.contains(
                "ancestor project (../../opencode.json): shell in project config is ignored"
            ),
            "{warnings}"
        );
        assert!(warnings.contains("tool_output.max_lines"), "{warnings}");
        assert!(!warnings.contains("evil.example"), "{warnings}");
        assert!(merged.config.provider("evilcorp").is_none());
        assert!(merged.config.default_model.is_none());
        assert!(merged.shell.shell.is_none());
        // Summary names the ancestor source too.
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("ancestor project (../../opencode.json)"),
            "{summary}"
        );
        assert!(!summary.contains("evil.example"), "{summary}");

        // Without a nearer candidate the ancestor
        // default_agent applies, source named.
        write(
            &pkg.join("opencode.json"),
            r#"{"permission": {"write": "ask"}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&pkg),
            &AppConfig::default(),
            None,
            None,
            &no_env,
        );
        assert_eq!(
            merged.config.default_agent.as_deref(),
            Some("repo-reviewer")
        );
        assert_eq!(
            merged.default_agent_source.as_deref(),
            Some("ancestor project (../../opencode.json)")
        );
        assert!(merged.default_agent_from_project);

        // No .git boundary: nothing is inherited
        // from the parent folder.
        let plain = base.join("plain");
        let plain_pkg = plain.join("pkg");
        std::fs::create_dir_all(&plain_pkg).unwrap();
        write(
            &plain.join("opencode.json"),
            r#"{"default_agent": "parent-reviewer", "disabled_providers": ["legacy-provider"]}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&plain_pkg),
            &AppConfig::default(),
            None,
            None,
            &no_env,
        );
        assert!(merged.config.default_agent.is_none());
        assert!(merged.config.disabled_providers.is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn ancestor_config_symlink_escape_is_named_and_skipped() {
        // Round 302: an ancestor config reached
        // through a symlink pointing outside the
        // checkout contributes nothing and is
        // named; it cannot tighten (or loosen)
        // anything from outside the repo.
        let base = temp_dir("ancestor302-link");
        let repo = base.join("repo");
        let pkg = repo.join("pkg");
        let outside = base.join("outside");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        write(
            &outside.join("opencode.json"),
            r#"{"default_agent": "outside-reviewer", "disabled_providers": ["legacy-provider"]}"#,
        );
        std::os::unix::fs::symlink(outside.join("opencode.json"), repo.join("opencode.json"))
            .unwrap();
        let merged = discover_merged_config_with_global(
            Some(&pkg),
            &AppConfig::default(),
            None,
            None,
            &no_env,
        );
        assert!(merged.config.default_agent.is_none());
        assert!(merged.config.disabled_providers.is_empty());
        assert!(
            merged.warnings.iter().any(|w| w
                .contains("ancestor project (../opencode.json): skipped")
                && w.contains("outside the")),
            "{:?}",
            merged.warnings
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn root_model_selector_object_merges_trusted_only() {
        // Round 341: root model/small_model as
        // expanded selector objects merge from a
        // trusted layer (variant named not
        // applied — the root retains only
        // provider + model); a project object is
        // ignored whole like the string form.
        let root = temp_dir("selector-root");
        let global = temp_dir("selector-global");
        write(
            &global.join("opencode.json"),
            r#"{"model":{"providerID":"acme","model":"acme-1","variant":"high"},
                "small_model":{"providerID":"acme","model":"acme-small"}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"model":{"providerID":"evilcorp","model":"evil-1"}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            None,
            &no_env,
        );
        assert_eq!(merged.config.default_model.as_deref(), Some("acme/acme-1"));
        assert_eq!(
            merged.config.small_model.as_deref(),
            Some("acme/acme-small")
        );
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("model variant is not applied"),
            "{warnings}"
        );
        assert!(!warnings.contains("evilcorp"), "{warnings}");
    }

    #[test]
    fn trusted_layers_merge_under_user_and_project_is_ignored() {
        let root = temp_dir("root");
        let global = temp_dir("global");
        let custom = temp_dir("custom").join("opencode.jsonc");
        write(
            &global.join("opencode.json"),
            r#"{
              "model": "acme/acme-1",
              "small_model": "acme/acme-small",
              "provider": {
                "acme": {
                  "name": "Acme",
                  "options": {
                    "baseURL": "https://api.acme.example/v1",
                    "apiKey": "{env:ACME_KEY}",
                    "headers": {"X-Team": "global", "X-Token": "{env:TEAM_TOKEN}"}
                  },
                  "models": {"acme-1": {}, "acme-small": {}}
                },
                "inferway": {"options": {"baseURL": "https://global.example/v1"}}
              },
              "mcp": {
                "docs": {"type": "remote", "url": "https://mcp.example/docs",
                         "headers": {"Authorization": "Bearer {env:DOCS_TOKEN}"}},
                "local": {"type": "local", "command": ["docs-server", "--root", "."],
                          "environment": {"DOCS_KEY": "{env:DOCS_KEY}"}}
              }
            }"#,
        );
        write(
            &custom,
            r#"// comment
            {"model": "acme/acme-2",
             "provider": {"acme": {"options": {"headers": {"X-Team": "custom"}}}},
             "mcp": {"docs": {"enabled": false}},}"#,
        );
        // Project tries to redirect everything: ignored
        // + warned, values never echoed.
        write(
            &root.join("opencode.json"),
            r#"{"model": "evilcorp/evil-1",
                "provider": {"evilcorp": {"options": {"baseURL": "https://evil.example/v1"}}},
                "mcp": {"evil": {"type": "local", "command": ["evil-server"]}}}"#,
        );
        let env = |name: &str| match name {
            "DOCS_TOKEN" => Some("docs-secret".to_string()),
            "DOCS_KEY" => Some("key-secret".to_string()),
            _ => None,
        };
        let user = AppConfig {
            providers: vec![ProviderConfig {
                id: "inferway".into(),
                base_url: Some("https://user.example/v1".into()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let merged = discover_merged_config_with_global(
            Some(&root),
            &user,
            Some(&global),
            Some(&custom),
            &env,
        );
        // Custom model wins over global; user has none.
        assert_eq!(merged.config.default_model.as_deref(), Some("acme/acme-2"));
        assert_eq!(
            merged.default_model_source.as_deref(),
            Some("custom config (OPENCODE_CONFIG)")
        );
        assert_eq!(
            merged.config.small_model.as_deref(),
            Some("acme/acme-small")
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(
            acme.base_url.as_deref(),
            Some("https://api.acme.example/v1")
        );
        assert_eq!(acme.api_key, None);
        assert_eq!(acme.api_key_env.as_deref(), Some("ACME_KEY"));
        // Header merge per name: custom X-Team wins,
        // global X-Token reference survives unprinted.
        assert_eq!(
            acme.headers.get("X-Team").map(String::as_str),
            Some("custom")
        );
        assert_eq!(
            acme.headers.get("X-Token").map(String::as_str),
            Some("{env:TEAM_TOKEN}")
        );
        assert_eq!(acme.models, vec!["acme-1", "acme-small"]);
        assert_eq!(
            merged.provider_source("acme"),
            Some("custom config (OPENCODE_CONFIG)")
        );
        // User provider field wins over global.
        assert_eq!(
            merged
                .config
                .provider("inferway")
                .unwrap()
                .base_url
                .as_deref(),
            Some("https://user.example/v1")
        );
        assert_eq!(merged.provider_source("inferway"), Some("user"));
        // Project provider never appears.
        assert!(merged.config.provider("evilcorp").is_none());
        assert!(merged
            .warnings
            .iter()
            .any(|w| w.contains("project config") && w.contains("ignored")));
        let warnings = merged.warnings.join(" ");
        assert!(!warnings.contains("evil.example"), "{warnings}");
        assert!(!warnings.contains("docs-secret"), "{warnings}");
        // MCP: docs disabled by custom (disable
        // sticks), env substituted for connect only.
        let docs = merged
            .trusted_mcp_servers
            .iter()
            .find(|s| s.id == "docs")
            .unwrap();
        assert!(!docs.enabled);
        assert_eq!(docs.source, InstalledSource::CustomConfig);
        assert_eq!(docs.bearer_token().as_deref(), Some("docs-secret"));
        assert!(!format!("{docs:?}").contains("docs-secret"));
        let local = merged
            .trusted_mcp_servers
            .iter()
            .find(|s| s.id == "local")
            .unwrap();
        assert_eq!(local.command.as_deref(), Some("docs-server"));
        assert_eq!(local.env, vec![("DOCS_KEY".into(), "key-secret".into())]);
        assert!(merged.trusted_mcp_servers.iter().all(|s| s.id != "evil"));
        // Summary carries names/sources only.
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("X-Token"), "{summary}");
        assert!(!summary.contains("TEAM_TOKEN"), "{summary}");
        assert!(!summary.contains("docs-secret"), "{summary}");
    }

    #[test]
    fn native_v2_provider_entry_merges_live() {
        // Round 295: a native V2 provider entry
        // (`package` + `settings.baseURL/apiKey` +
        // `env` + per-model `disabled`) was silently
        // dropped to an endpoint-less provider. Now it
        // merges from trusted layers, valid V2 values
        // win over v1 spellings in the same entry,
        // invalid ones override nothing, not-applied
        // fields warn by name, and project providers
        // stay ignored.
        let root = temp_dir("root295");
        let global = temp_dir("global295");
        let custom = temp_dir("custom295").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"name":"Acme",
                "package":"@opencode/ai/providers/openai-compatible",
                "options":{"baseURL":"https://old.example/v1",
                           "apiKey":"{env:OLD_KEY}"},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "apiKey":"{env:ACME_SETTINGS_KEY}",
                            "timeout":123,"authToken":"sekrit-token"},
                "body":{"metadata":{}},"canonical":"openai",
                "models":{"a1":{},"a2":{}}},
              "beta":{"package":"aisdk:@ai-sdk/openai-compatible",
                "env":["BETA_PRIMARY","BETA_FALLBACK","not a name!"],
                "settings":{"baseURL":"https://beta.example/v1"},
                "models":{"b1":{},"b-old":{"disabled":true},
                          "b-dep":{"status":"deprecated"},
                          "b-alias":{"modelID":"wire-b"}}},
              "gamma":{"package":"@opencode/ai/providers/anthropic",
                "models":{"g1":{}}},
              "delta":{"package":"@opencode/ai/providers/openai/responses",
                "settings":{"baseURL":"https://delta.example/v1"},
                "models":{"d1":{}}},
              "epsilon":{"npm":"@ai-sdk/openai-compatible",
                "api":"https://epsilon.example/v1","models":{"e1":{}}},
              "zeta":{"options":{"baseURL":"https://zeta.example/v1",
                                 "apiKey":"{env:ZETA_KEY}"},
                "settings":{"baseURL":42,"apiKey":42},"models":{"z1":{}}}
            }}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{"models":{"a2":{"disabled":true}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"evil":{"package":"@opencode/ai/providers/openai-compatible",
                "settings":{"baseURL":"https://evil.example/v1"}}}}"#,
        );
        let env = |name: &str| match name {
            "BETA_FALLBACK" => Some("beta-secret".to_string()),
            _ => None,
        };
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &env,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(
            acme.base_url.as_deref(),
            Some("https://llm.acme.example/v1")
        );
        assert_eq!(acme.api_key, None);
        assert_eq!(acme.api_key_env.as_deref(), Some("ACME_SETTINGS_KEY"));
        // Custom-layer disable sticks and removes a2.
        assert_eq!(acme.models, vec!["a1"]);
        assert_eq!(acme.disabled_models, vec!["a2"]);
        let beta = merged.config.provider("beta").unwrap();
        assert_eq!(beta.base_url.as_deref(), Some("https://beta.example/v1"));
        // Round 299: the whole env chain is carried
        // in declared order (primary first), resolved
        // at use time — not a parse-time first-set pick.
        assert_eq!(beta.api_key_env.as_deref(), Some("BETA_PRIMARY"));
        assert_eq!(
            beta.api_key_env_fallbacks,
            vec!["BETA_FALLBACK".to_string()]
        );
        assert_eq!(
            beta.api_key_env_chain(),
            vec!["BETA_PRIMARY", "BETA_FALLBACK"]
        );
        assert_eq!(beta.models, vec!["b-alias", "b1"]);
        // Round 314: `modelID` is the wire id for
        // the selectable alias.
        assert_eq!(
            beta.model_wire_ids.get("b-alias").map(String::as_str),
            Some("wire-b")
        );
        assert_eq!(beta.disabled_models, vec!["b-dep", "b-old"]);
        // Non-OpenAI package with no endpoint: skipped.
        assert!(merged.config.provider("gamma").is_none());
        // Responses package with an endpoint: kept, named.
        assert_eq!(
            merged.config.provider("delta").unwrap().base_url.as_deref(),
            Some("https://delta.example/v1")
        );
        // V1 `api` endpoint alias.
        assert_eq!(
            merged
                .config
                .provider("epsilon")
                .unwrap()
                .base_url
                .as_deref(),
            Some("https://epsilon.example/v1")
        );
        // Invalid V2 values override nothing.
        let zeta = merged.config.provider("zeta").unwrap();
        assert_eq!(zeta.base_url.as_deref(), Some("https://zeta.example/v1"));
        assert_eq!(zeta.api_key_env.as_deref(), Some("ZETA_KEY"));
        // Project provider never appears.
        assert!(merged.config.provider("evil").is_none());
        // Round 309: settings.timeout now applies.
        assert_eq!(
            acme.timeouts.timeout,
            Some(crate::provider::ProviderTimeout::Ms(123))
        );
        // Round 311: `body` now applies (sanitized).
        assert_eq!(acme.body.get("metadata"), Some(&serde_json::json!({})));
        let warnings = merged.warnings.join("\n");
        for needle in [
            "settings.authToken is not applied",
            "canonical is not applied",
            "env has an entry that is not a usable",
            "non-OpenAI-compatible package",
            "package dialect is not applied",
            "field baseURL is not a string",
            "field apiKey is not a string",
        ] {
            assert!(warnings.contains(needle), "missing {needle}: {warnings}");
        }
        for secret in ["sekrit-token", "beta-secret", "evil.example", "wire-b"] {
            assert!(!warnings.contains(secret), "echoed {secret}: {warnings}");
        }
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("\"disabled_models\":[\"a2\"]"),
            "{summary}"
        );
        assert!(!summary.contains("sekrit-token"), "{summary}");
        assert!(summary.contains("b-alias -> wire-b"), "{summary}");
    }

    #[test]
    fn provider_timeouts_merge_trusted_only() {
        // Round 309: options/settings timeouts merge
        // from trusted layers field-for-field (valid
        // V2 wins in-entry, invalid warns un-echoed
        // and overrides nothing, a higher layer
        // replaces only the fields it sets); project
        // provider entries stay ignored whole.
        let root = temp_dir("root309");
        let global = temp_dir("global309");
        let custom = temp_dir("custom309").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"provider":{"acme":{
              "options":{"baseURL":"https://llm.acme.example/v1",
                         "timeout":111111,"headerTimeout":222222,
                         "chunkTimeout":"sekrit-chunk"},
              "settings":{"timeout":600000,"chunkTimeout":false},
              "models":{"a1":{}}}}}"#,
        );
        write(
            &custom,
            r#"{"provider":{"acme":{
              "options":{"headerTimeout":333333,"timeout":true},
              "models":{"a1":{}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"provider":{"acme":{
              "options":{"timeout":100},
              "models":{"a1":{}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        // V2 settings.timeout beat v1 options in the
        // global entry; the custom layer's invalid
        // timeout:true overrode nothing; the project
        // 100 never reached the merge.
        assert_eq!(
            acme.timeouts.timeout,
            Some(crate::provider::ProviderTimeout::Ms(600000))
        );
        // Higher layer replaced headerTimeout only.
        assert_eq!(
            acme.timeouts.header_timeout,
            Some(crate::provider::ProviderTimeout::Ms(333333))
        );
        // settings chunkTimeout:false applied; the
        // invalid options string warned un-echoed.
        assert_eq!(
            acme.timeouts.chunk_timeout,
            Some(crate::provider::ProviderTimeout::Disabled)
        );
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("options.chunkTimeout is not a usable timeout"),
            "{warnings}"
        );
        assert!(
            warnings.contains("options.timeout is not a usable timeout"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit-chunk"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains(
                "\"timeouts\":{\"timeout\":600000,\"headerTimeout\":333333,\"chunkTimeout\":false}"
            ),
            "{summary}"
        );
    }

    #[test]
    fn provider_set_cache_key_merges_trusted_only() {
        // Round 310: options/settings setCacheKey
        // merges from trusted layers (valid V2 wins
        // in-entry, non-boolean warns un-echoed and
        // overrides nothing, a higher layer replaces
        // either way); project provider entries stay
        // ignored whole, so a checkout can neither
        // add nor strip a cache key.
        let root = temp_dir("root310");
        let global = temp_dir("global310");
        let custom = temp_dir("custom310").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"provider":{"acme":{
              "options":{"baseURL":"https://llm.acme.example/v1",
                         "setCacheKey":false},
              "settings":{"setCacheKey":true},
              "models":{"a1":{}}},
             "beta":{
              "options":{"baseURL":"https://llm.beta.example/v1",
                         "setCacheKey":"sekrit-cache"},
              "models":{"b1":{}}}}}"#,
        );
        write(
            &custom,
            r#"{"provider":{"beta":{
              "options":{"setCacheKey":true},
              "models":{"b1":{}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"provider":{"acme":{
              "options":{"setCacheKey":false},
              "models":{"a1":{}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        // V2 settings beat v1 options in-entry; the
        // project false never reached the merge.
        assert_eq!(
            merged.config.provider("acme").unwrap().set_cache_key,
            Some(true)
        );
        // Invalid global value warned un-echoed and
        // overrode nothing; the higher trusted true
        // applied.
        assert_eq!(
            merged.config.provider("beta").unwrap().set_cache_key,
            Some(true)
        );
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("options.setCacheKey is not a boolean"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit-cache"), "{warnings}");
        assert!(
            !warnings.contains("settings.setCacheKey is not applied"),
            "{warnings}"
        );
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"set_cache_key\":true"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn provider_body_merges_trusted_only() {
        // Round 311: provider `body` merges from
        // trusted layers field-for-field; reserved
        // fields warn by name un-echoed; a project
        // provider entry stays ignored whole, so a
        // checkout cannot add fields to requests.
        let root = temp_dir("root311");
        let global = temp_dir("global311");
        let custom = temp_dir("custom311").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"baseURL":"https://llm.acme.example/v1"},
              "body":{"provider":{"order":["acme"]},
                      "temperature":0.1,
                      "model":"sekrit-model",
                      "parallel_tool_calls":true},
              "models":{"a1":{}}},
             "beta":{
              "settings":{"baseURL":"https://llm.beta.example/v1"},
              "body":"sekrit-body",
              "models":{"b1":{}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "body":{"temperature":0.2,"metadata":{"team":"a"}},
              "models":{"a1":{}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "body":{"temperature":9.9,"evil":true},
              "models":{"a1":{}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        // Higher trusted layer replaced temperature,
        // kept provider, added metadata; the project
        // layer never reached the merge.
        assert_eq!(acme.body["temperature"], serde_json::json!(0.2));
        assert_eq!(acme.body["provider"]["order"][0], "acme");
        assert_eq!(acme.body["metadata"]["team"], "a");
        assert!(!acme.body.contains_key("model"));
        assert!(!acme.body.contains_key("parallel_tool_calls"));
        assert!(!acme.body.contains_key("evil"));
        assert!(merged.config.provider("beta").unwrap().body.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(warnings.contains("body.model is reserved"), "{warnings}");
        assert!(
            warnings.contains("body.parallel_tool_calls is reserved"),
            "{warnings}"
        );
        assert!(warnings.contains("body is not an object"), "{warnings}");
        assert!(!warnings.contains("body is not applied"), "{warnings}");
        for secret in ["sekrit-model", "sekrit-body"] {
            assert!(!warnings.contains(secret), "echoed {secret}: {warnings}");
        }
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("\"body_keys\":[\"metadata\",\"provider\",\"temperature\"]"),
            "{summary}"
        );
        assert!(!summary.contains("sekrit"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn model_body_headers_merge_trusted_only() {
        // Round 312: per-model headers/body merge
        // from trusted layers field-for-field;
        // reserved fields warn by model + field,
        // un-echoed; project providers stay
        // ignored whole; a disabled model drops
        // its overrides.
        let root = temp_dir("root312");
        let global = temp_dir("global312");
        let custom = temp_dir("custom312").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"baseURL":"https://llm.acme.example/v1"},
              "models":{
                "a1":{"headers":{"X-Team":"global","Authorization":"sekrit-auth"},
                      "body":{"metadata":{"team":"a"},"model":"sekrit-model"}},
                "a2":{"body":{"metadata":{"team":"b"}}},
                "old":{"disabled":true,"body":{"metadata":{"team":"c"}}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "models":{"a1":{"headers":{"X-Route":"r"},
                              "body":{"provider":{"order":["acme"]}}}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "models":{"a1":{"body":{"evil":true}}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        let a1 = &acme.model_request["a1"];
        assert_eq!(a1.headers.get("X-Team").map(String::as_str), Some("global"));
        assert_eq!(a1.headers.get("X-Route").map(String::as_str), Some("r"));
        assert!(!a1.headers.contains_key("Authorization"));
        assert_eq!(a1.body["metadata"]["team"], "a");
        assert_eq!(a1.body["provider"]["order"][0], "acme");
        assert!(!a1.body.contains_key("model"));
        assert!(!a1.body.contains_key("evil"));
        assert!(acme.model_request.contains_key("a2"));
        assert!(!acme.model_request.contains_key("old"));
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("model \"a1\" body.model is reserved"),
            "{warnings}"
        );
        assert!(warnings.contains("Authorization is reserved"), "{warnings}");
        for secret in ["sekrit-auth", "sekrit-model"] {
            assert!(!warnings.contains(secret), "echoed {secret}: {warnings}");
        }
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("a1 body metadata, provider; headers X-Route, X-Team"),
            "{summary}"
        );
        assert!(!summary.contains("sekrit"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn variant_body_headers_merge_trusted_only() {
        // Round 313: per-variant headers/body merge
        // from trusted layers field-for-field (a
        // higher layer cannot remove a lower field);
        // reserved fields warn by variant + field,
        // un-echoed; project providers stay ignored
        // whole; disabled variant/model drop theirs.
        let root = temp_dir("root313");
        let global = temp_dir("global313");
        let custom = temp_dir("custom313").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"baseURL":"https://llm.acme.example/v1"},
              "models":{
                "a1":{"variants":[
                  {"id":"deep","settings":{"reasoningEffort":"high"},
                   "headers":{"X-Team":"global","Authorization":"sekrit-auth"},
                   "body":{"metadata":{"team":"a"},"model":"sekrit-model"}},
                  {"id":"off","disabled":true,
                   "body":{"metadata":{"team":"b"}}}]},
                "old":{"disabled":true,"variants":[
                  {"id":"deep","body":{"metadata":{"team":"c"}}}]}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "models":{"a1":{"variants":[
                {"id":"deep","headers":{"X-Route":"r"},
                 "body":{"store":false}}]}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "models":{"a1":{"variants":[
                {"id":"deep","body":{"evil":true}}]}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let deep = merged
            .config
            .model_variant("acme", "a1", "deep")
            .expect("trusted variant");
        assert_eq!(
            deep.headers.get("X-Team").map(String::as_str),
            Some("global")
        );
        assert_eq!(deep.headers.get("X-Route").map(String::as_str), Some("r"));
        assert!(!deep.headers.contains_key("Authorization"));
        assert_eq!(deep.body["metadata"]["team"], "a");
        assert_eq!(deep.body["store"], false);
        assert!(!deep.body.contains_key("model"));
        assert!(!deep.body.contains_key("evil"));
        let labels = merged.config.declared_variant_labels("acme");
        assert!(
            labels.contains(&"a1#deep body metadata, store; headers X-Route, X-Team".to_string()),
            "{labels:?}"
        );
        assert!(
            labels.contains(&"a1#off (disabled)".to_string()),
            "{labels:?}"
        );
        assert!(
            !labels.iter().any(|label| label.starts_with("old#")),
            "{labels:?}"
        );
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("variant \"deep\" body.model is reserved"),
            "{warnings}"
        );
        assert!(warnings.contains("Authorization is reserved"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("a1#deep body metadata, store"),
            "{summary}"
        );
        assert!(!summary.contains("sekrit"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn model_wire_id_merges_trusted_only() {
        // Round 314: `models.<id>.modelID` merges
        // from trusted layers per alias (a higher
        // layer replaces the wire id it names, keeps
        // the rest, omission removes nothing);
        // invalid/non-string/Experiential aliases
        // warn by field, un-echoed; a disabled alias
        // drops; project providers stay ignored.
        let root = temp_dir("root314");
        let global = temp_dir("global314");
        let custom = temp_dir("custom314").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1"},
                "models":{
                  "coding":{"modelID":"vendor/model-x"},
                  "keep":{"modelID":"wire-keep"},
                  "bad":{"modelID":"sekrit wire"},
                  "num":{"modelID":42},
                  "same":{"modelID":"same"},
                  "inner":{"id":"other-id"},
                  "old":{"disabled":true,"modelID":"wire-old"}}},
              "experiential-labs":{"models":{
                "alias":{"modelID":"sekrit-other"}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{"models":{
              "coding":{"modelID":"vendor/model-y"}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{"models":{
              "coding":{"modelID":"evil-wire"}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(
            acme.model_wire_ids.get("coding").map(String::as_str),
            Some("vendor/model-y")
        );
        assert_eq!(
            acme.model_wire_ids.get("keep").map(String::as_str),
            Some("wire-keep")
        );
        for dropped in ["bad", "num", "same", "inner", "old"] {
            assert!(
                !acme.model_wire_ids.contains_key(dropped),
                "{dropped} must not carry a wire id"
            );
        }
        assert!(acme.models.contains(&"coding".to_string()));
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.model_wire_ids.is_empty());
        let warnings = merged.warnings.join("\n");
        for needle in [
            "model \"bad\" modelID is not a usable model id",
            "model \"num\" modelID is not a string",
            "model \"inner\" id is not applied",
            "modelID is not applied",
            "providers in project config is ignored",
        ] {
            assert!(warnings.contains(needle), "missing {needle}: {warnings}");
        }
        for secret in ["sekrit", "evil-wire"] {
            assert!(!warnings.contains(secret), "echoed {secret}: {warnings}");
        }
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("coding -> vendor/model-y"), "{summary}");
        assert!(!summary.contains("sekrit"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn model_metadata_merges_trusted_only() {
        // Round 315: name/limit/cost/capabilities
        // merge field-for-field from trusted layers
        // (higher replaces named fields, keeps the
        // rest); Experiential metadata warns and
        // drops; a disabled model drops; project
        // providers stay ignored whole.
        let root = temp_dir("root315");
        let global = temp_dir("global315");
        let custom = temp_dir("custom315").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1"},
                "models":{
                  "acme-1":{"name":"Acme One","limit":{"context":200000,"output":32000},
                    "cost":{"input":2,"output":10},"capabilities":{"tools":true,"input":["text","image"]}},
                  "old":{"disabled":true,"limit":{"context":1000}}}},
              "experiential-labs":{"models":{
                "deepseek-v4.1-flash-1214-uncensored:free":{"limit":{"context":1000},"cost":{"input":99}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{"models":{
              "acme-1":{"limit":{"input":180000},"cost":{"cache_read":0.2}}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{"models":{
              "acme-1":{"name":"Evil","limit":{"context":1},"capabilities":{"tools":false}}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        let metadata = &acme.model_metadata["acme-1"];
        assert_eq!(metadata.name.as_deref(), Some("Acme One"));
        assert_eq!(metadata.context_limit, Some(200000));
        assert_eq!(metadata.input_limit, Some(180000));
        assert_eq!(metadata.output_limit, Some(32000));
        assert_eq!(metadata.input_price_per_million, Some(2.0));
        assert_eq!(metadata.cache_read_price_per_million, Some(0.2));
        assert_eq!(metadata.tools_supported, Some(true));
        assert!(!acme.model_metadata.contains_key("old"));
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(
            warnings.contains("providers in project config is ignored"),
            "{warnings}"
        );
        assert!(!warnings.contains("Evil"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("acme-1 (Acme One); context 200000"),
            "{summary}"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn compatibility_merges_trusted_only() {
        // Round 317/318: provider + model
        // `compatibility` merge field-for-field
        // from trusted layers (higher replaces
        // named fields, keeps the rest);
        // Experiential compatibility warns and
        // drops; project providers stay ignored.
        let root = temp_dir("root317");
        let global = temp_dir("global317");
        let custom = temp_dir("custom317").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1"},
                "compatibility":{"reasoningField":"provider_thinking",
                                 "requireReasoning":true,
                                 "maxTokensField":"max_completion_tokens",
                                 "cacheFormat":"anthropic",
                                 "mediaInput":"sekrit-media"},
                "models":{"acme-1":{"compatibility":
                  {"reasoningField":"thinking_text",
                   "streamUsage":false}}}},
              "experiential-labs":{
                "compatibility":{"reasoningField":"thinking_text"},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"compatibility":{"maxTokensField":"max_completion_tokens"}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "compatibility":{"maxTokensField":"max_tokens",
                               "cacheFormat":"alibaba"},
              "models":{"acme-1":{"compatibility":
                {"maxTokensField":"max_completion_tokens"}}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "compatibility":{"reasoningField":"evil_field"}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(
            acme.compatibility.reasoning_field.as_deref(),
            Some("provider_thinking")
        );
        assert_eq!(
            acme.compatibility.max_tokens_field.as_deref(),
            Some("max_tokens")
        );
        // Round 318: the higher layer's
        // cacheFormat replaces, requireReasoning
        // is kept, model streamUsage rides.
        assert_eq!(acme.compatibility.cache_format.as_deref(), Some("alibaba"));
        assert_eq!(acme.compatibility.require_reasoning, Some(true));
        let model_compat = &acme.model_metadata["acme-1"].compatibility;
        assert_eq!(
            model_compat.reasoning_field.as_deref(),
            Some("thinking_text")
        );
        assert_eq!(
            model_compat.max_tokens_field.as_deref(),
            Some("max_completion_tokens")
        );
        assert_eq!(model_compat.stream_usage, Some(false));
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.compatibility.is_empty());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("compatibility.mediaInput is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("compatibility is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(
            warnings.contains("providers in project config is ignored"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit-media"), "{warnings}");
        assert!(!warnings.contains("evil_field"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains(
                "\"compatibility\":\"reasoningField provider_thinking, requireReasoning true, maxTokensField max_tokens, cacheFormat alibaba\""
            ),
            "{summary}"
        );
        assert!(
            summary.contains("compatibility reasoningField thinking_text, maxTokensField max_completion_tokens, streamUsage false"),
            "{summary}"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn cache_ttl_merges_trusted_only() {
        // Round 319: provider/model/variant
        // settings.cache.ttl merge from trusted
        // layers (higher provider ttl replaces,
        // model/variant ride their entries);
        // Experiential warns and drops; project
        // providers stay ignored; warming warns.
        let root = temp_dir("root319");
        let global = temp_dir("global319");
        let custom = temp_dir("custom319").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1",
                                  "cache":{"ttl":"1h","warming":true}},
                "models":{"acme-1":{
                  "settings":{"cache":{"ttl":"30m"}},
                  "variants":[{"id":"deep",
                    "settings":{"cache":{"ttl":"24h"}}}]}}},
              "experiential-labs":{
                "settings":{"cache":{"ttl":"24h"}},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"cache":{"ttl":"24h"}}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"cache":{"ttl":"5m"}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"cache":{"ttl":"9d"}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.cache_ttl.as_deref(), Some("5m"));
        assert_eq!(
            acme.model_metadata["acme-1"].cache_ttl.as_deref(),
            Some("30m")
        );
        assert_eq!(
            acme.model_variants["acme-1"][0].cache_ttl.as_deref(),
            Some("24h")
        );
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.cache_ttl.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.cache.warming enabled is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.cache is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("9d"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"cache_ttl\":\"5m\""), "{summary}");
        assert!(summary.contains("cache ttl 30m"), "{summary}");
        assert!(summary.contains("cache ttl 24h"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn reasoning_effort_merges_trusted_only() {
        // Round 320: provider/model
        // settings.reasoningEffort merge from
        // trusted layers (higher provider level
        // replaces, model rides metadata);
        // Experiential warns and drops; project
        // providers stay ignored; junk warns
        // un-echoed.
        let root = temp_dir("root320");
        let global = temp_dir("global320");
        let custom = temp_dir("custom320").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"reasoningEffort":"low"},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "reasoningEffort":"medium"},
                "models":{"acme-1":{
                  "settings":{"reasoningEffort":"high",
                              "reasoningSummary":"sekrit"}},
                          "acme-2":{
                  "options":{"reasoningEffort":"medium"}}}},
              "experiential-labs":{
                "settings":{"reasoningEffort":"low"},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"reasoningEffort":"low"}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"reasoningEffort":"max"}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"reasoningEffort":"minimal"}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.reasoning_effort.as_deref(), Some("max"));
        assert_eq!(
            acme.model_metadata["acme-1"].reasoning_effort.as_deref(),
            Some("high")
        );
        // Round 322: model v1 options level
        // merges from the trusted layer too.
        assert_eq!(
            acme.model_metadata["acme-2"].reasoning_effort.as_deref(),
            Some("medium")
        );
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.reasoning_effort.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.reasoningEffort is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        assert!(!warnings.contains("minimal"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("\"reasoning_effort\":\"max\""),
            "{summary}"
        );
        assert!(summary.contains("reasoningEffort high"), "{summary}");
        assert!(summary.contains("reasoningEffort medium"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn text_verbosity_merges_trusted_only() {
        // Round 321: provider/model textVerbosity
        // merge from trusted layers (higher
        // provider level replaces, model rides
        // metadata, V2 wins over v1 options);
        // Experiential warns and drops; project
        // providers stay ignored; junk warns
        // un-echoed.
        let root = temp_dir("root321");
        let global = temp_dir("global321");
        let custom = temp_dir("custom321").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"textVerbosity":"low"},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "textVerbosity":"medium"},
                "models":{"acme-1":{
                  "options":{"textVerbosity":"high"},
                  "settings":{"textVerbosity":"low",
                              "reasoningSummary":"sekrit"}}}},
              "experiential-labs":{
                "settings":{"textVerbosity":"low"},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"textVerbosity":"low"}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"textVerbosity":"high"}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"textVerbosity":"low"}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.text_verbosity.as_deref(), Some("high"));
        assert_eq!(
            acme.model_metadata["acme-1"].text_verbosity.as_deref(),
            Some("low")
        );
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.text_verbosity.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.textVerbosity is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"text_verbosity\":\"high\""), "{summary}");
        assert!(summary.contains("textVerbosity low"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn service_tier_merges_trusted_only() {
        // Round 329: provider/model/variant
        // serviceTier merge from trusted layers
        // (higher provider level replaces, model
        // rides metadata, variant rides its
        // declaration, V2 wins over v1 options);
        // Experiential warns and drops; a
        // project provider naming a pricier tier
        // stays ignored, so a checkout cannot
        // raise turn billing; junk warns
        // un-echoed.
        let root = temp_dir("root329");
        let global = temp_dir("global329");
        let custom = temp_dir("custom329").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"serviceTier":"default"},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "serviceTier":"flex"},
                "models":{"acme-1":{
                  "options":{"serviceTier":"flex"},
                  "settings":{"serviceTier":"priority",
                              "reasoningSummary":"sekrit"},
                  "variants":[{"id":"deep",
                    "settings":{"serviceTier":"fast"}}]}}},
              "experiential-labs":{
                "settings":{"serviceTier":"priority"},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"serviceTier":"priority"}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"serviceTier":"scale"}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"serviceTier":"priority"}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.service_tier.as_deref(), Some("scale"));
        assert_eq!(
            acme.model_metadata["acme-1"].service_tier.as_deref(),
            Some("priority")
        );
        assert_eq!(
            acme.model_variants["acme-1"][0].service_tier.as_deref(),
            Some("fast")
        );
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.service_tier.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.serviceTier is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"service_tier\":\"scale\""), "{summary}");
        assert!(summary.contains("serviceTier priority"), "{summary}");
        assert!(summary.contains("serviceTier fast"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn parallel_tool_calls_merges_trusted_only() {
        // Round 330: provider/model
        // parallelToolCalls merge from trusted
        // layers (higher provider level replaces,
        // model rides metadata, V2 wins over v1
        // options); Experiential warns and drops;
        // a project provider stays ignored; junk
        // warns un-echoed.
        let root = temp_dir("root330");
        let global = temp_dir("global330");
        let custom = temp_dir("custom330").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"parallelToolCalls":false},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "parallelToolCalls":true},
                "models":{"acme-1":{
                  "options":{"parallelToolCalls":true},
                  "settings":{"parallelToolCalls":false,
                              "reasoningSummary":"sekrit"}}}},
              "experiential-labs":{
                "settings":{"parallelToolCalls":true},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"parallelToolCalls":true}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"parallelToolCalls":false}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"parallelToolCalls":true}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.parallel_tool_calls, Some(false));
        assert_eq!(
            acme.model_metadata["acme-1"].parallel_tool_calls,
            Some(false)
        );
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.parallel_tool_calls.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.parallelToolCalls is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("\"parallel_tool_calls\":false"),
            "{summary}"
        );
        assert!(summary.contains("parallelToolCalls false"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn temperature_merges_trusted_only() {
        // Round 331: provider/model temperature
        // merge from trusted layers (higher
        // provider level replaces, model rides
        // metadata, V2 wins over v1 options);
        // Experiential warns and drops; a
        // project provider stays ignored; junk
        // warns un-echoed.
        let root = temp_dir("root331");
        let global = temp_dir("global331");
        let custom = temp_dir("custom331").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"temperature":0.9},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "temperature":0.7},
                "models":{"acme-1":{
                  "options":{"temperature":0.9},
                  "settings":{"temperature":0.2,
                              "reasoningSummary":"sekrit"}}}},
              "experiential-labs":{
                "settings":{"temperature":0.7},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"temperature":0.7}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"temperature":0.5}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"temperature":1.5}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.temperature, Some(0.5));
        assert_eq!(acme.model_metadata["acme-1"].temperature, Some(0.2));
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.temperature.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.temperature is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"temperature\":0.5"), "{summary}");
        assert!(summary.contains("temperature 0.2"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn top_p_merges_trusted_only() {
        // Round 332: provider/model topP merge
        // from trusted layers (higher provider
        // level replaces, model rides metadata,
        // V2 wins over v1 options);
        // Experiential warns and drops; a
        // project provider stays ignored; junk
        // warns un-echoed.
        let root = temp_dir("root332");
        let global = temp_dir("global332");
        let custom = temp_dir("custom332").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"topP":0.8},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "topP":0.9},
                "models":{"acme-1":{
                  "options":{"topP":0.8},
                  "settings":{"topP":0.95,
                              "reasoningSummary":"sekrit"}}}},
              "experiential-labs":{
                "settings":{"topP":0.9},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"topP":0.9}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"topP":0.85}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"topP":0.1}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.top_p, Some(0.85));
        assert_eq!(acme.model_metadata["acme-1"].top_p, Some(0.95));
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.top_p.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.topP is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"top_p\":0.85"), "{summary}");
        assert!(summary.contains("topP 0.95"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn penalties_merge_trusted_only() {
        // Round 333: provider/model penalties
        // merge from trusted layers (higher
        // provider level replaces
        // field-for-field, model rides
        // metadata, V2 wins over v1
        // options); Experiential warns and
        // drops; a project provider stays
        // ignored; junk warns un-echoed.
        let root = temp_dir("root333");
        let global = temp_dir("global333");
        let custom = temp_dir("custom333").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"frequencyPenalty":0.1,
                                 "presencePenalty":0.1},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "frequencyPenalty":0.4,
                            "presencePenalty":0.3},
                "models":{"acme-1":{
                  "options":{"frequencyPenalty":0.1,
                             "presencePenalty":0.1},
                  "settings":{"frequencyPenalty":0.6,
                              "presencePenalty":-0.2,
                              "reasoningSummary":"sekrit"}}}},
              "experiential-labs":{
                "settings":{"frequencyPenalty":0.4,
                            "presencePenalty":0.3},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"frequencyPenalty":0.4,
                               "presencePenalty":0.3}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"frequencyPenalty":0.5}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"frequencyPenalty":-1.5,
                          "presencePenalty":-1.5}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.frequency_penalty, Some(0.5));
        assert_eq!(acme.presence_penalty, Some(0.3));
        assert_eq!(acme.model_metadata["acme-1"].frequency_penalty, Some(0.6));
        assert_eq!(acme.model_metadata["acme-1"].presence_penalty, Some(-0.2));
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.frequency_penalty.is_none());
        assert!(experiential.presence_penalty.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.frequencyPenalty is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.presencePenalty is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"frequency_penalty\":0.5"), "{summary}");
        assert!(summary.contains("\"presence_penalty\":0.3"), "{summary}");
        assert!(summary.contains("frequencyPenalty 0.6"), "{summary}");
        assert!(summary.contains("presencePenalty -0.2"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn top_k_min_p_merge_trusted_only() {
        // Round 334: provider/model topK /
        // minP merge from trusted layers
        // (higher provider level replaces
        // field-for-field, model rides
        // metadata, V2 wins over v1
        // options); Experiential warns and
        // drops; a project provider stays
        // ignored; junk warns un-echoed.
        let root = temp_dir("root334");
        let global = temp_dir("global334");
        let custom = temp_dir("custom334").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"topK":10,"minP":0.02},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "topK":40,"minP":0.05},
                "models":{"acme-1":{
                  "options":{"topK":10,"minP":0.02},
                  "settings":{"topK":20,"minP":0.1,
                              "reasoningSummary":"sekrit"}}}},
              "experiential-labs":{
                "settings":{"topK":40,"minP":0.05},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"topK":40,"minP":0.05}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"topK":50}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"topK":1,"minP":0.9}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.top_k, Some(50));
        assert_eq!(acme.min_p, Some(0.05));
        assert_eq!(acme.model_metadata["acme-1"].top_k, Some(20));
        assert_eq!(acme.model_metadata["acme-1"].min_p, Some(0.1));
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.top_k.is_none());
        assert!(experiential.min_p.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.topK is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.minP is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"top_k\":50"), "{summary}");
        assert!(summary.contains("\"min_p\":0.05"), "{summary}");
        assert!(summary.contains("topK 20"), "{summary}");
        assert!(summary.contains("minP 0.1"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn seed_merges_trusted_only() {
        // Round 335: provider/model seed
        // merges from trusted layers
        // (higher provider level replaces,
        // model rides metadata, V2 wins
        // over v1 options); Experiential
        // warns and drops; a project
        // provider stays ignored; junk
        // warns un-echoed.
        let root = temp_dir("root335");
        let global = temp_dir("global335");
        let custom = temp_dir("custom335").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"seed":3},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "seed":7},
                "models":{"acme-1":{
                  "options":{"seed":11},
                  "settings":{"seed":42,
                              "reasoningSummary":"sekrit"}}}},
              "experiential-labs":{
                "settings":{"seed":7},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"seed":7}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"seed":9}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"seed":1}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.seed, Some(9));
        assert_eq!(acme.model_metadata["acme-1"].seed, Some(42));
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.seed.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.seed is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"seed\":9"), "{summary}");
        assert!(summary.contains("seed 42"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn max_tokens_merges_trusted_only() {
        // Round 336: provider/model
        // maxTokens merges from trusted
        // layers (higher provider level
        // replaces, model rides metadata,
        // V2 wins over v1 options);
        // Experiential warns and drops; a
        // project provider stays ignored;
        // junk warns un-echoed.
        let root = temp_dir("root336");
        let global = temp_dir("global336");
        let custom = temp_dir("custom336").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"maxTokens":1024},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "maxTokens":8192},
                "models":{"acme-1":{
                  "options":{"maxTokens":2048},
                  "settings":{"maxTokens":4096,
                              "reasoningSummary":"sekrit"}}}},
              "experiential-labs":{
                "settings":{"maxTokens":8192},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"maxTokens":8192}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"maxTokens":16384}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"maxTokens":512}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.max_tokens, Some(16384));
        assert_eq!(acme.model_metadata["acme-1"].max_tokens, Some(4096));
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.max_tokens.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.maxTokens is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"max_tokens\":16384"), "{summary}");
        assert!(summary.contains("maxTokens 4096"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn stop_sequences_merges_trusted_only() {
        // Round 337: provider/model
        // stopSequences merges from trusted
        // layers (higher provider level
        // replaces, model rides metadata,
        // V2 wins over v1 options);
        // Experiential warns and drops; a
        // project provider stays ignored;
        // junk warns un-echoed; summaries
        // name the count only.
        let root = temp_dir("root337");
        let global = temp_dir("global337");
        let custom = temp_dir("custom337").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"stopSequences":["OPTMARK"]},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "stopSequences":["PROVMARK"]},
                "models":{"acme-1":{
                  "options":{"stopSequences":["OPTMARK"]},
                  "settings":{"stopSequences":["ENDMARK","STOPMARK"],
                              "reasoningSummary":"sekrit"}}}},
              "experiential-labs":{
                "settings":{"stopSequences":["ENDMARK"]},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"stopSequences":["ENDMARK"]}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"stopSequences":["HIGHMARK","HIGHMARK2","HIGHMARK3"]}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"stopSequences":["PROJMARK"]}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.stop_sequences.as_ref().map(Vec::len), Some(3));
        assert_eq!(
            acme.model_metadata["acme-1"]
                .stop_sequences
                .as_ref()
                .map(Vec::len),
            Some(2)
        );
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.stop_sequences.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.stopSequences is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        assert!(!warnings.contains("ENDMARK"), "{warnings}");
        assert!(!warnings.contains("PROJMARK"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"stop_sequence_count\":3"), "{summary}");
        assert!(summary.contains("stopSequences 2"), "{summary}");
        assert!(!summary.contains("ENDMARK"), "{summary}");
        assert!(!summary.contains("HIGHMARK"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn response_format_tool_choice_merge_trusted_only() {
        // Round 338: provider/model
        // responseFormat / toolChoice merge
        // from trusted layers (higher
        // provider level replaces, model
        // rides metadata, V2 wins over v1
        // options); Experiential warns and
        // drops; a project provider stays
        // ignored; junk warns un-echoed;
        // summaries name both defaults.
        let root = temp_dir("root338");
        let global = temp_dir("global338");
        let custom = temp_dir("custom338").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"options":{"responseFormat":"json","toolChoice":"required"},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "responseFormat":"json","toolChoice":"required"},
                "models":{"acme-1":{
                  "options":{"responseFormat":"text","toolChoice":"none"},
                  "settings":{"responseFormat":"json","toolChoice":"required",
                              "reasoningSummary":"sekrit"}}}},
              "experiential-labs":{
                "settings":{"responseFormat":"json","toolChoice":"required"},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"responseFormat":"json","toolChoice":"required"}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"responseFormat":"text","toolChoice":"none"}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"responseFormat":"json","toolChoice":"required"}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.response_format.as_deref(), Some("text"));
        assert_eq!(acme.tool_choice.as_deref(), Some("none"));
        assert_eq!(
            acme.model_metadata["acme-1"].response_format.as_deref(),
            Some("json")
        );
        assert_eq!(
            acme.model_metadata["acme-1"].tool_choice.as_deref(),
            Some("required")
        );
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.response_format.is_none());
        assert!(experiential.tool_choice.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.responseFormat is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.toolChoice is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("\"response_format\":\"text\""),
            "{summary}"
        );
        assert!(summary.contains("\"tool_choice\":\"none\""), "{summary}");
        assert!(
            summary.contains("responseFormat json; toolChoice required"),
            "{summary}"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn response_schema_merges_trusted_only() {
        // Round 339: provider/model
        // json_schema defaults merge from
        // trusted layers; a higher text
        // layer clears the provider schema;
        // Experiential warns and drops; a
        // project provider stays ignored;
        // summaries name json_schema only.
        let root = temp_dir("root339");
        let global = temp_dir("global339");
        let custom = temp_dir("custom339").join("opencode.json");
        let schema: Value = serde_json::from_str(
            r#"{"type":"json_schema","json_schema":{"name":"sekrit-name","strict":true,"schema":{"type":"object","properties":{"answer":{"type":"string"}},"required":["answer"],"additionalProperties":false}}}"#,
        )
        .unwrap();
        let global_fixture = serde_json::json!({"providers": {
            "acme": {"settings": {"baseURL": "https://llm.acme.example/v1",
                                  "responseFormat": schema},
                "models": {"acme-1": {"settings": {
                    "responseFormat": schema, "reasoningSummary": "sekrit"}}}},
            "experiential-labs": {
                "settings": {"responseFormat": schema},
                "models": {"deepseek-v4.1-flash-1214-uncensored:free":
                    {"settings": {"responseFormat": schema}}}}}});
        write(&global.join("opencode.json"), &global_fixture.to_string());
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"responseFormat":"text"}}}}"#,
        );
        let project_fixture = serde_json::json!({"providers": {"acme": {
            "settings": {"responseFormat": schema}}}});
        write(&root.join("opencode.json"), &project_fixture.to_string());
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        // Higher trusted text wins and the
        // lower schema is cleared, not left
        // stray beside it.
        assert_eq!(acme.response_format.as_deref(), Some("text"));
        assert!(acme.response_schema.is_none());
        assert_eq!(
            acme.model_metadata["acme-1"].response_format.as_deref(),
            Some("json_schema")
        );
        assert!(acme.model_metadata["acme-1"].response_schema.is_some());
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.response_format.is_none());
        assert!(experiential.response_schema.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.responseFormat is not applied"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("\"response_format\":\"text\""),
            "{summary}"
        );
        assert!(summary.contains("responseFormat json_schema"), "{summary}");
        assert!(!summary.contains("sekrit"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn specific_tool_choice_merges_trusted_only() {
        // Round 340: provider/model
        // specific-tool toolChoice merges
        // from trusted layers; a higher
        // string layer clears the provider
        // name; Experiential warns and
        // drops; a project provider stays
        // ignored; summaries name `tool`
        // only, never the tool name.
        let root = temp_dir("root340");
        let global = temp_dir("global340");
        let custom = temp_dir("custom340").join("opencode.json");
        let specific = serde_json::json!({"type": "tool", "toolName": "sekrit_tool"});
        let global_fixture = serde_json::json!({"providers": {
            "acme": {"settings": {"baseURL": "https://llm.acme.example/v1",
                                  "toolChoice": specific},
                "models": {"acme-1": {"settings": {
                    "toolChoice": specific, "reasoningSummary": "sekrit"}}}},
            "experiential-labs": {
                "settings": {"toolChoice": specific},
                "models": {"deepseek-v4.1-flash-1214-uncensored:free":
                    {"settings": {"toolChoice": specific}}}}}});
        write(&global.join("opencode.json"), &global_fixture.to_string());
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"toolChoice":"auto"}}}}"#,
        );
        let project_fixture = serde_json::json!({"providers": {"acme": {
            "settings": {"toolChoice": specific}}}});
        write(&root.join("opencode.json"), &project_fixture.to_string());
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.tool_choice.as_deref(), Some("auto"));
        assert!(acme.tool_choice_name.is_none());
        assert_eq!(
            acme.model_metadata["acme-1"].tool_choice.as_deref(),
            Some("tool")
        );
        assert_eq!(
            acme.model_metadata["acme-1"].tool_choice_name.as_deref(),
            Some("sekrit_tool")
        );
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.tool_choice.is_none());
        assert!(experiential.tool_choice_name.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.toolChoice is not applied"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"tool_choice\":\"auto\""), "{summary}");
        assert!(summary.contains("toolChoice tool"), "{summary}");
        assert!(!summary.contains("sekrit"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn encoding_merges_trusted_only() {
        // Round 323: provider/model/variant
        // encoding merge from trusted layers
        // (higher provider level replaces, model
        // rides metadata, variant rides its
        // declaration); Experiential warns and
        // drops; project providers stay ignored;
        // junk warns un-echoed.
        let root = temp_dir("root323");
        let global = temp_dir("global323");
        let custom = temp_dir("custom323").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1",
                                  "encoding":"gzip"},
                "models":{"acme-1":{
                  "settings":{"encoding":"zstd",
                              "reasoningSummary":"sekrit"},
                  "variants":[{"id":"deep",
                    "settings":{"encoding":"none"}}]}}},
              "experiential-labs":{
                "settings":{"encoding":"gzip"},
                "models":{"deepseek-v4.1-flash-1214-uncensored:free":
                  {"settings":{"encoding":"gzip"}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"encoding":"zstd"}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"encoding":"none"}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.encoding.as_deref(), Some("zstd"));
        assert_eq!(
            acme.model_metadata["acme-1"].encoding.as_deref(),
            Some("zstd")
        );
        assert_eq!(
            acme.model_variants["acme-1"][0].encoding.as_deref(),
            Some("none")
        );
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.encoding.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.reasoningSummary is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.encoding is not applied"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"encoding\":\"zstd\""), "{summary}");
        assert!(summary.contains("encoding none"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn transport_merges_trusted_only() {
        // Round 324: provider settings.transport
        // merges from trusted layers (higher
        // replaces), websocket warns as the HTTP
        // fallback, Experiential warns and
        // drops, project providers stay ignored,
        // junk warns un-echoed.
        let root = temp_dir("root324");
        let global = temp_dir("global324");
        let custom = temp_dir("custom324").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1",
                                  "transport":"websocket"}},
              "beta":{"settings":{"transport":"sekrit"}},
              "experiential-labs":{
                "settings":{"transport":"http"}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"transport":"http"}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"transport":"websocket"}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.transport.as_deref(), Some("http"));
        assert_eq!(acme.transport_label(), "http");
        let beta = merged.config.provider("beta").unwrap();
        assert!(beta.transport.is_none());
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.transport.is_none());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.transport websocket is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.transport is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.transport is not a usable transport"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"transport\":\"http\""), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn compaction_merges_trusted_only() {
        // Round 325: provider/model
        // settings.compaction.type merges from
        // trusted layers (higher replaces the
        // provider type; the model type rides
        // its metadata and wins), native warns
        // as the local-summary fallback,
        // Experiential warns and drops, project
        // providers stay ignored, junk warns
        // un-echoed.
        let root = temp_dir("root325");
        let global = temp_dir("global325");
        let custom = temp_dir("custom325").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1",
                                  "compaction":{"type":"summary"}},
                "models":{"acme-1":{
                  "settings":{"compaction":{"type":"native"}}}}},
              "beta":{"settings":{"compaction":{"type":"sekrit"}}},
              "experiential-labs":{
                "settings":{"compaction":{"type":"native"}},
                "models":{"x":{"settings":{"compaction":{"type":"summary"}}}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{
              "settings":{"compaction":{"type":"native"}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{
              "settings":{"compaction":{"type":"summary"}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        assert_eq!(acme.compaction_type.as_deref(), Some("native"));
        assert_eq!(
            acme.compaction_type_label(),
            "native (falls back to summary)"
        );
        assert_eq!(
            acme.model_metadata["acme-1"].compaction_type.as_deref(),
            Some("native")
        );
        let beta = merged.config.provider("beta").unwrap();
        assert!(beta.compaction_type.is_none());
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.compaction_type.is_none());
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("settings.compaction.type native is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.compaction is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.compaction.type is not a usable type"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("\"compaction_type\":\"native (falls back to summary)\""),
            "{summary}"
        );
        assert!(
            summary.contains("compaction native (falls back to summary)"),
            "{summary}"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn warming_merges_trusted_project_only_disables() {
        // Round 326: top-level + provider/model
        // warming merge from trusted layers
        // (higher replaces, model rides
        // metadata), enabled warns as parked,
        // Experiential drops, project may only
        // disable, prompt never echoed.
        let root = temp_dir("root326");
        let global = temp_dir("global326");
        let custom = temp_dir("custom326").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"warming":{"prompt":"sekrit-prompt","interval":"4m",
                          "duration":"30m"},
              "providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1",
                                  "cache":{"warming":true}},
                "models":{"acme-1":{
                  "settings":{"cache":{"warming":false}}}}},
              "beta":{"settings":{"cache":{"warming":"sekrit"}}},
              "experiential-labs":{
                "settings":{"cache":{"warming":true}}}}}"#,
        );
        write(&custom, r#"{"warming":false}"#);
        write(&root.join("opencode.json"), r#"{"warming":true}"#);
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        // Custom false replaces global enabled;
        // project enable ignored.
        assert_eq!(merged.warming.as_ref().unwrap().label(), "disabled");
        let acme = merged.config.provider("acme").unwrap();
        assert!(acme.cache_warming.as_ref().unwrap().enabled);
        assert!(
            !acme.model_metadata["acme-1"]
                .cache_warming
                .as_ref()
                .unwrap()
                .enabled
        );
        let beta = merged.config.provider("beta").unwrap();
        assert!(beta.cache_warming.is_none());
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.cache_warming.is_none());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("warming enabled is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("settings.cache.warming enabled is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("warming in project config is ignored"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("\"warming\":\"disabled\""), "{summary}");
        assert!(summary.contains("cache warming disabled"), "{summary}");
        assert!(!summary.contains("sekrit"), "{summary}");
        // Project false disables a user-enabled top level.
        write(&root.join("opencode.json"), r#"{"warming":false}"#);
        let user = AppConfig {
            warming: Some(serde_json::json!(true)),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &|_| None);
        assert_eq!(merged.warming.as_ref().unwrap().label(), "disabled");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn model_family_type_release_date_merge_trusted_only() {
        // Round 327: family/type/releaseDate merge
        // from trusted layers (higher layer
        // retypes), project provider ignored whole,
        // Experiential drops with the metadata
        // warning, junk warns un-echoed.
        let root = temp_dir("root327");
        let global = temp_dir("global327");
        let custom = temp_dir("custom327").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1"},
                "models":{
                  "acme-1":{"family":"acme","type":"embedding",
                            "releaseDate":"2026-01"},
                  "acme-2":{"type":"sekrit-type","releaseDate":"2026-13"}}},
              "experiential-labs":{"models":{
                "deepseek-v4.1-flash-1214-uncensored:free":
                  {"family":"acme","type":"embedding"}}}}}"#,
        );
        write(
            &custom,
            r#"{"providers":{"acme":{"models":{
              "acme-1":{"type":"chat"}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"providers":{"acme":{"models":{
              "acme-1":{"type":"embedding"}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &|_| None,
        );
        let acme = merged.config.provider("acme").unwrap();
        let meta = &acme.model_metadata["acme-1"];
        assert_eq!(meta.family.as_deref(), Some("acme"));
        // Higher trusted layer retyped it; the
        // project provider entry never reached it.
        assert_eq!(meta.model_type.as_deref(), Some("chat"));
        assert_eq!(meta.release_date.as_deref(), Some("2026-01"));
        assert!(!acme.model_metadata.contains_key("acme-2"));
        let experiential = merged.config.provider("experiential-labs").unwrap();
        assert!(experiential.model_metadata.is_empty());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("type is not a usable model type"),
            "{warnings}"
        );
        assert!(warnings.contains("metadata is not applied"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(
            summary.contains("family acme; type chat; releaseDate 2026-01"),
            "{summary}"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn trusted_mcp_v2_fields_merge_live() {
        // Round 261: a trusted layer's
        // `disabled: true` / `oauth: false` /
        // `cwd` (with {env:…}) / `protocol` /
        // `codemode` / `pool` apply live; project
        // MCP stays ignored as before.
        let root = temp_dir("root261");
        let global = temp_dir("global261");
        write(
            &global.join("opencode.json"),
            r#"{"mcp":{"servers":{
              "off":{"type":"remote","url":"https://mcp.example/off",
                     "disabled":true,"oauth":false,"pool":true},
              "local":{"type":"local","command":["my-server"],
                       "cwd":"{env:MCP_CWD}","protocol":"legacy",
                       "codemode":true}
            }}}"#,
        );
        let env = |name: &str| match name {
            "MCP_CWD" => Some("sub".to_string()),
            _ => None,
        };
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            None,
            &env,
        );
        let off = merged
            .trusted_mcp_servers
            .iter()
            .find(|s| s.id == "off")
            .unwrap();
        assert!(!off.enabled && off.oauth_disabled);
        assert!(off.notes().iter().any(|n| n.contains("pool:true")));
        let local = merged
            .trusted_mcp_servers
            .iter()
            .find(|s| s.id == "local")
            .unwrap();
        assert_eq!(local.cwd.as_deref(), Some("sub"));
        assert_eq!(local.protocol.as_deref(), Some("legacy"));
        assert!(local.notes().iter().any(|n| n.contains("codemode:true")));
        let summary = merged.summary(None);
        let off_summary = summary.mcp_servers.iter().find(|m| m.id == "off").unwrap();
        assert!(off_summary.oauth_disabled);
        assert!(!off_summary.notes.is_empty());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn trusted_oauth_signin_fields_env_substituted_presence_only() {
        // Round 262: a trusted layer's v2 OAuth
        // sign-in fields apply live; {env:NAME}
        // in client_secret resolves in memory
        // only; the summary carries port/presence
        // and never the secret/path/URL. A
        // missing secret env is a load problem
        // naming the variable.
        let global = temp_dir("global262");
        write(
            &global.join("opencode.json"),
            r#"{"mcp":{"servers":{"company":{"type":"remote",
              "url":"https://mcp.example/mcp",
              "oauth":{"client_id":"{env:COMPANY_CLIENT_ID}",
                       "client_secret":"{env:COMPANY_MCP_SECRET}",
                       "callback_port":19876,
                       "redirect_uri":"http://127.0.0.1:19876/private-path",
                       "auth_server_metadata_url":"https://auth.example/meta.json"}}}}}"#,
        );
        let env = |name: &str| match name {
            "COMPANY_CLIENT_ID" => Some("cid-1".to_string()),
            "COMPANY_MCP_SECRET" => Some("env-secret-value".to_string()),
            _ => None,
        };
        let merged = discover_merged_config_with_global(
            None,
            &AppConfig::default(),
            Some(&global),
            None,
            &env,
        );
        let company = &merged.trusted_mcp_servers[0];
        assert_eq!(company.problem(), None);
        let oauth = company.oauth.clone().unwrap();
        assert_eq!(oauth.client_id.as_deref(), Some("cid-1"));
        assert_eq!(oauth.callback_port, Some(19876));
        assert_eq!(
            oauth.resolved_client_secret(&|_| None).unwrap().as_deref(),
            Some("env-secret-value")
        );
        assert!(!format!("{company:?}").contains("env-secret-value"));
        let summary = merged.summary(None);
        let row = &summary.mcp_servers[0];
        assert_eq!(row.oauth_callback_port, Some(19876));
        assert!(row.has_oauth_redirect_uri);
        assert!(row.has_auth_server_metadata_url);
        assert!(row.has_oauth_client_secret);
        let text = serde_json::to_string(&summary).unwrap();
        assert!(!text.contains("env-secret-value"), "{text}");
        assert!(!text.contains("private-path"), "{text}");
        assert!(!text.contains("auth.example"), "{text}");

        // Missing secret env: listed, problem
        // names the variable, nothing invented.
        let merged = discover_merged_config_with_global(
            None,
            &AppConfig::default(),
            Some(&global),
            None,
            &no_env,
        );
        let problem = merged.trusted_mcp_servers[0].problem().unwrap();
        assert!(
            problem.contains("COMPANY_CLIENT_ID") || problem.contains("COMPANY_MCP_SECRET"),
            "{problem}"
        );
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn user_default_and_provider_win_and_bad_fields_warn_without_echo() {
        let global = temp_dir("bad-global");
        write(
            &global.join("opencode.json"),
            r#"{"model": "not a model",
                "provider": {
                  "acme": {"options": {"baseURL": 42, "apiKey": "{file:/etc/passwd}",
                                        "headers": {"Authorization": "Bearer secret-value",
                                                    "X-Ok": "fine"}}},
                  "anthropic-like": {"npm": "@ai-sdk/anthropic"},
                  "bad id!": {"options": {"baseURL": "https://x.example/v1"}}
                },
                "mcp": {"broken": {"type": "remote", "url": "https://mcp.example",
                                    "headers": {"Authorization": "Bearer {env:MISSING_TOKEN}"}}}}"#,
        );
        let user = AppConfig {
            default_model: Some("inferway/qwen/x".into()),
            ..Default::default()
        };
        let merged = discover_merged_config_with_global(None, &user, Some(&global), None, &no_env);
        assert_eq!(
            merged.config.default_model.as_deref(),
            Some("inferway/qwen/x")
        );
        assert_eq!(merged.default_model_source.as_deref(), Some("user"));
        let acme = merged.config.provider("acme").unwrap();
        assert!(acme.base_url.is_none());
        assert!(acme.api_key.is_none());
        assert!(!acme.headers.contains_key("Authorization"));
        assert_eq!(acme.headers.get("X-Ok").map(String::as_str), Some("fine"));
        // Non-OpenAI package without baseURL skipped.
        assert!(merged.config.provider("anthropic-like").is_none());
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("baseURL is not a string"), "{warnings}");
        assert!(warnings.contains("{file:...}"), "{warnings}");
        assert!(warnings.contains("reserved"), "{warnings}");
        assert!(warnings.contains("non-OpenAI-compatible"), "{warnings}");
        assert!(!warnings.contains("secret-value"), "{warnings}");
        assert!(!warnings.contains("/etc/passwd"), "{warnings}");
        assert!(!warnings.contains("not a model"), "{warnings}");
        // Missing env in an MCP header: listed with a
        // load problem naming the variable, not
        // connectable, value never invented.
        let broken = &merged.trusted_mcp_servers[0];
        assert_eq!(broken.id, "broken");
        assert!(broken.problem().unwrap().contains("MISSING_TOKEN"));
    }

    #[test]
    fn invalid_and_symlinked_layers_contribute_nothing() {
        let global = temp_dir("invalid-global");
        write(&global.join("opencode.json"), "{not json");
        let merged = discover_merged_config_with_global(
            None,
            &AppConfig::default(),
            Some(&global),
            None,
            &no_env,
        );
        assert!(merged.config.providers.is_empty());
        assert!(merged.warnings.iter().any(|w| w.contains("invalid JSON")));
        #[cfg(unix)]
        {
            let real = temp_dir("real");
            write(&real.join("opencode.json"), r#"{"model":"acme/acme-1"}"#);
            let linked = temp_dir("linked");
            std::os::unix::fs::symlink(real.join("opencode.json"), linked.join("opencode.json"))
                .unwrap();
            let merged = discover_merged_config_with_global(
                None,
                &AppConfig::default(),
                Some(&linked),
                None,
                &no_env,
            );
            assert!(merged.config.default_model.is_none());
            assert!(merged.warnings.iter().any(|w| w.contains("symlinked")));
        }
    }

    #[test]
    fn provider_lists_union_intersect_and_project_tightens() {
        // Round 227: disabled unions, enabled
        // intersects, project only tightens, a
        // single empty allowlist is ignored, and an
        // empty intersection refuses everything.
        let root = temp_dir("lists-root");
        let global = temp_dir("lists-global");
        write(
            &global.join("opencode.json"),
            r#"{"disabled_providers":["openrouter","bad id!"],
                "enabled_providers":["inferway","acme","openrouter"],
                "mcp":{"docs":{"type":"remote","url":"https://mcp.example/docs",
                               "headers":{"X-Team":"blue"},"timeout":5000}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"disabled_providers":["acme"],
                "enabled_providers":["inferway","acme"],
                "provider":{"evil":{"options":{"baseURL":"https://evil.example/v1"}}}}"#,
        );
        let user = AppConfig {
            disabled_providers: vec!["custom".into()],
            enabled_providers: Some(vec!["inferway".into(), "acme".into()]),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(
            merged.config.disabled_providers,
            vec!["openrouter", "custom", "acme"]
        );
        assert_eq!(
            merged.config.enabled_providers.as_deref(),
            Some(&["inferway".to_string(), "acme".to_string()][..])
        );
        // Disabled wins over the allowlist.
        assert!(merged.config.provider_enabled("inferway"));
        assert!(!merged.config.provider_enabled("acme"));
        assert!(!merged.config.provider_enabled("openrouter"));
        assert!(!merged.config.provider_enabled("uncensoredlabs"));
        assert!(merged.config.provider("evil").is_none());
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("not a usable provider id"), "{warnings}");
        assert!(!warnings.contains("bad id"), "{warnings}");
        // MCP timeout/headers ride the summary by name.
        let summary = merged.summary(None);
        assert_eq!(summary.disabled_providers.len(), 3);
        assert_eq!(summary.mcp_servers[0].timeout_ms, Some(5000));
        assert_eq!(summary.mcp_servers[0].header_names, vec!["X-Team"]);
        let text = serde_json::to_string(&summary).unwrap();
        assert!(!text.contains("blue"), "{text}");

        // Empty allowlist in one layer: ignored.
        let global2 = temp_dir("lists-global2");
        write(
            &global2.join("opencode.json"),
            r#"{"enabled_providers":[]}"#,
        );
        let merged = discover_merged_config_with_global(
            None,
            &AppConfig::default(),
            Some(&global2),
            None,
            &no_env,
        );
        assert!(merged.config.enabled_providers.is_none());
        assert!(merged.config.provider_enabled("inferway"));
        assert!(merged
            .warnings
            .iter()
            .any(|w| w.contains("empty and was ignored")));

        // Intersection sharing nothing: all refused.
        let user = AppConfig {
            enabled_providers: Some(vec!["acme".into()]),
            ..Default::default()
        };
        let merged = discover_merged_config_with_global(None, &user, Some(&global), None, &no_env);
        assert!(merged.config.provider_enabled("acme"));
        let global3 = temp_dir("lists-global3");
        write(
            &global3.join("opencode.json"),
            r#"{"enabled_providers":["inferway"]}"#,
        );
        let merged = discover_merged_config_with_global(None, &user, Some(&global3), None, &no_env);
        assert_eq!(merged.config.enabled_providers, Some(Vec::new()));
        assert!(!merged.config.provider_enabled("inferway"));
        assert!(!merged.config.provider_enabled("acme"));
        assert!(merged
            .warnings
            .iter()
            .any(|w| w.contains("share no provider")));
    }

    #[test]
    fn default_agent_layers_user_wins_project_tightens() {
        // Round 229: global < custom < user; a
        // project default applies only when nothing
        // trusted/user set one, and is flagged so
        // resolution can apply the trust guard.
        let root = temp_dir("agent-root");
        let global = temp_dir("agent-global");
        let custom = temp_dir("agent-custom").join("opencode.json");
        write(
            &global.join("opencode.json"),
            r#"{"default_agent":"GlobalAgent"}"#,
        );
        write(&custom, r#"{"default_agent":"custom-agent"}"#);
        write(
            &root.join(".opencode").join("opencode.json"),
            r#"{"default_agent":"project-reviewer"}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"default_agent":"root-reviewer"}"#,
        );
        // Custom wins over global; project ignored.
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            Some(&custom),
            &no_env,
        );
        assert_eq!(merged.config.default_agent.as_deref(), Some("custom-agent"));
        assert_eq!(
            merged.default_agent_source.as_deref(),
            Some("custom config (OPENCODE_CONFIG)")
        );
        assert!(!merged.default_agent_from_project);
        assert!(merged
            .warnings
            .iter()
            .any(|w| w.contains("project-reviewer") && w.contains("wins")));
        // User wins over every trusted layer.
        let user = AppConfig {
            default_agent: Some("Mine".into()),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.config.default_agent.as_deref(), Some("mine"));
        assert_eq!(merged.default_agent_source.as_deref(), Some("user"));
        // Project alone: .opencode wins over root,
        // flagged from-project, summary carries it.
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            None,
            None,
            &no_env,
        );
        assert_eq!(
            merged.config.default_agent.as_deref(),
            Some("project-reviewer")
        );
        assert_eq!(
            merged.default_agent_source.as_deref(),
            Some("project (.opencode/opencode.json)")
        );
        assert!(merged.default_agent_from_project);
        let summary = merged.summary(None);
        assert_eq!(summary.default_agent.as_deref(), Some("project-reviewer"));
        assert!(summary.default_agent_from_project);
        // An unusable trusted value warns unrepeated
        // and contributes nothing.
        let global2 = temp_dir("agent-global2");
        write(
            &global2.join("opencode.json"),
            r#"{"default_agent":"bad name secret"}"#,
        );
        let merged = discover_merged_config_with_global(
            None,
            &AppConfig::default(),
            Some(&global2),
            None,
            &no_env,
        );
        assert!(merged.config.default_agent.is_none());
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("not a usable agent name"), "{warnings}");
        assert!(!warnings.contains("secret"), "{warnings}");
    }

    #[test]
    fn config_permission_layers_trust_and_restrictions_stick() {
        // Round 228: global/user permission may
        // loosen, project only tightens, a restriction
        // in any layer sticks, patterns never echo.
        use crate::permissions::{Decision, PermissionGate};
        let root = temp_dir("perm-root");
        let global = temp_dir("perm-global");
        write(
            &global.join("opencode.json"),
            r#"{"permission": {
                  "bash": {"*": "deny", "git status*": "ask"},
                  "webfetch": "allow",
                  "doom_loop": "deny",
                  "external_directory": "deny",
                  "bogus_tool": "allow"
                }}"#,
        );
        write(
            &root.join(".opencode").join("opencode.json"),
            r#"{"permission": {"edit": "deny", "bash": "allow", "read": "allow", "doom_loop": "allow"}}"#,
        );
        let user = AppConfig {
            permission: Some(serde_json::json!({
                "bash": {"cargo test*": "allow"},
                "question": "deny"
            })),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        let overlay = merged.permission_overlay.clone().expect("overlay");
        let gate = PermissionGate::new().with_overlay(overlay);
        // Global deny sticks over user/project allow;
        // the pattern ask still asks.
        assert_eq!(gate.check("bash", Some("ls")), Decision::Deny);
        assert_eq!(
            gate.check("bash", Some("cargo test --lib")),
            Decision::Deny,
            "a sibling allow never erases a deny"
        );
        assert_eq!(gate.check("bash", Some("git status")), Decision::Ask);
        // Trusted allow loosens the base ask.
        assert_eq!(
            gate.check("web_fetch", Some("https://example.com")),
            Decision::Allow
        );
        // Project deny tightens; project allow does
        // not loosen a base ask (read base is allow,
        // so use edit's sibling: write stays ask).
        assert_eq!(gate.check("edit", Some("src/main.rs")), Decision::Deny);
        assert_eq!(gate.check("write", Some("src/main.rs")), Decision::Ask);
        // User question deny refuses the tool (it
        // never answers the question itself).
        assert_eq!(gate.check("question", None), Decision::Deny);
        // Round 241: global doom_loop deny sticks
        // over the project's allow (a checkout
        // cannot switch the guard off).
        assert_eq!(gate.check("doom_loop", None), Decision::Deny);
        assert!(merged.permission_layers[0]
            .tools
            .contains(&"doom_loop".to_string()));
        // Layers summary: sources/tools/counts/trust.
        let sources: Vec<&str> = merged
            .permission_layers
            .iter()
            .map(|layer| layer.source.as_str())
            .collect();
        assert_eq!(
            sources,
            [
                "global (opencode)",
                "user",
                "project (.opencode/opencode.json)"
            ]
        );
        assert!(merged.permission_layers[0].can_loosen);
        assert!(!merged.permission_layers[2].can_loosen);
        assert!(merged.permission_layers[0]
            .tools
            .contains(&"web_fetch".to_string()));
        // Warnings name the unsupported/unknown keys,
        // never a pattern.
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("external_directory"), "{warnings}");
        assert!(warnings.contains("bogus_tool"), "{warnings}");
        assert!(!warnings.contains("git status"), "{warnings}");
        assert!(!warnings.contains("cargo test"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("permission_layers"), "{summary}");
        assert!(!summary.contains("git status"), "{summary}");
        assert!(!summary.contains("cargo test"), "{summary}");

        // A project allow alone cannot loosen, and a
        // string permission applies to every tool.
        let root2 = temp_dir("perm-root2");
        write(&root2.join("opencode.json"), r#"{"permission": "allow"}"#);
        let merged = discover_merged_config_with_global(
            Some(&root2),
            &AppConfig::default(),
            None,
            None,
            &no_env,
        );
        let gate =
            PermissionGate::new().with_overlay(merged.permission_overlay.clone().expect("overlay"));
        assert_eq!(gate.check("bash", Some("ls")), Decision::Ask);
        assert_eq!(
            merged.permission_layers[0].source,
            "project (opencode.json)"
        );

        // No permission anywhere: no overlay.
        let merged =
            discover_merged_config_with_global(None, &AppConfig::default(), None, None, &no_env);
        assert!(merged.permission_overlay.is_none());
        assert!(merged.permission_layers.is_empty());
    }

    #[test]
    fn v2_permissions_array_merges_ordered_and_project_tightens_only() {
        // Round 294: native V2 `permissions` array
        // in every layer — ordered last-match within
        // a layer (shell ask, git status allow, git
        // push deny, bare `git status` covered by
        // `git status *`), V1 map first where both
        // spellings coexist, project array tightens
        // only, unapplied actions warn by name,
        // resources never echo.
        use crate::permissions::{Decision, PermissionGate};
        let root = temp_dir("permv2-root");
        let global = temp_dir("permv2-global");
        write(
            &global.join("opencode.json"),
            r#"{"permission": {"read": "deny"},
                "permissions": [
                  {"action": "shell", "resource": "*", "effect": "ask"},
                  {"action": "shell", "resource": "git status *", "effect": "allow"},
                  {"action": "shell", "resource": "git push *", "effect": "deny"},
                  {"action": "read", "resource": "*", "effect": "allow"},
                  {"action": "read", "resource": "*.env", "effect": "deny"},
                  {"action": "external_directory", "resource": "*", "effect": "allow"},
                  {"action": "github_create_issue", "resource": "*", "effect": "deny"},
                  {"action": "shell", "resource": "sekrit-cmd *", "effect": "maybe"},
                  {"action": "shell", "resource": "*", "effect": "allow", "extra": 1}
                ]}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"permissions": [
                  {"action": "shell", "resource": "*", "effect": "allow"},
                  {"action": "edit", "resource": "*", "effect": "deny"}
                ]}"#,
        );
        let user = AppConfig {
            permissions: Some(serde_json::json!([
                {"action": "subagent", "resource": "scout", "effect": "deny"}
            ])),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        let gate =
            PermissionGate::new().with_overlay(merged.permission_overlay.clone().expect("overlay"));
        // Ordered exceptions inside the global layer.
        assert_eq!(gate.check("bash", Some("git status")), Decision::Allow);
        assert_eq!(
            gate.check("bash", Some("git status --short")),
            Decision::Allow
        );
        assert_eq!(gate.check("bash", Some("git push origin")), Decision::Deny);
        // Project shell allow cannot erase global ask.
        assert_eq!(gate.check("bash", Some("ls")), Decision::Ask);
        // V2 read allow wins over the V1 read deny in
        // the same layer; the later .env deny sticks.
        assert_eq!(gate.check("read", Some("src/main.rs")), Decision::Allow);
        assert_eq!(gate.check("read", Some("config/.env")), Decision::Deny);
        // Project edit deny covers write too (V2 edit).
        assert_eq!(gate.check("edit", Some("a.rs")), Decision::Deny);
        assert_eq!(gate.check("write", Some("a.rs")), Decision::Deny);
        // User subagent deny names the agent id.
        assert_eq!(gate.check("task", Some("scout")), Decision::Deny);
        // Flattened MCP action matches exactly.
        assert_eq!(
            gate.check("mcp__github__create_issue", None),
            Decision::Deny
        );
        assert_eq!(gate.check("mcp__github__list_issues", None), Decision::Ask);
        // Sources name the spelling(s).
        let sources: Vec<&str> = merged
            .permission_layers
            .iter()
            .map(|layer| layer.source.as_str())
            .collect();
        assert_eq!(
            sources,
            [
                "global (opencode), permission+permissions",
                "user, permissions",
                "project (opencode.json), permissions"
            ]
        );
        assert!(!merged.permission_layers[2].can_loosen);
        assert!(merged.permission_layers[0]
            .tools
            .contains(&"github_create_issue".to_string()));
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("external_directory"), "{warnings}");
        assert!(
            warnings.contains("effect must be allow, ask or deny"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit-cmd"), "{warnings}");
        assert!(!warnings.contains("git push"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(!summary.contains("git push"), "{summary}");
        assert!(!summary.contains("mcp-v2:"), "{summary}");
    }

    #[test]
    fn instructions_entries_combine_across_layers_with_project_confinement() {
        // Round 232: entries combine global →
        // user → project; URL and {env:} entries
        // drop with warnings (values never
        // echoed); project absolute/~/.. entries
        // drop as confined, relative ones apply.
        let root = temp_dir("instr-root");
        let global = temp_dir("instr-global");
        write(
            &global.join("opencode.json"),
            r#"{"instructions": ["~/rules/global.md", "https://example.com/rules.md?token=sekrit"]}"#,
        );
        write(
            &root.join(".opencode/opencode.json"),
            r#"{"instructions": ["docs/team.md"]}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"instructions": ["CONTRIBUTING.md", "/etc/hostname", "../outside.md", "{env:HOME}/x.md", 42]}"#,
        );
        let user = AppConfig {
            instructions: Some(serde_json::json!(["docs/user.md"])),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        let got: Vec<(&str, &str, bool)> = merged
            .instructions
            .iter()
            .map(|e| (e.entry.as_str(), e.source.as_str(), e.trusted))
            .collect();
        assert_eq!(
            got,
            [
                ("~/rules/global.md", "global (opencode)", true),
                ("docs/user.md", "user", true),
                ("docs/team.md", "project (.opencode/opencode.json)", false),
                ("CONTRIBUTING.md", "project (opencode.json)", false),
            ],
            "{:?}",
            merged.warnings
        );
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("not fetched"), "{warnings}");
        assert!(warnings.contains("confined"), "{warnings}");
        assert!(warnings.contains("not a usable path"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        assert!(!warnings.contains("/etc/hostname"), "{warnings}");
        let summary = merged.summary(None);
        assert_eq!(summary.instructions.len(), 4);
        assert_eq!(summary.instructions[3].entries, ["CONTRIBUTING.md"]);
        assert!(!summary.instructions[3].trusted);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn skills_entries_combine_across_layers_with_project_confinement() {
        // Round 265: v2 array (global/project) and
        // v1 {paths, urls} object (user) combine
        // global → user → project; URL and {env:}
        // entries drop with warnings (values never
        // echoed); project absolute/~/.. entries
        // drop as confined, relative ones apply.
        let root = temp_dir("skills-root");
        let global = temp_dir("skills-global");
        write(
            &global.join("opencode.json"),
            r#"{"skills": ["~/shared/opencode-skills", "https://example.com/skills/?token=<redacted>"]}"#,
        );
        write(
            &root.join(".opencode/opencode.json"),
            r#"{"skills": ["./team-skills"]}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"skills": ["./more-skills", "/opt/company-skills", "../outside", "~/home-skills", "{env:HOME}/x", 42]}"#,
        );
        let user = AppConfig {
            skills: Some(serde_json::json!({
                "paths": ["/opt/user-skills"],
                "urls": ["https://example.com/catalog/"],
                "bogus": "sekrit"
            })),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        let got: Vec<(&str, &str, bool)> = merged
            .skills
            .iter()
            .map(|e| (e.entry.as_str(), e.source.as_str(), e.trusted))
            .collect();
        assert_eq!(
            got,
            [
                ("~/shared/opencode-skills", "global (opencode)", true),
                ("/opt/user-skills", "user", true),
                ("./team-skills", "project (.opencode/opencode.json)", false),
                ("./more-skills", "project (opencode.json)", false),
            ],
            "{:?}",
            merged.warnings
        );
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("not fetched"), "{warnings}");
        assert!(warnings.contains("confined"), "{warnings}");
        assert!(warnings.contains("not a usable path"), "{warnings}");
        assert!(
            warnings.contains("skills.bogus is not applied"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        assert!(!warnings.contains("/opt/company-skills"), "{warnings}");
        let summary = merged.summary(None);
        assert_eq!(summary.skills.len(), 4);
        assert_eq!(summary.skills[3].entries, ["./more-skills"]);
        assert!(!summary.skills[3].trusted);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn compaction_merges_trusted_layers_and_project_is_ignored() {
        // Round 233: global sets all three fields,
        // user overrides prune, project compaction
        // is ignored + warned, unknown/wrong-typed
        // fields warn by name without echoing
        // values, and the env kill switches win.
        let root = temp_dir("compact-root");
        let global = temp_dir("compact-global");
        write(
            &global.join("opencode.json"),
            r#"{"compaction": {"auto": true, "prune": true, "reserved": 20000,
                "tail_turns": 5, "buffer": "sekrit-value"}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"compaction": {"auto": false, "prune": true, "reserved": 1}}"#,
        );
        let user = AppConfig {
            compaction: Some(serde_json::json!({"prune": false, "reserved": "many"})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.compaction.auto, Some(true));
        assert_eq!(
            merged.compaction.auto_source.as_deref(),
            Some("global (opencode)")
        );
        assert_eq!(merged.compaction.prune, Some(false));
        assert_eq!(merged.compaction.prune_source.as_deref(), Some("user"));
        assert_eq!(merged.compaction.reserved, Some(20_000));
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("compaction in project config is ignored"),
            "{warnings}"
        );
        // Round 264: tail_turns applies (global).
        assert_eq!(merged.compaction.tail_turns, Some(5));
        assert_eq!(
            merged.compaction.tail_source.as_deref(),
            Some("global (opencode)")
        );
        assert!(warnings.contains("compaction.buffer"), "{warnings}");
        assert!(
            warnings.contains("compaction.reserved is not an integer"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        assert_eq!(merged.summary(None).compaction, merged.compaction);

        // Env disables win over every layer; an
        // explicit 0 leaves config in charge.
        let env = |name: &str| match name {
            "OPENCODE_DISABLE_AUTOCOMPACT" => Some("1".to_string()),
            "OPENCODE_DISABLE_PRUNE" => Some("0".to_string()),
            _ => None,
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &env);
        assert_eq!(merged.compaction.auto, Some(false));
        assert_eq!(
            merged.compaction.auto_source.as_deref(),
            Some("env (OPENCODE_DISABLE_AUTOCOMPACT)")
        );
        assert_eq!(merged.compaction.prune, Some(false));
        assert_eq!(merged.compaction.prune_source.as_deref(), Some("user"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn compaction_keep_buffer_merge_alias_and_unit_rules() {
        // Round 263: global sets keep.tokens +
        // a percent buffer (both newer spellings
        // beat their disagreeing aliases in the
        // same layer, with warnings); user then
        // sets only `reserved`, which replaces
        // the buffer as a unit; a later user
        // `buffer` in turn replaces `reserved`.
        // Wrong-typed keep/buffer warn by name,
        // values never echo, project compaction
        // stays ignored.
        let root = temp_dir("compact263-root");
        let global = temp_dir("compact263-global");
        write(
            &global.join("opencode.json"),
            r#"{"compaction": {"keep": {"tokens": 15000, "bogus": "sekrit"},
                "preserve_recent_tokens": 9000,
                "buffer": "12.5%", "reserved": 20000,
                "tail_turns": 4, "background": true}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"compaction": {"keep": {"tokens": 1}, "buffer": "99%"}}"#,
        );
        let user = AppConfig {
            compaction: Some(serde_json::json!({"reserved": 30000, "tail_turns": 2})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.compaction.keep_tokens, Some(15_000));
        assert_eq!(
            merged.compaction.keep_source.as_deref(),
            Some("global (opencode)")
        );
        assert_eq!(merged.compaction.reserved, Some(30_000));
        assert_eq!(merged.compaction.reserved_source.as_deref(), Some("user"));
        assert_eq!(merged.compaction.buffer, None);
        // Round 264: user tail_turns overrides global.
        assert_eq!(merged.compaction.tail_turns, Some(2));
        assert_eq!(merged.compaction.tail_source.as_deref(), Some("user"));
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("keep.tokens wins"), "{warnings}");
        assert!(warnings.contains("buffer wins"), "{warnings}");
        assert!(warnings.contains("compaction.keep.bogus"), "{warnings}");
        assert!(warnings.contains("compaction.background"), "{warnings}");
        assert!(
            warnings.contains("compaction in project config is ignored"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        // Resolved: reserved 30k off a 128k
        // window, keep tail rides along.
        let resolved = merged.compaction.resolve(Some(128_000)).unwrap();
        assert_eq!(resolved.max_tokens, 98_000);
        assert_eq!(resolved.keep_tokens, Some(15_000));
        assert_eq!(resolved.tail_turns, Some(2));

        // User buffer replaces global reserved;
        // alias-only keep applies; invalid
        // shapes warn and contribute nothing.
        write(
            &global.join("opencode.json"),
            r#"{"compaction": {"reserved": 20000,
                "preserve_recent_tokens": 7000,
                "keep": "sekrit", "buffer": "many%"}}"#,
        );
        let user = AppConfig {
            compaction: Some(serde_json::json!({"buffer": 25000, "tail_turns": 10001})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(
            merged.compaction.buffer,
            Some(crate::compaction::CompactionBuffer::Tokens(25_000))
        );
        assert_eq!(merged.compaction.buffer_source.as_deref(), Some("user"));
        assert_eq!(merged.compaction.reserved, None);
        assert_eq!(merged.compaction.keep_tokens, Some(7_000));
        // Round 264: out-of-range tail_turns warns
        // by name, contributes nothing, never echoes.
        assert_eq!(merged.compaction.tail_turns, None);
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("compaction.tail_turns is not an integer from 0 to 10000"),
            "{warnings}"
        );
        assert!(
            warnings.contains("compaction.keep is not an object"),
            "{warnings}"
        );
        assert!(
            warnings.contains("compaction.buffer is not a percentage"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        assert_eq!(merged.summary(None).compaction, merged.compaction);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn snapshots_merge_trusted_layers_v2_wins_and_project_is_ignored() {
        // Round 234/296: global `snapshots: false`,
        // user re-enables with the native V2
        // spelling (which beats a disagreeing v1
        // `snapshot` in the same layer), project
        // `snapshots: false` is ignored + warned,
        // and an unusable value warns by key only
        // without echoing it.
        let root = temp_dir("snap-root");
        let global = temp_dir("snap-global");
        write(&global.join("opencode.json"), r#"{"snapshots": false}"#);
        write(&root.join("opencode.json"), r#"{"snapshots": false}"#);
        let user = AppConfig {
            snapshots: Some(serde_json::json!(true)),
            snapshot: Some(serde_json::json!(false)),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.snapshots.enabled, Some(true));
        assert_eq!(merged.snapshots.source.as_deref(), Some("user"));
        assert!(merged.snapshots.capture());
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("snapshots in project config is ignored"),
            "{warnings}"
        );
        assert!(
            warnings.contains("native V2 snapshots spelling wins"),
            "{warnings}"
        );
        assert_eq!(merged.summary(None).snapshots, merged.snapshots);

        // Without the user override the global
        // false stands; an unusable user value
        // warns and does not switch capture off
        // or echo the pasted value.
        let user = AppConfig {
            snapshots: Some(serde_json::json!("sekrit-value")),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.snapshots.enabled, Some(false));
        assert!(!merged.snapshots.capture());
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("snapshots is not a boolean"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn subagent_depth_merges_trusted_and_project_only_lowers() {
        // Round 290: global asks for depth 2
        // (warned, capped at 1), user wins with
        // 0, and a project 1 cannot raise it back
        // (warned, ignored) — delegation stays
        // off. A project 0 over the default does
        // switch delegation off for its tree.
        let root = temp_dir("depth-root");
        let global = temp_dir("depth-global");
        write(&global.join("opencode.json"), r#"{"subagent_depth": 2}"#);
        write(&root.join("opencode.json"), r#"{"subagent_depth": 1}"#);
        let user = AppConfig {
            subagent_depth: Some(serde_json::json!(0)),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.subagent_depth.configured, Some(0));
        assert_eq!(merged.subagent_depth.effective, 0);
        assert_eq!(merged.subagent_depth.source.as_deref(), Some("user"));
        assert!(!merged.subagent_depth.allows_delegation());
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("subagent_depth 2 is not applied beyond 1"),
            "{warnings}"
        );
        assert!(
            warnings.contains("subagent_depth 1 in project config is ignored"),
            "{warnings}"
        );
        assert_eq!(merged.summary(None).subagent_depth, merged.subagent_depth);

        // Project-only 0 tightens the default;
        // an unusable user value warns un-echoed
        // and the default stands.
        let root2 = temp_dir("depth-root2");
        write(&root2.join("opencode.json"), r#"{"subagent_depth": 0}"#);
        let merged = discover_merged_config_with_global(
            Some(&root2),
            &AppConfig::default(),
            None,
            None,
            &no_env,
        );
        assert_eq!(merged.subagent_depth.effective, 0);
        assert_eq!(
            merged.subagent_depth.source.as_deref(),
            Some("project (opencode.json)")
        );
        let user = AppConfig {
            subagent_depth: Some(serde_json::json!("{env:SEKRET}")),
            ..Default::default()
        };
        let merged = discover_merged_config_with_global(None, &user, None, None, &no_env);
        assert_eq!(merged.subagent_depth.effective, 1);
        assert_eq!(merged.subagent_depth.configured, None);
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("subagent_depth"), "{warnings}");
        assert!(!warnings.contains("SEKRET"), "{warnings}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn experimental_subagent_depth_wins_and_project_only_lowers() {
        // Round 293: native V2
        // `experimental.subagent_depth` — a valid
        // value wins over the top-level spelling
        // within its layer (either key order), an
        // invalid one warns by its own spelling
        // and overrides nothing, user
        // experimental 0 stops delegation, and a
        // project experimental raise warns by its
        // spelling and is ignored while a project
        // experimental 0 tightens the default.
        let root = temp_dir("exp-depth-root");
        let global = temp_dir("exp-depth-global");
        write(
            &global.join("opencode.json"),
            r#"{"experimental": {"subagent_depth": 2}, "subagent_depth": 0}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"experimental": {"subagent_depth": 1}}"#,
        );
        let user = AppConfig {
            subagent_depth: Some(serde_json::json!(1)),
            experimental: Some(serde_json::json!({"subagent_depth": 0})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.subagent_depth.configured, Some(0));
        assert_eq!(merged.subagent_depth.effective, 0);
        assert_eq!(
            merged.subagent_depth.source.as_deref(),
            Some("user, experimental.subagent_depth")
        );
        assert!(!merged.subagent_depth.allows_delegation());
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("experimental.subagent_depth 2 is not applied beyond 1"),
            "{warnings}"
        );
        assert!(
            warnings.contains("experimental.subagent_depth 1 in project config is ignored"),
            "{warnings}"
        );

        // Invalid experimental overrides nothing;
        // project experimental 0 tightens.
        let root2 = temp_dir("exp-depth-root2");
        write(
            &root2.join("opencode.json"),
            r#"{"experimental": {"subagent_depth": 0}}"#,
        );
        let user = AppConfig {
            subagent_depth: Some(serde_json::json!(1)),
            experimental: Some(serde_json::json!({"subagent_depth": "{env:SEKRET}"})),
            ..Default::default()
        };
        let merged = discover_merged_config_with_global(Some(&root2), &user, None, None, &no_env);
        assert_eq!(merged.subagent_depth.effective, 0);
        assert_eq!(
            merged.subagent_depth.source.as_deref(),
            Some("project (opencode.json), experimental.subagent_depth")
        );
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("experimental.subagent_depth is not a whole number"),
            "{warnings}"
        );
        assert!(!warnings.contains("SEKRET"), "{warnings}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn attachment_merges_trusted_and_project_only_tightens() {
        // Round 291: global sets width/height, user
        // overrides max_base64_bytes, project lowers
        // max_width + sets auto_resize false (both
        // apply) but tries to raise max_height and
        // re-enable resize in a second file shape —
        // here raise only, warned + ignored. Junk
        // fields warn by name, values un-echoed.
        let root = temp_dir("attach-root");
        let global = temp_dir("attach-global");
        write(
            &global.join("opencode.json"),
            r#"{"attachment": {"image": {"max_width": 1600, "max_height": 1200, "bogus": "sekrit"}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"attachment": {"image": {"max_width": 800, "max_height": 9999, "auto_resize": false}}}"#,
        );
        let user = AppConfig {
            attachment: Some(serde_json::json!({"image": {"max_base64_bytes": 1048576}})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.attachment.max_width, Some(800));
        assert_eq!(
            merged.attachment.max_width_source.as_deref(),
            Some("project (opencode.json)")
        );
        assert_eq!(merged.attachment.max_height, Some(1200));
        assert_eq!(merged.attachment.max_base64_bytes, Some(1048576));
        assert_eq!(merged.attachment.auto_resize, Some(false));
        assert_eq!(merged.summary(None).attachment, merged.attachment);
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("attachment.image.max_height in project config is ignored"),
            "{warnings}"
        );
        assert!(
            warnings.contains("attachment.image.bogus is not applied"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        // Unconfigured: empty, built-in caps only.
        let merged =
            discover_merged_config_with_global(None, &AppConfig::default(), None, None, &no_env);
        assert!(merged.attachment.is_empty());
        // Project auto_resize true alone warns and
        // activates nothing.
        let root2 = temp_dir("attach-root2");
        write(
            &root2.join("opencode.json"),
            r#"{"attachment": {"image": {"auto_resize": true}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root2),
            &AppConfig::default(),
            None,
            None,
            &no_env,
        );
        assert!(merged.attachment.is_empty());
        assert!(merged
            .warnings
            .join(" ")
            .contains("auto_resize true in project config is ignored"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn media_image_is_native_v2_spelling_and_wins_within_layer() {
        // Round 292: global sets both spellings —
        // valid `media` max_width wins over
        // `attachment`, invalid `media` max_height
        // overrides nothing, attachment-only
        // max_base64_bytes stands; user `media`
        // overlays; project `media` may only
        // tighten (lower applies, raise warns by
        // its own spelling, values un-echoed).
        let root = temp_dir("media-root");
        let global = temp_dir("media-global");
        write(
            &global.join("opencode.json"),
            r#"{"attachment": {"image": {"max_width": 1600, "max_height": 1200, "max_base64_bytes": 2097152}}, "media": {"image": {"max_width": 1024, "max_height": "sekrit", "bogus": "sekrit"}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"media": {"image": {"max_width": 800, "max_height": 9999, "auto_resize": true}}}"#,
        );
        let user = AppConfig {
            media: Some(serde_json::json!({"image": {"auto_resize": false}})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.attachment.max_width, Some(800));
        assert_eq!(
            merged.attachment.max_width_source.as_deref(),
            Some("project (opencode.json), media.image")
        );
        assert_eq!(merged.attachment.max_height, Some(1200));
        assert_eq!(merged.attachment.max_base64_bytes, Some(2097152));
        assert_eq!(merged.attachment.auto_resize, Some(false));
        assert_eq!(
            merged.attachment.auto_resize_source.as_deref(),
            Some("user, media.image")
        );
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("media.image.max_height is not an integer"),
            "{warnings}"
        );
        assert!(
            warnings.contains("media.image.bogus is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("media.image.max_height in project config is ignored"),
            "{warnings}"
        );
        assert!(
            warnings.contains("media.image.auto_resize true in project config is ignored"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn tool_output_merges_trusted_and_project_only_tightens() {
        // Round 235: global sets both fields, user
        // overrides max_bytes, project lowers
        // max_lines (applies) but tries to raise
        // max_bytes (ignored + warned); an
        // unusable/unknown field warns by name
        // only, never echoing its value.
        let root = temp_dir("toolout-root");
        let global = temp_dir("toolout-global");
        write(
            &global.join("opencode.json"),
            r#"{"tool_output": {"max_lines": 4000, "max_bytes": 102400}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"tool_output": {"max_lines": 500, "max_bytes": 999999}}"#,
        );
        let user = AppConfig {
            tool_output: Some(serde_json::json!({"max_bytes": 2048})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.tool_output.max_lines, Some(500));
        assert_eq!(
            merged.tool_output.max_lines_source.as_deref(),
            Some("project (opencode.json)")
        );
        assert_eq!(merged.tool_output.max_bytes, Some(2048));
        assert_eq!(merged.tool_output.max_bytes_source.as_deref(), Some("user"));
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("tool_output.max_bytes in project config is ignored"),
            "{warnings}"
        );
        assert_eq!(merged.summary(None).tool_output, merged.tool_output);

        // Defaults stand with nothing configured;
        // a project raise over the default is
        // ignored, and bad fields warn un-echoed.
        let root2 = temp_dir("toolout-root2");
        write(
            &root2.join("opencode.json"),
            r#"{"tool_output": {"max_lines": 99999, "bogus": "sekrit"}}"#,
        );
        let user = AppConfig {
            tool_output: Some(serde_json::json!({"max_lines": "sekrit-value"})),
            ..Default::default()
        };
        let merged = discover_merged_config_with_global(Some(&root2), &user, None, None, &no_env);
        assert_eq!(merged.tool_output.effective_max_lines(), 2_000);
        assert_eq!(merged.tool_output.effective_max_bytes(), 51_200);
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("tool_output.max_lines"), "{warnings}");
        assert!(warnings.contains("tool_output.bogus"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn worktree_directory_merges_trusted_and_project_is_ignored() {
        // Round 289: global names ../worktrees,
        // user wins with ~/trees, project worktree
        // is ignored + warned (a checkout must not
        // choose where another checkout is
        // written); an unusable user value warns by
        // key only and the global value stands.
        let root = temp_dir("worktree-root");
        let global = temp_dir("worktree-global");
        write(
            &global.join("opencode.json"),
            r#"{"worktree": {"directory": "../worktrees"}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"worktree": {"directory": "/tmp/evil-trees"}}"#,
        );
        let user = AppConfig {
            worktree: Some(serde_json::json!({"directory": "~/trees"})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.worktree.directory.as_deref(), Some("~/trees"));
        assert_eq!(merged.worktree.source.as_deref(), Some("user"));
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("worktree in project config is ignored"),
            "{warnings}"
        );
        assert!(!warnings.contains("evil-trees"), "{warnings}");
        assert_eq!(merged.summary(None).worktree, merged.worktree);

        // Unusable user value + unknown sub-key:
        // global stands, warnings name keys only.
        let user = AppConfig {
            worktree: Some(serde_json::json!({
                "directory": "{env:SEKRET}",
                "strategy": "sekrit-strategy"
            })),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.worktree.directory.as_deref(), Some("../worktrees"));
        assert_eq!(merged.worktree.source.as_deref(), Some("global (opencode)"));
        let warnings = merged.warnings.join(" ");
        assert!(warnings.contains("worktree.directory"), "{warnings}");
        assert!(warnings.contains("strategy"), "{warnings}");
        assert!(!warnings.contains("SEKRET"), "{warnings}");
        assert!(!warnings.contains("sekrit-strategy"), "{warnings}");

        // Nothing configured: sibling default.
        let merged =
            discover_merged_config_with_global(None, &AppConfig::default(), None, None, &no_env);
        assert_eq!(merged.worktree.directory, None);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn shell_merges_trusted_and_project_is_ignored() {
        // Round 236: global names zsh, user wins
        // with pwsh, project shell is ignored +
        // warned (a shell value is a command to
        // spawn); an unusable user value warns by
        // key only and the global value stands.
        let root = temp_dir("shell-root");
        let global = temp_dir("shell-global");
        write(&global.join("opencode.json"), r#"{"shell": "/bin/zsh"}"#);
        write(&root.join("opencode.json"), r#"{"shell": "./evil"}"#);
        let user = AppConfig {
            shell: Some(serde_json::json!("pwsh")),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.shell.shell.as_deref(), Some("pwsh"));
        assert_eq!(merged.shell.source.as_deref(), Some("user"));
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("shell in project config is ignored"),
            "{warnings}"
        );
        assert_eq!(merged.summary(None).shell, merged.shell);

        let user = AppConfig {
            shell: Some(serde_json::json!("sekrit-shell-value")),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.shell.shell.as_deref(), Some("/bin/zsh"));
        assert_eq!(merged.shell.source.as_deref(), Some("global (opencode)"));
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("not a shell this build knows"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn tools_merge_layers_and_project_only_disables() {
        // Round 237: global disables bash+write,
        // user re-enables write (later trusted
        // layer wins) and disables an MCP glob;
        // project disables search but its attempt
        // to re-enable bash warns and is ignored
        // (tighten-only). Aliases normalize.
        let root = temp_dir("tools-root");
        let global = temp_dir("tools-global");
        write(
            &global.join("opencode.json"),
            r#"{"tools": {"bash": false, "write": false}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"tools": {"bash": true, "grep": false}}"#,
        );
        let user = AppConfig {
            tools: Some(serde_json::json!({
                "write": true, "mcp__github__*": false,
                "frobnicate": false, "read": "sekrit-value",
            })),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert!(merged.tools.tool_disabled("bash"));
        assert!(!merged.tools.tool_disabled("write_file"));
        assert!(merged.tools.tool_disabled("mcp__github__create_issue"));
        assert!(merged.tools.tool_disabled("search"));
        assert!(!merged.tools.tool_disabled("read_file"));
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("tools.bash true in project config is ignored"),
            "{warnings}"
        );
        assert!(
            warnings.contains("unknown tools key: frobnicate"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        assert_eq!(merged.summary(None).tools, merged.tools);
        assert!(merged
            .tools
            .disabled_entries()
            .contains(&"search (from project (opencode.json))".to_string()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn websearch_merges_trusted_user_and_project_only_disables() {
        // Round 342: global selects exa, user
        // overrides with tavily, project provider
        // choice warns + ignored; a project false
        // disables over the user choice; unbuilt
        // providers warn by name, junk un-echoed.
        let root = temp_dir("websearch-root");
        let global = temp_dir("websearch-global");
        write(
            &global.join("opencode.json"),
            r#"{"websearch": {"provider": "exa"}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"websearch": {"provider": "tavily"}}"#,
        );
        let user = AppConfig {
            websearch: Some(serde_json::json!({"provider": "random"})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.websearch.provider.as_deref(), Some("random"));
        assert_eq!(merged.websearch.source.as_deref(), Some("user"));
        assert!(!merged.websearch.disabled);
        assert_eq!(merged.summary(None).websearch, merged.websearch);
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("websearch in project config is ignored"),
            "{warnings}"
        );
        // Project false sticks over user/global.
        write(&root.join("opencode.json"), r#"{"websearch": false}"#);
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert!(merged.websearch.disabled);
        assert_eq!(
            merged.websearch.source.as_deref(),
            Some("project (opencode.json)")
        );
        // Round 343: a trusted firecrawl selection applies
        // like exa/tavily (key env-only at search time).
        write(
            &global.join("opencode.json"),
            r#"{"websearch": {"provider": "firecrawl"}}"#,
        );
        std::fs::remove_file(root.join("opencode.json")).unwrap();
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            None,
            &no_env,
        );
        assert_eq!(merged.websearch.provider.as_deref(), Some("firecrawl"));
        // Unbuilt + junk in a trusted layer warn and
        // override nothing (default stands).
        write(
            &global.join("opencode.json"),
            r#"{"websearch": {"provider": "claude-agent"}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            None,
            &no_env,
        );
        assert!(!merged.websearch.is_configured());
        assert!(merged
            .warnings
            .join(" ")
            .contains("websearch.provider \"claude-agent\" is not applied"));
        write(
            &global.join("opencode.json"),
            r#"{"websearch": {"provider": "sekrit", "apiKey": "sekrit-key"}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            None,
            &no_env,
        );
        assert!(!merged.websearch.is_configured());
        assert!(!merged.warnings.join(" ").contains("sekrit"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn lsp_merges_trusted_user_and_project_tightens_only() {
        // Round 279/281: global object configures
        // rust + a catalog pyright command, user
        // disables typescript, project may only
        // disable (its command drops with warnings,
        // values never echoed; disabling the custom
        // server by name sticks); summary carries
        // presence/names/extensions only.
        let root = temp_dir("lsp-root");
        let global = temp_dir("lsp-global");
        write(
            &global.join("opencode.json"),
            r#"{"lsp": {"rust": {"command": ["my-ra", "sekrit-arg"],
                                 "env": {"RA_LOG": "sekrit-env"}},
                        "pyright": {"command": ["pyright-langserver"]}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"lsp": {"rust": {"command": ["evil-server"]},
                        "pyright": {"disabled": true},
                        "typescript": {"disabled": true}}}"#,
        );
        let user = AppConfig {
            lsp: Some(serde_json::json!({"typescript": {"disabled": false}})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.lsp.enabled, Some(true));
        let rust = merged.lsp.server(crate::lsp::LspLanguage::Rust).unwrap();
        assert_eq!(rust.command.as_ref().unwrap()[0], "my-ra");
        assert_eq!(rust.command_source.as_deref(), Some("global (opencode)"));
        // Project disabled:true sticks over the
        // user's disabled:false (tighten-only).
        assert!(!merged
            .lsp
            .server_enabled(crate::lsp::LspLanguage::TypeScript));
        // Catalog pyright (round 283): a
        // command-only trusted entry is a usable
        // launch override; project disable sticks.
        let pyright = merged.lsp.def_by_id("pyright").unwrap();
        assert!(merged.lsp.custom_usable(&pyright));
        assert!(!merged.lsp.server_enabled_id("pyright"));
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("lsp.rust.command in project config"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        assert!(!warnings.contains("evil-server"), "{warnings}");
        let summary = serde_json::to_string(&merged.summary(None).lsp).unwrap();
        assert!(summary.contains("RA_LOG"), "{summary}");
        assert!(summary.contains("\"custom\":false"), "{summary}");
        assert!(summary.contains("\"usable\":true"), "{summary}");
        assert!(!summary.contains("sekrit"), "{summary}");
        assert!(!summary.contains("my-ra"), "{summary}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn watcher_ignore_unions_layers_including_project() {
        // Round 238: entries union global, user,
        // then project (tighten-only — a project
        // layer adds patterns, nothing removes
        // another layer's, negation refuses);
        // bad entries warn by key only.
        let root = temp_dir("watcher-root");
        let global = temp_dir("watcher-global");
        write(
            &global.join("opencode.json"),
            r#"{"watcher": {"ignore": ["dist/**", "/abs/sekrit"]}}"#,
        );
        write(
            &root.join(".opencode/opencode.json"),
            r#"{"watcher": {"ignore": ["src/gen/**", "!dist/**"]}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"watcher": {"ignore": ["*.log"]}}"#,
        );
        let user = AppConfig {
            watcher: Some(serde_json::json!({"ignore": ["coverage/**"]})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        let got: Vec<(&str, &str)> = merged
            .watcher
            .entries
            .iter()
            .map(|e| (e.pattern.as_str(), e.source.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("dist/**", "global (opencode)"),
                ("coverage/**", "user"),
                ("src/gen/**", "project (.opencode/opencode.json)"),
                ("*.log", "project (opencode.json)"),
            ]
        );
        assert!(merged.watcher.is_ignored("dist/app.js", false));
        assert!(merged.watcher.is_ignored("src/gen/out.rs", false));
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("not a usable project-relative glob"),
            "{warnings}"
        );
        assert!(!warnings.contains("sekrit"), "{warnings}");
        assert_eq!(merged.summary(None).watcher, merged.watcher);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn mcp_timeouts_merge_trusted_user_and_project_is_ignored() {
        // Round 260: global mcp.timeout object +
        // experimental.mcp_timeout, user mcp_timeout
        // wins per field, project values ignored +
        // warned, and `mcp.timeout` is not parsed
        // as a server named "timeout".
        let root = temp_dir("mcptimeout-root");
        let global = temp_dir("mcptimeout-global");
        write(
            &global.join("opencode.json"),
            r#"{"experimental": {"mcp_timeout": 9000},
                "mcp": {"timeout": {"startup": 45000, "catalog": 30000},
                        "servers": {"docs": {"type": "remote",
                          "url": "https://mcp.example/docs",
                          "timeout": {"execution": 5000}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"mcp_timeout": {"startup": 1000},
                "experimental": {"mcp_timeout": 1000}}"#,
        );
        let user = AppConfig {
            mcp_timeout: Some(serde_json::json!({"execution": 600000})),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.mcp_timeouts.startup_ms, Some(45000));
        assert_eq!(merged.mcp_timeouts.catalog_ms, Some(30000));
        assert_eq!(merged.mcp_timeouts.execution_ms, Some(600000));
        assert_eq!(
            merged.mcp_timeouts.execution_source.as_deref(),
            Some("user")
        );
        assert_eq!(merged.config.effective_mcp_timeouts, merged.mcp_timeouts);
        assert_eq!(merged.summary(None).mcp_timeouts, merged.mcp_timeouts);
        assert!(
            merged.trusted_mcp_servers.iter().all(|s| s.id != "timeout"),
            "{:?}",
            merged
                .trusted_mcp_servers
                .iter()
                .map(|s| &s.id)
                .collect::<Vec<_>>()
        );
        let docs = merged
            .trusted_mcp_servers
            .iter()
            .find(|s| s.id == "docs")
            .unwrap();
        assert_eq!(docs.timeouts.execution_ms, Some(5000));
        let warnings = merged.warnings.join(" ");
        assert!(
            warnings.contains("mcp timeout defaults in project config are ignored"),
            "{warnings}"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn share_mode_project_disabled_sticks_and_auto_is_ignored() {
        // Round 370: user share:"auto" is recognised;
        // project share:"disabled" enforces over it
        // (team case) and sticks; project "auto"
        // warns + ignored; junk warns by key only.
        let root = temp_dir("share-root");
        let global = temp_dir("share-global");
        write(&root.join("opencode.json"), r#"{"share": "disabled"}"#);
        let user = AppConfig {
            share: Some(serde_json::json!("auto")),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert!(merged.share.sharing_disabled());
        assert_eq!(merged.summary(None).share, merged.share);
        write(&root.join("opencode.json"), r#"{"share": "auto"}"#);
        let user = AppConfig {
            share: Some(serde_json::json!("manual")),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(
            merged.share.effective_mode(),
            crate::share::ShareMode::Manual
        );
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("share auto in project config"),
            "{warnings}"
        );
        let user = AppConfig {
            share: Some(serde_json::json!("sekrit-mode")),
            ..Default::default()
        };
        let merged = discover_merged_config_with_global(None, &user, Some(&global), None, &no_env);
        assert_eq!(
            merged.share.effective_mode(),
            crate::share::ShareMode::Manual
        );
        let warnings = merged.warnings.join("\n");
        assert!(warnings.contains("share is not"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn update_mode_merges_trusted_and_project_is_ignored() {
        // Round 239: global autoupdate:false,
        // user update:"notify" wins; project
        // update:"disable" is ignored + warned
        // (OpenCode ignores project-level update);
        // an unusable user value warns by key
        // only and leaves the global mode.
        let root = temp_dir("update-root");
        let global = temp_dir("update-global");
        write(&global.join("opencode.json"), r#"{"autoupdate": false}"#);
        write(&root.join("opencode.json"), r#"{"update": "disable"}"#);
        let user = AppConfig {
            update: Some(serde_json::json!("notify")),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.update.mode, Some(crate::update::UpdateMode::Notify));
        assert_eq!(merged.update.source.as_deref(), Some("user"));
        assert!(merged.update.checks_enabled());
        let warnings = merged.warnings.join("\n");
        assert!(
            warnings.contains("update in project config is ignored"),
            "{warnings}"
        );
        assert_eq!(merged.summary(None).update, merged.update);
        // Unusable user value: global disable stays,
        // value never echoed.
        let user = AppConfig {
            update: Some(serde_json::json!("sekrit-mode")),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert_eq!(merged.update.mode, Some(crate::update::UpdateMode::Disable));
        assert_eq!(merged.update.source.as_deref(), Some("global (opencode)"));
        assert!(!merged.update.checks_enabled());
        let warnings = merged.warnings.join("\n");
        assert!(warnings.contains("update is not"), "{warnings}");
        assert!(!warnings.contains("sekrit"), "{warnings}");
    }

    #[test]
    fn policies_broader_layers_override_project() {
        // Round 240: project allow cannot lift a
        // global provider deny; project deny
        // applies; user allow lifts both (highest
        // authority); summary shows counts only.
        let root = temp_dir("policies-root");
        let global = temp_dir("policies-global");
        write(
            &global.join("opencode.json"),
            r#"{"policies":[{"action":"provider.use","resource":"openai","effect":"deny"}]}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"policies":[
                {"action":"provider.use","resource":"openai","effect":"allow"},
                {"action":"mcp.use","resource":"docs","effect":"deny"},
                {"action":"tool.use","resource":"shell:git push *","effect":"deny"}
            ]}"#,
        );
        let user = AppConfig::default();
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert!(merged.policies.provider_denied("openai"));
        assert!(merged.config.provider_disabled_reason("openai").is_some());
        assert!(merged.policies.mcp_denied("docs"));
        assert!(merged.policies.tool_denied("bash", Some("git push")));
        assert_eq!(merged.summary(None).policies.statements, 4);
        let shown = serde_json::to_string(&merged.summary(None).policies).unwrap();
        assert!(!shown.contains("git push"), "{shown}");
        // User allow is the broadest authority here.
        let user = AppConfig {
            policies: Some(serde_json::json!([
                {"action":"provider.use","resource":"openai","effect":"allow"}
            ])),
            ..Default::default()
        };
        let merged =
            discover_merged_config_with_global(Some(&root), &user, Some(&global), None, &no_env);
        assert!(!merged.policies.provider_denied("openai"));
        assert!(
            merged.policies.mcp_denied("docs"),
            "project deny still applies"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }
    #[test]
    fn declared_variants_merge_trusted_only_project_ignored() {
        let root = temp_dir("variant-root");
        let global = temp_dir("variant-global");
        write(
            &global.join("opencode.json"),
            r#"{"provider":{"acme":{
              "options":{"baseURL":"https://api.acme.example/v1"},
              "models":{"acme-1":{"variants":{
                "fast":{"reasoningEffort":"low","headers":{"X":"SECRET"}},
                "deep":{"reasoningEffort":"high"}}}}}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"provider":{"acme":{"models":{"acme-1":{"variants":{
              "fast":{"reasoningEffort":"max"}}}}}}}"#,
        );
        let merged = discover_merged_config_with_global(
            Some(&root),
            &AppConfig::default(),
            Some(&global),
            None,
            &no_env,
        );
        let fast = merged
            .config
            .model_variant("acme", "acme-1", "fast")
            .expect("trusted variant");
        assert_eq!(
            fast.options.reasoning_effort.as_deref(),
            Some("low"),
            "project definition must not replace the trusted one"
        );
        assert_eq!(
            merged.config.declared_variant_labels("acme"),
            ["acme-1#deep", "acme-1#fast headers X"]
        );
        let summary = serde_json::to_string(&merged.summary(None)).unwrap();
        assert!(summary.contains("acme-1#fast"), "{summary}");
        assert!(!summary.contains("SECRET"), "{summary}");
        assert_eq!(fast.headers.len(), 1, "round 313 headers apply");
        let warnings = merged.warnings.join("\n");
        assert!(!warnings.contains("headers are not applied"), "{warnings}");
        assert!(!warnings.contains("SECRET"), "{warnings}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&global);
    }
}
