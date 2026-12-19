# OpenCode parity audit

Round 418, 2026-12-19 (audit created round 216). Nibal's plan for this project is translating
OpenCode's feature set into Rust, feature-for-feature. This document is
the honest scoreboard: what Better OpenCode already does, what it does
partly, and what it does not do yet, measured against OpenCode's actual
CLI + desktop feature set.

Method: OpenCode's public documentation and public search results
(opencode.ai docs, including the config reference) were read as page
text on 2026-12-17; no live-browser inspection is claimed, and no
OpenCode branding, artwork or trade dress is copied — this is an
independent Rust reimplementation with its own name and look (the
round-197 near-black design). OpenCode itself is MIT-licensed. Where
OpenCode's docs have drifted between config generations (v1 shapes like
`"provider": {...}` / `"mcp": { "<id>": ... }` and newer shapes like
`"providers": {...}` / `"mcp": { "servers": {...} }`), both are noted.

Status meanings: **Present** = the feature works end-to-end here (names
may differ). **Partial** = a real subset works; the note says what is
missing. **Missing** = not implemented; the note says why or what would
unblock it. Evidence pointers are to this repo's code/docs/tests.

## Matrix

| # | OpenCode feature | Status | Evidence / honest note |
| --- | --- | --- | --- |
| 1 | Primary agents Build / Plan (Tab switching) | Present | Build/Plan modes in desktop + `boc chat --plan` / `--agent build\|plan` (`crates/core/src/agent.rs`, `crates/cli/src/main.rs`) |
| 2 | Custom agents (Markdown + JSON config, description/mode/model/prompt/temperature/top_p/steps/permission/color/hidden/disable) | Partial | Markdown agents from `.boc/agents`, `.opencode/agent(s)`, config `agents/`; `boc agents [list]`, `boc agents show`, `boc chat --agent <name>` applies prompt/steps/temperature/top_p/model (round 216) and the `permission:`/`tools:` maps (round 217: nested pattern maps, OpenCode aliases, globs; project agents tighten-only, config-dir agents may loosen; disabled tools removed from the turn and from subagent children) (`crates/core/src/agents.rs`). Round 219: desktop composer agent picker (`list_custom_agents`, selection sent on send/edit/regenerate, queued prompts keep their captured agent) applying prompt/steps/temperature/top_p/`permission:`/`tools:` in the shell, composing with the Plan/Build toggle; the model picker wins over the agent's `model:` (choosing an agent switches the picker visibly when its model is listed). Round 220: `@name` manually invokes a subagent/all agent (or built-in `@task`) as a deterministic read-only child run before the primary turn in CLI + desktop (see row 3). Round 221: JSON-config agents (`"agent"`/`"agents"` maps in project `.opencode/opencode.json(c)` + `opencode.json(c)`, user `config.json`, global `~/.config/opencode/opencode.json(c)` / `OPENCODE_CONFIG(_DIR)`; Markdown same-name wins, project JSON tighten-only, user/global may loosen, `{file:...}` prompt refs confined to the config tree, `{env:...}` never substituted), `color` (`#rrggbb`/theme name, picker + `@` menu dot, re-validated in UI), and the global OpenCode agents dir (`~/.config/opencode/agent(s)`). Round 225: overriding built-ins — a `build`/`plan`/`task` Markdown file or JSON entry replaces that built-in (description/prompt inheritable, role forced so plan/task stay read-only, `mode:` widening warns and is ignored; build/plan override applies automatically to Default turns in its mode in CLI + desktop, custom selection replaces not layers, `disable: true` refuses that mode/delegation by name, project override tighten-only and cannot auto-redirect the turn model, task override governs generic delegation + `@task`). Round 229: `default_agent` — the configured primary agent governs a turn with no explicit selection (CLI without `--agent`, desktop picker Default labelled `Default (<name>)` with a new explicit Build opt-out; explicit Plan mode wins over a custom default, `default_agent: "plan"` selects Plan, unknown/hidden/disabled/subagent-only defaults warn and fall back; project config may suggest one only when no user/global layer sets it, naming only a project/built-in agent, and an automatically applied project agent cannot redirect the CLI turn model). Round 230: per-agent `variant`/`options` apply (allowlisted sampling options incl. `reasoningEffort`/`textVerbosity`, `model#variant`; see row 9 note). Round 276: a user/global agent's `model:` applies to its subagent child (project agent model never redirects the child — tighten-only, inherits with reason named; unknown/disabled/policy-denied/unsafe/missing-key/sampling-guard fall back named, usage records against the actual model). Round 277: the agent's temperature/top_p/variant/allowlisted options apply to its child too (explicit turn flag/picker wins field-by-field, project agent tighten-only on spend/behaviour fields, Experiential minimal/medium not applied + parallel stripped, header/dry-run report field names only). Round 298: Markdown frontmatter `name:` ID override applies (below). Round 300: nested agent directories load with slash IDs (`team/reviewer`) in every Markdown source, JSON slash keys and slash `name:` included (below). Round 301: ancestor `.opencode` discovery to the `.git` boundary, nearest wins, project tighten-only (below) Round 341: the expanded model selector object `{providerID, model, variant}` applies beside the string form (root trusted-only with the variant named not applied, JSON agent/command variant applies like `model#variant`, import/native carry the plain reference) (below). Round 357: `boc agents create` writes a new agent file non-interactively (below). Round 401: session-scoped web agent list + picker (rows 38/2; metadata only, resolved default named, subagent-only flagged not primary-usable — see row 38). |
| 3 | Subagents: General (full access), Explore (read-only), Scout (external research), `permission.task`, child-session navigation | Partial | Read-only `task` subagent with parallel delegation (`crates/core/src/subagent.rs`). Round 220: custom subagent selection both ways — `@name` in a message manually invokes an enabled non-hidden `mode: subagent\|all` agent (or `@task`) as a deterministic read-only child before the primary turn (CLI + desktop, `@` menu agents-first, outcome chips, reports join the model-facing prompt, stored text as typed), and the `task` tool takes an `agent` argument with visible subagents listed by description for model delegation; the named agent's prompt/`steps`/`permission:`/`tools:` apply to the child (overlay layered over the primary's, neither loosens the other), its `model:`/temperature/top_p do not (child runs on the turn provider/model/sampling, reported). Round 225: the `task` override applies prompt/steps/`permission:`/`tools:` to generic delegation and `@task` (disabled refuses, hidden refuses `@task` only). Round 244: built-in Explore/Scout subagents (`@explore`/`@scout`, task delegation, command `agent:`, overridable with forced subagent role) whose children alone get permission-gated `web_fetch`/`web_search` (parent gate is final authority for egress, prompts serialized; Scout drops load_skill/memory_search, no managed repo cache/clone). Round 245: built-in full-access General (`@general`, task delegation, command `agent:`, overridable with forced subagent role) whose child gets edit/bash/web/lsp minus todo/task/MCP/question, only in a Build parent turn with the parent gate as final authority for every mutation (fail-closed Plan/no-gate refusals, serialized runs, inherited snapshots/formatters/shell); custom/task-override children stay read-only whatever the agent file asks. Round 228 a top-level config `permission.task` entry (scalar or pattern map over the delegation detail) applies to delegation and mentions, but there is still no per-agent allowlist surface beyond those patterns (a persisted/overlay `task` deny still refuses a mention), Round 246: every validated subagent run in a saved turn stores a real child session under its parent (depth one, out of top-level list/search/prune/dedupe, parent delete cascades, fork-to-continue, backup/restore relinks); desktop child-session bar + Alt+Shift+arrow navigation (first child / parent / siblings), CLI `boc sessions children`. Still partial: children inspect/fork only (no continue-in-place or background runs), child usage records on the parent session as kind `subagent` attributed to the stored child (rounds 273/275; child scope = subset, counted once), child content searchable labelled with parent/agent (round 274); round 276 named agent model applies to the child from user/global definitions only (project inherits, named); round 277 named agent sampling applies to the child (flag wins, project tighten-only, Experiential guards field-scoped); round 290 `subagent_depth` merges live (0 prevents every launch — task tool unregistered, mentions/subtasks refuse pre-storage; above 1 warns and caps at 1, nested children not built; project may only lower); round 293 native V2 `experimental.subagent_depth` merges the same way (valid experimental wins in-layer, project tighten-only, default stays 1 not V2's 2); round 351 `task` accepts OpenCode's `subagent_type` spelling of `agent` (both must agree or refuse by name), the `permission.task` resource is pinned to the normalized subagent type (generic as `task`, policy denies checked on either spelling, description cannot smuggle a denied type), and `background: true` / non-empty `session_id`/`task_id` continuations refuse by name un-echoed instead of being silently reshaped (background/continue-in-place stay parked); round 396: the served web UI lists a session's stored children read-only (`GET /api/sessions/{id}/children`, metadata only) with an inspect-only child view in the panel — the composer never targets the child, so continue-in-place stays unbuilt there too |
| 4 | Slash commands (built-ins + custom Markdown, same-name wins, `$ARGUMENTS`/positional substitution) | Partial | Custom Markdown commands incl. `.opencode/command(s)` and plugin folders, same-name wins, `boc commands list/expand`, chat expansion (`crates/core/src/commands.rs`). Round 231: JSON-config commands — the `"command"`/`"commands"` maps load live from project `.opencode/opencode.json(c)` + `opencode.json(c)`, user `config.json`, `OPENCODE_CONFIG` and global `~/.config/opencode` (Markdown same-name wins, `"command"` beats `"commands"`, global Markdown command dirs too); `template` required, `agent: plan|build` sets mode, whole-template `{file:...}` confined to the config tree, `{env:...}` never substituted. Round 242: custom `agent:`/`subtask:` (`subagent:` wins) apply — primary/all agent governs the turn replacing the selection (sampling/provider/steps/prompt recomputed; explicit CLI `--agent` wins), subagent agent or `subtask: true` runs a deterministic read-only child before the primary turn (not a background run; since round 246 the child is stored as a child session under the parent, report joins the primary prompt, child on the turn model), `subtask: false` forces the current session, mode loads its built-in override, unknown/disabled command agent refuses by name before storage/contact. Built-in set differs from OpenCode's TUI set (no `/share`; undo/redo/init live as UI/CLI surfaces instead); shell-injection `` !`…` `` stays literal by design. Round 297: command model#variant (V2) / separate variant: (V1) parse and apply (below). Round 301: ancestor command discovery to the `.git` boundary, nearest wins (below) Round 341: the expanded model selector object `{providerID, model, variant}` applies beside the string form (root trusted-only with the variant named not applied, JSON agent/command variant applies like `model#variant`, import/native carry the plain reference) (below). |
| 5 | Config format: `opencode.json` / `opencode.jsonc` (comments, trailing commas) | Partial | Round 216: `boc import <opencode.json\|opencode.jsonc>` parses JSONC and both v1 and v2 (`providers`, `mcp.servers`) shapes (`crates/core/src/config.rs`). Round 221 the `"agent"` map is read live, round 222 `"formatter"`, round 224 `"small_model"`, and round 226 providers, the default `"model"` and `"mcp"` servers merge live from trusted layers (global / `OPENCODE_CONFIG` under user config, field-for-field, in-memory only; project provider/mcp/model keys ignored with a warning — a checkout must not redirect conversation content or add a server command; `boc import` remains the explicit trust act). Round 227: `disabled_providers`/`enabled_providers` and MCP `timeout`/`headers` are honoured. Round 228: the top-level `"permission"` key merges live (below). Round 229: `"default_agent"` merges live and is settable/importable (`boc config set|get default_agent`). Round 231: `"command"`/`"commands"` load live (row 4) and import/inspect names-only. Round 232: the `"instructions"` array loads live (rows 6/42; URL entries not fetched). Round 233: the `"compaction"` object (`auto`/`prune`/`reserved` + env disables) merges live from trusted layers (row 25; project ignored + warned). Round 234: `"snapshots"`/`"snapshot"` merges live from trusted layers (project ignored + warned — a checkout must not switch off undo). Round 235: `"tool_output"` (`max_lines`/`max_bytes`, defaults 2000/51200) merges live from trusted layers, project tighten-only (may lower, never raise). Round 236: `"shell"` merges live from trusted layers (project ignored + warned — a shell value is a command to spawn; known shells only). Round 237: top-level `"tools"` merges live (entries in layer order, last match wins, aliases/MCP globs; project disable-only — a project `true` warns and is ignored; a user/global agent's `tools: true` re-enables for its primary turn, subagent children keep the global restriction). Round 238: `"watcher"` (`watcher.ignore` globs) merges live (entries union across layers incl. project, negation refused; prunes search + `@` file list, explicit reads still work, no file watcher here). Round 239: `update` (`disable`/`notify`/`auto`, default notify) + legacy `autoupdate` merge live from trusted layers (project ignored + warned, as in OpenCode; `disable` = no check/network, `auto` checks + notifies only — no installer/signing). Round 240: `policies` + legacy `experimental.policies` merge live (below). Round 241: `permission.doom_loop` applies in config/agent maps (row 13). Still partial: managed/remote config, most other OpenCode keys Round 260: global `mcp.timeout`/`experimental.mcp_timeout` + per-server `timeout` objects merge live (below). Round 261: per-server `disabled`/`oauth: false`/`cwd`/`environment`/`protocol`/`codemode`/`pool` apply or are named not-applied (below). Round 262: `oauth.callback_port`/`redirect_uri`/`auth_server_metadata_url`/`client_secret` apply in desktop sign-in, secret in-memory/presence-only (below). Round 264: `compaction.tail_turns` applies (below). Round 265: `skills` (v2 array / v1 `{paths, urls}`) loads live (row 20; HTTP catalogs named not fetched). Round 281: custom `lsp` servers + built-in `extensions` remap from trusted layers (row 16). Round 289: `worktree.directory` merges live from trusted layers (row 43; project ignored + warned — a checkout must not choose where a checkout is written). Round 290: `subagent_depth` merges live (trusted/user later wins, project tighten-only lower, above 1 caps at 1 with a warning). Round 292: native V2 `media.image` merges live as the same limits (below). Round 293: native V2 `experimental.subagent_depth` merges live (below). Round 295: native V2 provider entry (`package`/`settings.baseURL`/`settings.apiKey`/`env`/model `disabled`) merges live + imports (below). Round 296: valid native V2 spellings win over v1 aliases for agents/commands/snapshots, deprecated `mode` map loads as primary agents (below). Round 297: command variants apply (below). Round 299: provider `env` fallback chain applies whole, first set wins at use time (below). Round 303: `boc import --ancestors` deep-merges the git-bounded ancestor chain under the named file, explicit opt-in only (below). Round 309: provider timeout keys merge live + import (below). Round 310: provider `setCacheKey` merges/imports the same trusted-only way. Round 311: provider `body` merges/imports the same trusted-only way, field-for-field, reserved keys refused (below). Round 312: per-model `models.<id>.body`/`headers` merge/import the same trusted-only way, applied after provider values (below). | Round 314: `models.<id>.modelID` alias applies (selectable key, wire id sent once, trusted-only, never Experiential Labs). Round 323: provider/model/variant `settings.encoding` applies (most specific wins, trusted-only, never Experiential Labs; gzip compresses, zstd stored frame does not shrink in this build). Round 324: provider `settings.transport` applies (`http` exact, `websocket` warned HTTP fallback, trusted-only, never Experiential Labs). Round 325: provider/model `settings.compaction.type` applies (`summary` exact local summary, `native` warned local-summary fallback, model wins over provider, trusted-only, never Experiential Labs). Round 327: model `family`/`type`/`releaseDate` apply (only chat models offered; a declared non-chat type leaves selection and refuses chat pre-send, trusted-only, never Experiential Labs). Round 328: declared `family` groups related models in the resolved/live listing, `boc models` heading + JSON `model_families`, and the desktop picker optgroups; no release-date sort invented. Round 329: provider/model/variant `settings.serviceTier` (v1 `options.serviceTier`) applies as Chat `service_tier`, most-specific-wins, trusted layers only (no agent option; a checkout cannot raise turn billing), Experiential Labs never. Round 330: provider/model `settings.parallelToolCalls` (v1 `options.parallelToolCalls`) applies as the default Chat `parallel_tool_calls`, only with tools and only when the turn set none (model over provider; explicit turn/agent/variant/flag/config wins), trusted layers only, Experiential Labs never. Round 331: provider/model `settings.temperature` (v1 `options.temperature`) applies as the default Chat `temperature`, only when the turn set none (model over provider; explicit turn/agent/variant/flag/config/body wins; `capabilities.temperature: false` withholds it), trusted layers only, Experiential Labs never. Round 332: provider/model `settings.topP` (v1 `options.topP`) applies as the default Chat `top_p`, only when the turn set none (model over provider; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 333: provider/model `settings.frequencyPenalty` / `settings.presencePenalty` (v1 `options.frequencyPenalty` / `options.presencePenalty`) apply as the default Chat penalties, only when the turn set none (model over provider field-for-field; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 334: provider/model `settings.topK` / `settings.minP` (v1 `options.topK` / `options.minP`) apply as the default Chat `top_k` / `min_p`, only when the turn set none (model over provider field-for-field; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 341: the expanded model selector object `{providerID, model, variant}` applies beside the string form (root trusted-only with the variant named not applied, JSON agent/command variant applies like `model#variant`, import/native carry the plain reference) (below).
| 6 | Config layering: remote / global / custom dir / project / `.opencode`, managed config, merge precedence, `OPENCODE_CONFIG(_DIR)` env | Partial | Own config file + project `.opencode` discovery for commands/agents/skills; round 221 agents merge live across project Markdown/JSON, user config, `OPENCODE_CONFIG(_DIR)` and global `~/.config/opencode` (first name wins, Markdown over JSON); round 222 `"formatter"` merges live (trusted layers may enable/define, project tightens only); rounds 224/226 `"small_model"`, providers, default model and MCP merge live across the trusted layers (user > `OPENCODE_CONFIG` > global, project provider/mcp/model ignored with a warning; `{env:NAME}` substitution, `{file:...}` never read). Round 227 provider lists merge tighten-only across layers incl. project. Round 228 `permission` layers merge the same way (trusted/user may loosen, project tightens only, a restriction in any layer sticks instead of later-wins). Round 229 `default_agent` merges user > `OPENCODE_CONFIG` > global, with project config a tighten-only suggestion (project/built-in agents only) when no trusted layer sets one. Round 231 commands merge live across the same layers (project Markdown > project JSON > user > custom > global > plugins). Round 232 `instructions` entries combine across global > custom > user > project (`.opencode` then root) and load after AGENTS.md; trusted/user may name `~/`/absolute paths, project entries confined to relative paths inside the project tree, URL entries dropped with a warning (not fetched). Round 233 `compaction` merges trusted/user field-for-field (project ignored + warned — a checkout must not decide when history is summarized/pruned; env kill switches win). Round 234 `snapshots`/`snapshot` merges trusted/user, later wins, v1 spelling wins within a layer (project ignored + warned). Round 235 `tool_output` merges trusted/user field-for-field; project fields apply only when they lower the effective limit (raise ignored + warned). Round 236 `shell` merges trusted/user, later wins (project ignored + warned). Round 237 `tools` entries combine global > custom > user > project (last matching entry wins; project entries disable only). Round 238 `watcher.ignore` entries union global > custom > user > project (tighten-only). Round 239 `update`/`autoupdate` merge trusted/user, later wins (project ignored + warned). Round 240 `policies` evaluate in reverse layer order (project .opencode, project root, global, `OPENCODE_CONFIG`, user; last match wins, broader overrides narrower). No managed/remote config, most other OpenCode config keys (references, warming…) ignored. (Correction: earlier rounds claimed a `BOC_CONFIG_DIR` env; none exists in code.) Round 260: MCP timeout defaults merge trusted/user only, project ignored + warned. Round 261: trusted per-server v2 fields merge live (project MCP still never contributes). Round 262: trusted OAuth sign-in fields merge live with `{env:…}` substitution in memory only. Round 265: `skills` entries combine global > custom > user > project (explicit entries highest precedence at load; project confined to relative project paths). Round 290: `subagent_depth` merges global > custom > user, project may only lower the effective depth. Round 293: `experimental.subagent_depth` merges the same way and wins within its layer. Round 294: native V2 `permissions` array merges ordered (last match wins in-layer, V1 map first where both coexist, project tighten-only, per-agent JSON/frontmatter too; `external_directory`/`execute` warn not applied). Round 295: native V2 provider entries merge from trusted layers only (project providers ignored + warned as before). Round 296: within a file a valid `agents` entry beats `agent` beats deprecated `mode` (primary), `commands` beats `command`, invalid V2 falls back to valid v1 warned by map name. Round 301: ancestor `.opencode` agent/command/skill discovery to the `.git` boundary (merged-config keys from ancestor files not merged yet) (below) Round 302: ancestor merged-config keys merge over the git-bounded chain, tighten-only, nearest wins for `default_agent`, sources named by distance (below)Round 303: ancestor import merges the same chain on explicit `--ancestors` opt-in, named file last (below) Round 309: provider timeouts trusted/user only, project ignored whole (below) Round 310: provider `setCacheKey` merges/imports the same trusted-only way. Round 311: provider `body` trusted/user only, project ignored whole (below). Round 312: per-model body/headers trusted/user only, project ignored whole (below). | Round 314: `models.<id>.modelID` alias applies (selectable key, wire id sent once, trusted-only, never Experiential Labs). Round 323: provider/model/variant `settings.encoding` applies (most specific wins, trusted-only, never Experiential Labs; gzip compresses, zstd stored frame does not shrink in this build). Round 324: provider `settings.transport` applies (`http` exact, `websocket` warned HTTP fallback, trusted-only, never Experiential Labs). Round 325: provider/model `settings.compaction.type` applies (`summary` exact local summary, `native` warned local-summary fallback, model wins over provider, trusted-only, never Experiential Labs). Round 327: model `family`/`type`/`releaseDate` apply (only chat models offered; a declared non-chat type leaves selection and refuses chat pre-send, trusted-only, never Experiential Labs). Round 328: declared `family` groups related models in the resolved/live listing, `boc models` heading + JSON `model_families`, and the desktop picker optgroups; no release-date sort invented. Round 329: provider/model/variant `settings.serviceTier` (v1 `options.serviceTier`) applies as Chat `service_tier`, most-specific-wins, trusted layers only (no agent option; a checkout cannot raise turn billing), Experiential Labs never. Round 330: provider/model `settings.parallelToolCalls` (v1 `options.parallelToolCalls`) applies as the default Chat `parallel_tool_calls`, only with tools and only when the turn set none (model over provider; explicit turn/agent/variant/flag/config wins), trusted layers only, Experiential Labs never. Round 331: provider/model `settings.temperature` (v1 `options.temperature`) applies as the default Chat `temperature`, only when the turn set none (model over provider; explicit turn/agent/variant/flag/config/body wins; `capabilities.temperature: false` withholds it), trusted layers only, Experiential Labs never. Round 332: provider/model `settings.topP` (v1 `options.topP`) applies as the default Chat `top_p`, only when the turn set none (model over provider; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 333: provider/model `settings.frequencyPenalty` / `settings.presencePenalty` (v1 `options.frequencyPenalty` / `options.presencePenalty`) apply as the default Chat penalties, only when the turn set none (model over provider field-for-field; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 334: provider/model `settings.topK` / `settings.minP` (v1 `options.topK` / `options.minP`) apply as the default Chat `top_k` / `min_p`, only when the turn set none (model over provider field-for-field; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 341: the expanded model selector object `{providerID, model, variant}` applies beside the string form (root trusted-only with the variant named not applied, JSON agent/command variant applies like `model#variant`, import/native carry the plain reference) (below).
| 7 | Providers: 75+ via Models.dev / AI SDK, OpenCode Zen | Partial | Presets incl. Zen, OpenRouter, Inferway, UncensoredLabs, Experiential Labs + config-only and (round 226) trusted-layer OpenCode providers in CLI + desktop picker, merged default model pre-selected (`crates/core/src/provider.rs`, `merged_config.rs`, `boc models`). Round 227: disabled/non-allowlisted providers are marked in `boc models`, excluded from the desktop picker, and refused in chat/small-model/agent/command model resolution. Round 267: read-only Models.dev catalog browsing in the CLI (`boc models --catalog [provider] [--search <text>] [--free] [--limit <n>] [--json]`, `crates/core/src/catalog.rs`) — explicit fetch of `https://models.dev/api.json` only, no key/config sent, nothing installed, a catalog entry chats only after the provider is configured here, configured/disabled providers marked, defensive parsing of the remote document (caps, control-char stripping, credential-free https URLs, valid env names); live-verified 330 providers / 10,230 models at capture. Round 268: the same read-only catalog browsing in the desktop — a Models.dev catalog modal (palette, `/catalog`) that fetches only on its explicit Fetch button (opening/searching/slash fetch nothing, query validated before any network, no key/config sent, nothing installed or auto-configured, 200-model bounded view marked configured/disabled against the merged config, remote strings escaped, older shell reads unavailable not empty; `browse_models_catalog` + core `catalog_view`). Round 295: a native V2 provider entry (`package`/`settings`/`env`) merges live from trusted layers and a config-disabled model leaves selection. Still partial: no auto-created providers from catalog entries, no live model discovery for most presets | Round 314: `models.<id>.modelID` alias applies (selectable key, wire id sent once, trusted-only, never Experiential Labs). Round 323: provider/model/variant `settings.encoding` applies (most specific wins, trusted-only, never Experiential Labs; gzip compresses, zstd stored frame does not shrink in this build). Round 324: provider `settings.transport` applies (`http` exact, `websocket` warned HTTP fallback, trusted-only, never Experiential Labs). Round 325: provider/model `settings.compaction.type` applies (`summary` exact local summary, `native` warned local-summary fallback, model wins over provider, trusted-only, never Experiential Labs). Round 327: model `family`/`type`/`releaseDate` apply (only chat models offered; a declared non-chat type leaves selection and refuses chat pre-send, trusted-only, never Experiential Labs). Round 328: declared `family` groups related models in the resolved/live listing, `boc models` heading + JSON `model_families`, and the desktop picker optgroups; no release-date sort invented. Round 329: provider/model/variant `settings.serviceTier` (v1 `options.serviceTier`) applies as Chat `service_tier`, most-specific-wins, trusted layers only (no agent option; a checkout cannot raise turn billing), Experiential Labs never. Round 330: provider/model `settings.parallelToolCalls` (v1 `options.parallelToolCalls`) applies as the default Chat `parallel_tool_calls`, only with tools and only when the turn set none (model over provider; explicit turn/agent/variant/flag/config wins), trusted layers only, Experiential Labs never. Round 331: provider/model `settings.temperature` (v1 `options.temperature`) applies as the default Chat `temperature`, only when the turn set none (model over provider; explicit turn/agent/variant/flag/config/body wins; `capabilities.temperature: false` withholds it), trusted layers only, Experiential Labs never. Round 332: provider/model `settings.topP` (v1 `options.topP`) applies as the default Chat `top_p`, only when the turn set none (model over provider; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 333: provider/model `settings.frequencyPenalty` / `settings.presencePenalty` (v1 `options.frequencyPenalty` / `options.presencePenalty`) apply as the default Chat penalties, only when the turn set none (model over provider field-for-field; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 334: provider/model `settings.topK` / `settings.minP` (v1 `options.topK` / `options.minP`) apply as the default Chat `top_k` / `min_p`, only when the turn set none (model over provider field-for-field; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 365: `boc models --verbose` adds per-model pricing/capability lines to the text listing (unknown named unknown); `--refresh` refuses by name (no on-disk models cache here, `--catalog` is the explicit browse).
| 8 | Custom providers (OpenAI-compatible base URL, headers, options) | Present | Custom endpoint + config providers; round 226 made the header claim real — `options.headers` (or direct `headers`) are sent on provider requests with `{env:NAME}` substitution, reserved `Authorization`/`Content-Type`/`Host`/`Content-Length` refused, names only in every listing; `apiKey: "{env:NAME}"` is an env reference, never a literal key; endpoint safety checks (`crates/core/src/config.rs`, `provider.rs`, `merged_config.rs`); round 295 the native V2 spelling (`settings.baseURL`/`settings.apiKey`, `package`, `env`) reads the same way, valid V2 winning over v1 in-entry Round 311: provider `body` fields merge into chat/stream requests under the turn's own fields (below). Round 312: per-model body deep-merges over provider body and model headers replace same-name provider headers on chat/stream (below). |
| 9 | Model variants, small model, per-provider options/timeout/cache | Partial | Reasoning variants where a preset defines them (Experiential `low/high/max` only), full sampling controls with flag/agent/config sources. Round 224: `"small_model": "<provider>/<model>"` (user config / `OPENCODE_CONFIG` / global OpenCode config, project ignored) runs session title generation (new CLI session / desktop "New session" first turn) and compaction summaries instead of the turn model, with fallback to the turn model then the derived title / extractive summary (`crates/core/src/small_model.rs`). Round 226: the small provider may be defined only in a trusted layer (resolution over the merged config). No Models.dev small-model default when unconfigured, limited provider options, small-model calls are not usage-recorded (non-streaming, like compaction summaries before). Round 230: per-agent `variant` (reasoning-level, or `model#variant`) and allowlisted `options`/`providerOptions`/top-level passthrough options (temperature/top_p/top_k/min_p/penalties/maxTokens/seed/reasoningEffort/parallelToolCalls/stop/responseFormat/toolChoice/textVerbosity→`verbosity`) apply in CLI + desktop with explicit flag/UI > agent > config precedence; arbitrary provider-body passthrough is refused (reserved/unknown keys warn by name, values never echoed) and custom/catalog variant names warn as not applied (rounds 267/268 browse the catalog read-only in CLI + desktop but do not resolve variants from it). Round 269: hidden `title`/`compaction` system agents govern their jobs ahead of `small_model` (trusted layers only; `summary` named not applied, no session-summary job yet). Round 277: agent variant/options also govern the subagent child's calls with the same precedence against the turn; catalog variant resolution still not done. Round 278: config-declared variants (v1 object + v2 array + `capabilities.reasoning.effort`, trusted/user layers only, allowlisted overlays, headers/body passthrough refused) resolve for primary + child under explicit/agent fields; Models.dev `reasoning_options` display read-only in catalog browsing and are never applied Round 304: a declared variant's `stop` sequences persist in native `config.json` across import and re-save (listings names-only; invalid persisted lists named in inspection, never sent) (below) Round 309: provider `timeout`/`headerTimeout`/`chunkTimeout` (options + V2 settings, ms or `false`, trusted/user only) merge, import and enforce provider-wide in chat/stream/models (below) Round 310: `setCacheKey` applies (trusted/user merge, V2 wins, import + native `set_cache_key` round-trip; `true` sends a stable conversation-head-derived `prompt_cache_key` on chat/stream bodies, `false`/absent send none — OpenCode's designated-provider default deliberately not adopted — and it is never sent to Experiential Labs; other package-specific `settings` keys still warn not applied). Round 311: provider `body` applies the same trusted-only way (reserved keys refused, never to Experiential Labs). Round 312: per-model `body`/`headers` apply after provider values the same trusted-only way. Round 313: per-variant `body`/`headers` apply after model values when that variant is selected for the turn/child, identity threaded and keyed by exact model+variant; per-variant package-specific `settings` and catalog variants still do not apply. | Round 314: `models.<id>.modelID` alias applies (selectable key, wire id sent once, trusted-only, never Experiential Labs). Round 319: provider/model/variant `settings.cache.ttl` applies on the OpenAI-Chat wire (`24h` → `prompt_cache_retention`, other durations → `prompt_cache_options.ttl`; variant wins over model over provider, configured `body` wins, unset byte-identical, trusted-only, never Experiential Labs; `warming` warns not applied). Round 320: provider/model `settings.reasoningEffort` applies as the default wire `reasoning_effort` (model over provider, turn/variant/body win, unset byte-identical, trusted-only, never Experiential Labs). Round 321: provider/model `settings.textVerbosity` (plus v1 `options.textVerbosity`) applies the same way as the default wire `verbosity`. Round 322: model v1 `options.reasoningEffort` applies the same way as the default wire `reasoning_effort` (usable V2 settings wins; `reasoningSummary`/`include` warn-only, Responses-API fields). Round 323: provider/model/variant `settings.encoding` none/gzip/zstd applies most-specific-wins on chat/stream bodies (gzip compresses; zstd stored frame, not shrunk in this build; unset/none plain JSON byte-identical). Round 324: provider `settings.transport` http/websocket parses provider-wide (`http` exact and byte-identical; `websocket` warns and falls back to HTTP, no WebSocket channel here). Round 325: provider/model `settings.compaction.type` summary/native parses (`summary` exact local summary; `native` warns and falls back to the local summary, no provider compaction endpoint contacted; model wins over provider). Round 327: model `family`/`type`/`releaseDate` parse and list; non-chat types are not offered for sessions and refuse chat pre-send. Round 328: declared `family` groups related models in listing and picker (first-appearance groups, original order inside, undeclared keeps its place); releaseDate listed, not sorted. Round 329: provider/model/variant `settings.serviceTier` (v1 `options.serviceTier`) applies as Chat `service_tier`, most-specific-wins, trusted layers only (no agent option; a checkout cannot raise turn billing), Experiential Labs never. Round 330: provider/model `settings.parallelToolCalls` (v1 `options.parallelToolCalls`) applies as the default Chat `parallel_tool_calls`, only with tools and only when the turn set none (model over provider; explicit turn/agent/variant/flag/config wins), trusted layers only, Experiential Labs never. Round 331: provider/model `settings.temperature` (v1 `options.temperature`) applies as the default Chat `temperature`, only when the turn set none (model over provider; explicit turn/agent/variant/flag/config/body wins; `capabilities.temperature: false` withholds it), trusted layers only, Experiential Labs never. Round 332: provider/model `settings.topP` (v1 `options.topP`) applies as the default Chat `top_p`, only when the turn set none (model over provider; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 333: provider/model `settings.frequencyPenalty` / `settings.presencePenalty` (v1 `options.frequencyPenalty` / `options.presencePenalty`) apply as the default Chat penalties, only when the turn set none (model over provider field-for-field; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 334: provider/model `settings.topK` / `settings.minP` (v1 `options.topK` / `options.minP`) apply as the default Chat `top_k` / `min_p`, only when the turn set none (model over provider field-for-field; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 335: provider/model `settings.seed` (v1 `options.seed`) applies as the default Chat `seed`, only when the turn set none (model over provider; explicit turn/agent/variant/flag/config/body wins), trusted layers only, Experiential Labs never. Round 336: provider/model `settings.maxTokens` (v1 `options.maxTokens`) applies as the default Chat `max_tokens`, only when the turn set none under either spelling (model over provider; explicit turn/agent/variant/flag/config/body wins; a declared `limit.output` still caps it and `maxTokensField` renames it), trusted layers only, Experiential Labs never. Round 338: provider/model `settings.responseFormat` / `settings.toolChoice` (v1 `options.responseFormat` / `options.toolChoice`) apply as the default Chat `response_format` / `tool_choice`, only when the turn set none (model over provider; explicit turn/agent/variant/flag/config/body wins; tool choice only beside final tools, response format suppressed on title/summary prose; specific-tool forms warn un-echoed), trusted layers only, Experiential Labs never. Round 339: provider/model `settings.responseFormat` `json_schema` object (v1 `options.responseFormat`) applies the same way as the default Chat `response_format` (bounded shape-validated schema, external `$ref` refused, label-only listing, higher text/json clears a lower schema), trusted layers only, Experiential Labs never. Round 341: the expanded model selector object `{providerID, model, variant}` applies beside the string form (root trusted-only with the variant named not applied, JSON agent/command variant applies like `model#variant`, import/native carry the plain reference) (below). Round 368: `boc chat --variant <name>` selects a declared variant (or reasoning level) directly, source `variant` (below).
| 10 | MCP local + remote servers, OAuth, tools | Present | Catalog one-click install, local stdio + remote HTTP, OAuth sign-in, permission-gated `mcp__<server>__<tool>` tools (`crates/core/src/mcp.rs`, `oauth.rs`). Round 226: servers in trusted OpenCode config install live under user `mcp.json`/`config.json` (user entry overlays field-for-field, a disable in any layer sticks, edit verbs refuse trusted-only servers by source); CLI auto-connects them in build mode; round 253 desktop lists installed non-catalog servers as cards beside the catalog and connects them live (tools/prompts/resources/subscriptions in desktop turns; disabled/policy-denied/problem entries refuse, round 255 custom OAuth signs in from its card through the same discovery/PKCE flow as the catalog (declared pre-registered client honoured identifiers-only, Bearer header wins, Disconnect signs out), no auto-connect on app start). Round 227: non-Authorization MCP headers are sent (reserved transport names refuse by name), and a configured per-server `timeout` (ms, 100–600000) bounds requests in CLI chat/check and desktop catalog connect (explicit `boc mcp check --timeout` wins; absent keeps our 120s default, not OpenCode's 5s) Round 260: per-purpose timeouts (startup/catalog/execution) by method in CLI + desktop. Round 261: `disabled`/`oauth: false`/`cwd` apply in CLI + desktop (catalog Connect refuses a configured disable), `protocol: 2026-07-28` refuses, explicit `codemode: true`/`pool: true` named not applied. Round 262: OAuth `callback_port`/`redirect_uri`/`auth_server_metadata_url`/`client_secret` apply in desktop sign-in (secret never serialized/shown). |
| 11 | MCP resources and prompts | Partial | Round 223: capability-gated catalog tools (`mcp__<server>__list_resources`/`read_resource`/`list_prompts`/`get_prompt`, disambiguated against real tool names) register beside a connected server's tools in CLI + desktop, permission-gated (default ask, never read-only so plan/subagents exclude them); `resources/list` + templates + `prompts/list` paginated/deduped/capped, lazy (connect never calls them), strict argument validation, content labelled server-supplied untrusted data, binary blobs omitted, a fetched prompt is tool output never an injected system/user message. `boc mcp check` reports capability flags + resource/template/prompt names and counts (URIs/descriptions/bodies never shown); desktop card names the catalog. Round 247: prompts as slash commands — `/<server>:<prompt>` in CLI chat, `boc commands expand` and desktop (custom same-name wins, arguments in declared order or `name=value`, fetched text becomes the turn prompt under a provenance header, stored as typed, `--no-mcp` refuses, dry-run contacts nothing, desktop lists connected prompts in the slash menu). Round 248: `@<server>:<uri>` resource attach in CLI + desktop composer/@ menu (listed URIs only, re-listed live; untrusted-data header, caps, stored as typed, `--no-mcp` refuses, dry-run contacts nothing). Round 249: template expansion — a typed URI expanding a live-listed `resources/templates/list` template attaches too (RFC 6570 matcher, variable values confined to their operator's character class, unexpanded placeholder refuses by name; desktop @ menu lists templates, pick selects the first placeholder). Round 250: argument completion — `completion/complete` suggestions for a prompt argument or resource-template variable while typing (capability-gated, previous arguments as context, results cleaned/capped, picking only fills the composer; `boc mcp complete`, desktop mention menu, `boc mcp check` reports the capability). Round 251: resource subscriptions — `resources/subscribe`/`unsubscribe` capability-gated (`resources.subscribe`), notifications cleaned/capped/queued, stdio delivers while idle (mid-request notifications queued, not discarded), streamable HTTP reply-piggyback only with the delivery shape stated (`can_deliver_idle_notifications`); `boc mcp subscribe [--watch <secs>] <id> <uri>` watches and prints updates, `boc mcp check` reports the capability, desktop card names it and the CLI verb. Round 252: desktop subscribe UI — Subscribe/Unsubscribe per connect-time-listed resource on the connected card (snapshot-bound in core, unlisted URI never echoed/probed, typed URI stays CLI), 2s notification poll while the catalog modal is open, watched updates toast + land on the card, delivery labelled `stdio-idle`/`http-reply-only`, params never forwarded. Round 254: HTTP idle GET stream — connect opens the spec's optional GET stream after initialize (same session/protocol/headers/credential, SSE-only Accept, bounded header wait); an accepted stream delivers notifications while idle via a reader task, a refusal/close leaves honest reply-piggyback-only delivery, three-state label `stdio-idle`/`http-idle-stream`/`http-reply-only` in CLI subscribe/check, desktop DTO and card copy. Round 256: bounded idle-stream reconnect — an accepted stream that closes reopens with `Last-Event-ID` (validated SSE `id:` only, replay is the server's), `retry:` hint clamped as a backoff floor, 5 consecutive failures end it reply-only, a refused first GET is never retried, label drops while reconnecting. Round 257: `listChanged` auto-refresh — a tools/resources/prompts list_changed note re-lists its catalog (coalesced per drained batch, capability-gated, list calls only, failed re-list keeps the old snapshot); desktop polling covers every connected server while the catalog modal is open and refreshed tools apply from the next turn, CLI subscribe refreshes/reports during its watch. Round 258: background polling — polling no longer stops when the catalog modal closes; while any server stays connected the UI drains the queue every 10s in the background (2s open, in-flight never overlapped, stops at the last disconnect), watched updates toast, refreshed/failed auto-refresh toasts when closed and lands on the card either way, catalog state refreshes without rendering a hidden modal. Round 259: watched-update OS notification — separate opt-in (`boc.notifyMcpUpdates`, off by default, `/notify mcp [status|on|off]` + Settings checkbox), fixed generic text with only the kind crossing the bridge (server name/URI never leave the app), hidden/unfocused only, one per poll batch and at most one per 30s, `list_changed` does not notify. Round 392: `boc mcp resources [--json] [--timeout <secs>] [<id>]` explicit listing (enabled/policy-allowed only unnamed, named disabled/policy/problem refuses pre-contact, list calls only, attachable only when `@server:uri` round-trips the mention parser) feeding the TUI picker. Missing: push into a session, URIs without `://` as mentions (`crates/core/src/mcp.rs`, `mcp_client.rs`, `mentions.rs`) Round 354: catalog `uri`/`name` non-empty and `get_prompt` arguments a strict string map, gate resource uri/prompt name; MCP agent arguments must be an object, gate resource the namespaced tool name. |
| 12 | Permissions allow / ask / deny, per-tool, bash glob patterns, `.env` defaults | Present | Persisted gate with pattern rules, `boc permissions list/allow/deny/ask/check/reset`, ask prompts never auto-answered (`crates/core/src/permissions.rs`) Round 354: every built-in/MCP tool's gate resource pinned (command/pattern/path/URL/query/skill/scope/count/tool name), never a `description` label or arguments JSON. |
| 13 | Per-agent permissions, `external_directory`, `doom_loop`, policies | Partial | Round 217: per-agent `permission:` overlay on the persisted gate (scalar/flow/nested pattern maps, glob patterns, last match wins, never persisted; project agent tighten-only so a checkout cannot auto-allow, config-dir agent may loosen; overlay deny refuses even under `--yes`) plus `tools:` removal (`crates/core/src/permissions.rs`, `agents.rs`). Round 218: `question` key applies (the tool exists); missing: `external_directory`/`doom_loop` keys warn by name (no counterpart yet), no policy layer then (added round 240); round 219 desktop turns carry the same overlay (stripped before the gate returns to app state, so it cannot leak into later turns); round 220 a mentioned/delegated subagent's overlay layers over the primary's (any deny denies, any ask asks, allow loosens only from a may-loosen layer with no sibling ask/deny); round 225 a built-in override's overlay follows the same trust shape (project tighten-only, user/global may loosen, per-turn, never persisted). Round 228: the top-level config `permission` key (decision string or tool→decision/pattern map, OpenCode aliases, MCP globs) merges live as overlay layers under the agent's map in CLI + desktop (primary, mentions, subagent children), trusted/global/`OPENCODE_CONFIG`/user may loosen, project tightens only, any deny/ask sticks across layers, deny beats `--yes`, patterns never shown (sources/tools/counts/trust in `boc permissions list|check`, dry-run, doctor, Settings); `boc import` carries it raw, config inspection shows tool names only, wholesale set/unset refuses. Round 240: `policies` — binary tighten-only statements (`provider.use`/`tool.use`/`mcp.use`/`skill.use`/`websearch.use` enforced, legacy `experimental.policies` + `integration.use` mcp:/skill: prefixes converted, broader layers override narrower, `tool.use` hard-denies after rules/overlays/`--yes`, counts only in summaries, patterns never shown; `integration.*`/`plugin.use`/`experimental.server.pair` warn not applied, no Console/managed source). Round 241: `doom_loop` applies — third identical consecutive call gated as `doom_loop` (default ask, scalar config/agent/persisted/policy decisions, project allow cannot switch it off; see Closed in round 241). Still missing: `external_directory` |
| 14 | Sessions: create/list/continue/fork/rename/delete/export/import | Present | Extensive: pin/archive/search/stats/dedupe/backup/restore/verify/compact/prune beyond OpenCode's set (`crates/core/src/sessions.rs`, `boc sessions …`) Round 359: `boc sessions export --sanitize` redacts transcript/file data keeping structure only, JSON marked sanitized and import refuses it (below). Round 361: desktop `/export [--sanitize] [markdown|json] [--sanitize]` through the native save dialog reusing core's exact sanitize (DEMO/older-shell refuse, never unsanitized fallback; below) Round 363: `boc sessions import --directory <dir>` binds the imported session to that existing folder (canonicalised, never created, worktree binding replaced, contradicts `--keep-project`; below). Round 364: `boc sessions [list] --max-count/-n --format table|json` limits/formats the list (first N of pinned/recent/archived order after filter, cut named, JSON limit fields only when set; below) |
| 15 | Share links (auto/manual/disabled, unshare, import from share URL) | Partial | Round 370 local-first: `boc share create/open/import/list/unshare` + `boc sessions share` + desktop `/share`/`/unshare` mint a self-contained redacted `boc-share:v1:` link/bundle (system/reasoning/images/summary/binding omitted, known secret shapes + home/project paths redacted, checksum + strict parse + re-redaction on open/import, local registry so unshare revokes in this library); config `share` manual/auto/disabled merges tighten-only (project disabled sticks, auto recognised never applied). Missing vs OpenCode: hosted public URL + sync (parked: external service/account/publishing decision), auto-share, recalling handed-out copies, `chat --share` (`crates/core/src/share.rs`) |
| 16 | LSP diagnostics, many language servers, config, LSP tool | Partial | Diagnostics for Rust + TypeScript, `lsp_diagnostics` tool, `boc lsp` (`crates/core/src/lsp.rs`). Round 279: OpenCode `lsp` config merges live (`false`/per-server `disabled` switches servers off, trusted `command`/`env`/`initialization` override the built-in launch, project config tighten-only; omitting it does not disable the on-demand gated tool here, unknown/custom server entries warn by name as not applied). Round 280: the `lsp` tool operations goToDefinition/findReferences/hover/documentSymbol/workspaceSymbol run on the same pooled servers/gate (outside-root results counted/omitted, config `lsp` permission/tools expand to both tools; `boc lsp query`). Round 281: trusted/user config defines custom servers (`command` + `extensions`, env/initialization, project disable-by-name only, incomplete named not applied) and remaps built-in extensions; they run diagnostics/operations/scans on the same pool/gate. Round 282: goToImplementation + prepareCallHierarchy/incomingCalls/outgoingCalls run too (incoming/outgoing prepare internally and send the first item back verbatim — protocol two-step, unlike OpenCode's position send; no usable item refuses honestly, never as no calls). Round 283: 28 of OpenCode's 34 built-ins defined (installed commands only, never downloaded; scans skip+name uninstalled); round 308: csharp/fsharp/julials/oxlint defined too (32 of 34; eslint/razor still custom-only — no standalone command); round 354: `lsp_diagnostics` strict shape (no silent whole-project widening/default timeout) and path+language gate detail, `lsp` detail pinned to known operation + every file spelling. Round 403: the web UI lists the session's resolved servers read-only (`GET /api/sessions/{id}/lsp`, row 38) — enabled/usable/detected/installed metadata only, listing spawns nothing. |
| 17 | Formatters (built-in + custom, format after write/edit) | Partial | Round 222: opt-in `"formatter"` config (`true`/`false`/named entries with `command` `$FILE` argv, `extensions`, `environment`, `disabled`), 26 of OpenCode's 26 built-ins in registered matching order (round 305: `htmlbeautifier` runs stdin/stdout, its only mode, with bounded validated write-back; round 307: `air` self-identifies as the R formatter before running), project-requirement detection (package.json dependency, biome/clang-format/ruff/ocamlformat config, composer Pint), custom entries after built-ins in config-object order (round 306), first success wins, failures reported by name+exit only. Runs after `write_file`/`edit_file` before the undo snapshot commits (CLI + desktop, discovered per turn); `boc formatters [list] [--json]`, Settings → Project context listing, dry-run preview. Safety deviation: only user/global/`OPENCODE_CONFIG` config may enable or define commands — project config is tighten-only (`false` / `disabled: true`), because a formatter command is code execution and several built-ins load project config that can be code. Round 243: `apply_patch` formats after each file too (row 27) Round 302: ancestor `formatter` disables apply over the same chain, tighten-only (below). Round 305: `htmlbeautifier` is the 26th built-in (`.erb`, stdin/stdout, empty/invalid/oversize output refused, project tighten-only). Round 306: custom entries match in config-object order (below). Round 307: `air` self-identification (below). Round 355: the completed `air` probe verdict is cached per binary identity/project/environment for the process lifetime (below). Round 404: the web UI lists the session's resolved formatters read-only (`GET /api/sessions/{id}/formatters`, row 38) — enabled/by/disabled/runnable/eligible metadata only, listing runs/probes nothing. |
| 18 | Custom tools (code-defined, e.g. `.opencode/tools`) | Partial | Round 371 trust-gated: JSON manifests (`<name>.json`) naming an executable/script argv, trusted user/global + opt-in project (`.boc/tools`, `.opencode/tools`), schema-validated args as JSON on stdin (never argv/shell), scrubbed env, cwd confinement, timeout/output caps, permission ask default, Plan/subagent excluded; `boc tools list/show/check` (check spawns nothing) + desktop Settings toggle/listing. Round 381: multi-tool manifest files (`tools` as the only top-level key, `<file>_<export>` names, per-export argv/schema/caps/env/cwd, gated by full name, all-or-nothing per file, cap 16/file + 64 combined, `context.export` dispatch). Round 382: invocation context — `context.sessionID`/`messageID`/`callID`/`agent`/`abort` on stdin (stored session or honest `null` when ephemeral, loop-assigned persisted assistant message ID, custom-agent or build/plan name, host-kills-process abort with pre-cancel spawning nothing, malformed identifiers dropped, env mirrors; share/sanitized exports strip message IDs). Round 389: distinct `context.worktree` beside `directory` (git worktree root containing the session folder — ancestor for a subdirectory session, linked checkout itself for a linked worktree/submodule, honest `null` outside a worktree; pure filesystem `.git`-marker walk, git never spawned, malformed marker stops at `null`, env mirror anti-spoofed). Round 399: read-only web custom-tool list (`GET /api/sessions/{id}/tools` — the tools a turn in the session would be offered, discovered over the stored folder with the same project-tools opt-in resolution as chat, as metadata only: command argv/env names/cwd/source paths never selected, listing executes nothing, no run route and no enable route — the opt-in is never flipped over HTTP; Tools panel in the page). Missing vs OpenCode: TypeScript/JavaScript definitions (named unsupported, never evaluated — no JS runtime), built-in shadowing (refused), an `AbortSignal` to poll/cooperative cleanup, camelCase export names (`crates/core/src/custom_tools.rs`, `docs/CUSTOM-TOOLS.md`) |
| 19 | Plugins (JS/TS local + npm, hooks/tools/integrations) | Partial | Markdown-command plugin folders and lifecycle hooks exist (`crates/core/src/hooks.rs`); round 405 the served web UI lists a session's hooks read-only (metadata only, project hooks disabled behind the opt-in, command/path/error text never selected, listing runs nothing, no run/enable route); no JS/TS plugin runtime — same security-review park as custom tools |
| 20 | Skills (`.opencode/skills`, `.agents/skills`, `.claude/skills`, global, permissions) | Present | Discovery + index in system prompt + `load_skill` tool + `boc skills list/show` (`crates/core/src/skills.rs`) Round 265: configured `skills` directories (v2 array / v1 `{paths, urls}`) combine across layers and outrank discovered sources (later entry wins; relative resolves against the project, trusted/user may name `~/`/absolute, project confined canonically inside the project, missing/not-a-directory named, duplicates loaded once; CLI chat + `boc skills`, desktop turn + Project context, merged summary/doctor/config inspection/import). Round 266: nested grouping directories (`teams/release/SKILL.md`) load from every source (discovered, configured, plugin), six directories deep at most, hidden/`node_modules` skipped, skill folders not searched inside, flat `.md` root-only, symlinks never followed, 2048-directory scan cap named. Honest limits: HTTP skill catalogs are not fetched/downloaded (warned by layer, no config-named network fetch/cache here); frontmatter `name` still wins over the folder with a mismatch warning. Round 301: ancestor skill discovery to the `.git` boundary, nearest wins, configured dirs still outrank (below) Round 353: `load_skill` strict shape (unknown keys/junk or empty `resource` refuse by name instead of loading the whole skill) and the `skill` gate resource is the skill name, never the arguments JSON. Round 400: read-only web skill list (rows 38/20; index metadata only, no load route — see row 38). |
| 21 | Themes (built-in set + custom theme JSON) | Partial | System/light/dark + many appearance preferences in the near-black design; no custom theme files, no OpenCode theme import |
| 22 | Keybinds (leader key, full remapping, TUI config) | Partial | Fixed desktop shortcuts (listed in-app); no remapping or leader-key config |
| 23 | Terminal / PTY | Present | Desktop terminal tabs with real PTY (`crates/core/src/terminal.rs`); round 236 a configured `shell` (trusted/user config) opens new tabs, absent keeps `$SHELL`/`%COMSPEC%`; the CLI has no embedded terminal (it runs in yours) |
| 24 | Diff review, undo/redo, snapshots | Present | Per-hunk accept/reject, undo/redo, snapshot store, `boc diff`/`diff apply` (`crates/core/src/diff.rs`, `snapshots.rs`) |
| 25 | Compaction / context management | Present | Manual + threshold compaction, context meter, per-turn budget preview (`crates/core/src/compaction.rs`). Round 233: OpenCode `"compaction": {"auto", "prune", "reserved"}` merges live from trusted layers + user config (field-for-field, per-field sources in Settings/dry-run/doctor; project config ignored + warned; `OPENCODE_DISABLE_AUTOCOMPACT`/`OPENCODE_DISABLE_PRUNE` win) — `auto: false` disables automatic compaction only (manual `/compact` still works), `reserved` is the buffer below the known context window (off the 100k default when unknown, floored), `prune: true` replaces old large tool outputs outside the kept tail with a labelled placeholder before any summary call (prune-only turns remove no messages and say so in CLI/UI). Round 263: `keep.tokens` (v1 alias `preserve_recent_tokens`) keeps ~that many estimated recent tokens beside the summary (summary plan + prune tail, orphan-safe) and `buffer` (`"1%"`–`"99%"` or token count) sets the free-window share, merged as a unit with `reserved`; `background` still warns as not applied, manual `/compact` keeps its explicit message count. Round 264: v1 `tail_turns` caps the kept tail at that many recent user turns on top of the token/count tail (both caps, keeps-less wins; summary plan + prune tail; prior summary is not a turn; v2 dropped it like `prune`, honoured here for migrated configs) |
| 26 | Todos | Present | `todo_write`/`todo_read`, persisted per session, carried over on continue (`crates/core/src/todos.rs`); round 352: strict argument shape (unknown/conflicting keys refuse by name un-echoed, unknown status/priority no longer echo the value, one-line content) and a count-only permission resource, never the contents |
| 27 | File tools: read/edit/write/grep/glob/list, `@` mentions | Partial | `read_file`/`edit_file`/`write_file`/`search` + `@path` mentions with outcomes (round 220: a bare `@agent` token invokes the subagent instead of attaching a same-named file; `@"name"` attaches the file). Round 238: `watcher.ignore` globs prune the search walk and `@` file list (explicit reads/mentions still work). Round 243: `apply_patch` (`patchText` envelope: Add/Update+Move/Delete, validate-all-before-write, exact context, per-file snapshots/formatters, `edit` permission gate with paths-only detail; offered beside write/edit, no model-family swapping, no fuzzy matching). Round 344: `glob` tool applies (pattern/path/hidden/limit default 100, read-only, plan/children included, permission checks the existing `search` gate, each search-family `tools:` key disables search, glob and grep; path order not mtime, no brace expansion, symlinks never followed, gitignore/watcher/build dirs honoured). Round 345: `grep` tool applies (regex pattern, literal/caseSensitive/include/path/limit default 100 matching lines, read-only, plan/children included, permission checks the existing `search` gate with the pattern as resource, each search-family `tools:` key disables all three; linear-time `regex` engine already in the tree, pattern/program caps, lookaround/backreferences refuse un-echoed, literal `search` unchanged). Round 346: `read_file` lists directories (OpenCode `read` semantics: non-recursive, `.` is the root, `filePath` alias, entries one per line with `/` for directories and `@` for symlinks never followed/disclosed, case-insensitive order, hidden/gitignored/build entries included on an explicit read, `offset`/`limit` page entries, default page at most 2,000, 50,000-entry scan cap refusing with the true count, sandbox/`read` gate unchanged, regular-file reads byte-identical; offset stays 0-based, no image/PDF pass-through). Round 347: explicitly paged file reads are numbered pages (header with line count, 1-based `N: ` prefixes not part of the file, 2,000-line/50 KiB page caps inside `tool_output`, lines shortened after 2,000 characters, showing/continue note, empty/past-end/`limit: 0` stated; paged format changed from bare lines, while a whole read with neither paging argument stays exact and unnumbered for `edit_file`/`apply_patch` safety — the stated deviation from OpenCode numbering every text read). No separate list tool (current OpenCode docs have `read` list directories), no ripgrep engine Round 348: `edit_file` applies OpenCode `edit` `replaceAll` + `filePath`/`oldString`/`newString` spellings (and `write_file` `filePath`): default unique-match behaviour/output unchanged, `replaceAll: true` replaces every exact occurrence with the count reported, old must differ from new (no-op now refuses), conflicting/junk spellings refuse by name un-echoed, sandbox + `edit` gate path resource unchanged; exact matching only (no fuzzy replacers), no read-first prerequisite. Round 353: `read_file`/`write_file`/`edit_file`/`apply_patch` strict shape (unknown keys, junk fields and disagreeing spellings refuse by name, nothing changed) and the gate resource is the target path(s), never a `description` label or the arguments JSON. Round 354: `search`/`glob`/`grep` strict shape (unknown/junk/disagreeing spellings refuse by name un-echoed, non-string `path` no longer widens to the whole project) and pattern-pinned gate resource. |
| 28 | Bash tool with permission patterns | Present | `bash` tool, pattern-gated, timeout/output caps (`crates/core/src/tools.rs`); round 236 it runs through the configured `shell` (trusted/user config, known shells with known one-shot argument styles: `cmd /C`, `pwsh -Command`, the rest `-c`), as do `!shell` and `boc run`; round 349 it accepts OpenCode's `description`/`workdir` (`cwd` alias, sandboxed inside the root) and millisecond `timeout` beside `timeout_secs`, with junk or conflicting arguments and `background: true` refusing by name and the 30s default / 300s cap unchanged; round 354: unknown keys (e.g. `env`) and empty command refuse by name, command pinned as gate resource even when junk/missing. |
| 29 | Web fetch / web search tools | Present | `web_fetch`/`web_search`, untrusted-content marking, `boc web …` (`crates/core/src/web.rs`); round 342 `websearch` config applies: `false` removes `web_search`, trusted/user `{provider: exa/tavily/random}` selects the backend (keys env-only, random fails over, project may only disable), claude-agent/plugin providers warn not applied; round 343: firecrawl/parallel/tinyfish/perplexity apply the same way (documented endpoints, env-only keys, random includes every keyed provider; TinyFish key required here despite OpenCode listing it optional); round 350 `web_fetch` takes OpenCode's `format` (markdown/text/html) and `timeout` seconds (max 120, capped at the configured client timeout, unset byte-identical — markdown/30s defaults not adopted), junk/unknown args refuse by name, URL pinned as gate resource, SSRF/binary guards unchanged for every format; round 354: `web_search` strict shape like `web_fetch`, query pinned with tool-name fallback. |
| 30 | Question tool (model asks the user structured questions) | Present | Round 218: `question` tool (1–4 questions, header/options/`multiple`, custom answer always available, dismiss cancels) in desktop modal + interactive CLI terminal (`crates/core/src/question.rs`); read-only so plan mode may ask; subagents never get it; non-terminal CLI turns do not offer it (model asks in prose); `--yes`/`--deny-asks` never answer it; permission `question` defaults allow, persisted/agent deny still refuses; round 352: OpenCode `custom` (default true; `custom: false` = listed labels only, enforced in core validation, modal field hidden, CLI re-prompts, dismiss still cancels) and a count-only permission resource, never the question text |
| 31 | Image attachments | Present | Desktop attach + `boc chat --image`, stored with the session, named (not base64) in Markdown export. Round 291: `attachment.image` limits merge live (trusted/user field-for-field, project tighten-only; configured limits refuse oversized images by name — no resize codec, stated; unconfigured keeps built-in byte caps). Round 292: native V2 `media.image` spelling merges the same way (valid media field wins over attachment within a layer, invalid overrides nothing, project media tighten-only). Round 414: web composer + `boc attach --image` attach through the same validation/staging/`--image` child path  |
| 32 | Clipboard integration | Partial | Copy buttons everywhere they matter; clipboard-image paste in desktop + web composer (round 414; staged chips, core caps); no OSC52/terminal clipboard handling, no TUI clipboard-image paste |
| 33 | Notifications / attention / sounds | Partial | Desktop notification + tray preferences exist; no sound/attention-signal config, shell uncompiled here (see below) |
| 34 | Updates (auto / notify / disable, upgrade command) | Partial | Check-only stub with honest `can_install: false` (`crates/core/src/update.rs`). Round 239: config `update` disable/notify/auto + legacy `autoupdate` honoured in CLI + desktop (`disable` = no check/network, `auto` = check + notify only, stated in the result). Parked: update channel + signing + actual installation/upgrade command are Nibal's |
| 35 | Desktop shell: tray, window behavior, file tree, review comments | Partial | Tauri shell + tray/window prefs written, **uncompiled on this VM** (webkit2gtk/gtk dev libraries missing) — no runtime claim until Nibal's HP compile. No file-tree/review-comment parity yet |
| 36 | TUI (full terminal UI) | Partial | Round 372: `boc tui` — sessions sidebar (list/select/create, shared DB), streaming transcript, composer editing/history, Tab Build/Plan, Shift+Tab agent, Ctrl+O model / Ctrl+G agent pickers, permission/question overlays, read-only diff, status/help, resize, safe terminal restore, non-TTY refusal; turns run through `boc chat --json` (bridge env) so config/agents/permissions/MCP/custom tools/preset guards are the CLI's own. Round 378: prompt queue (Enter mid-turn queues, cap 10, session/mode/agent/model captured at queue time, FIFO drain on clean finish, held on stop/failure/other-session head, `/queue` status/clear/remove/edit/send-next strict). Round 380: `@` autocomplete in the composer (mention-position tokens only, invocable subagents first then project files in desktop ranking/caps, core gitignore/watcher-aware file snapshot cap 2000 refreshed after each turn, Enter/Tab inserts text only with quoted form when needed or agent-named, Esc dismisses without stopping a turn, no-match Enter sends as typed, permission/question overlays close it). Round 391: image/file attach picker (Ctrl+F / `/attach [status|clear|remove <n>]`, filterable launch-folder snapshot in `@`-menu ranking, Enter toggles and stays open, cap 16, pending files captured into the submitted/queued request and riding as `chat --file=<path>` under core validation, `/queue edit` merges them back, session switch drops them named, picker refuses when the open session is bound to another folder so a launch-relative path cannot attach a same-named file elsewhere; picking reads nothing). Round 392: MCP resource picker (Ctrl+R / `/resources`, the explicit ask that connects enabled, policy-allowed servers to list resources/templates only via `boc mcp resources --json --timeout 15` — never on startup or `@` typing, disabled/policy/problem skipped uncontacted, nothing read; Enter inserts `@server:uri` text only, template placeholders named, not-round-trippable URIs labelled not attachable and refused in place). Missing vs OpenCode: MCP resources in the `@` menu itself (deliberate: listing there would spawn-to-list), per-hunk diff accept, fuzzy palette, proven Windows terminal behaviour (`crates/cli/src/tui.rs`, `docs/TUI.md`) |
| 37 | CLI: `run` with `--model/--agent/--continue/--session/--fork/--share/--format json/--attach/--auto`, file attach | Partial | `boc chat` covers model/agent/continue/session/fork/JSON output/image attach; `--share` missing (row 15 local-first round 370); attach exists as `boc attach` (round 373) and round 374 adds the `run --attach <url>` spelling (translated to canonical attach argv; `--continue`/`-c` resumes the server's newest non-archived session, `--auto` is the ask-only `--yes` with deny rules still refusing, `--format json` is `--json`; `--share` over attach refuses by name; round 418 `--file`/`-f` over attach uploads local text files (below); round 375 `--fork` branches the `--session`/`--continue` session on the server before the first turn and `--variant <name>` rides the turn body to the chat child's own `--variant`, on both `boc attach` and `boc run --attach`), plain `boc run` stays the shell runner; round 362 `--archived` creates a fresh/worktree/fork session already archived (atomic stamp, preview + `--json` named, continuing needs explicit unarchive) Round 368: `--variant <name>` selects a reasoning level or a trusted-config declared variant directly on the turn (beats agent/command variant layers, explicit sampling flags win field-by-field, undeclared/disabled named variants refuse pre-storage/contact, Experiential Labs low/high/max only) (below).Round 369: `--file`/`-f <path>` attaches files to the turn (text under the @path caps, image content as an image, confined to the turn root, unattachable files refuse pre-storage/contact) (below). |
| 38 | `serve` / `web` / `attach`, IDE extension, built-in browser | Partial | Round 373 local-first: `boc serve` loopback-by-default (127.0.0.1:4096; non-loopback refuses without `--allow-non-loopback` + warning) with a required auth token (env/`--token-file`/generated printed once), HTTP JSON API (health/status/models/agents/sessions/messages) with SSE turn streaming and permission/question bridging, hardened (Host/Origin checks, no CORS grant, header/body caps, exact-match routes, rate/concurrency caps); `boc webui` serves the near-black web UI locally with no external assets (`boc web` stays fetch/search here; `--open` only on request); `boc attach` is the terminal client (loopback URL by default, remote needs `--allow-remote`); `boc acp` is a minimal ACP stdio JSON-RPC surface (initialize/session/new/session/prompt/session/cancel, permission reverse requests). Turns run through `boc chat --json` (bridge env) so config/agents/permissions/MCP/custom tools/preset guards are the CLI's own (`crates/cli/src/serve.rs`, `docs/SERVE.md`). Missing vs OpenCode: no packaged IDE extension (packaging/marketplace is a product decision), no built-in browser, no hosted/TLS mode, web UI is leaner than desktop (read-only diff review round 387, read-only settings round 388; no terminal), ACP has no audio blocks or client filesystem/terminal capabilities; round 374: `run --attach` spelling lands with `--continue`/`--auto`/`--format`; round 375: `POST /api/sessions/{id}/fork` + turn-body `variant`, `--fork`/`--variant` on attach/run-attach, web-UI Fork button + variant field; round 376: ACP `session/load` real (`loadSession: true`, strict params, stored-folder trust check, archived/child refusals, history replay before the result with system omitted, prompt-after-load through the same chat bridge); round 377: ACP image prompt blocks real (`promptCapabilities.image: true`, strict block parsing, core validation pre-staging, private temp staging into the child's `--image` path, uri metadata never fetched, stored images replay as image blocks when still valid); round 379: ACP embedded-context blocks real (`promptCapabilities.embeddedContext: true`, strict text-resource parsing, verbatim inline under a client-supplied-data provenance header, uri a label never fetched/opened with credentials/query refused, binary blob and non-text mimeType refuse, resource_link still refuses); round 383: ACP `session/resume` real (`sessionCapabilities.resume: {}`, same strict params/trust checks as load via one shared attach path, stored history not read and never replayed, empty result, prompt-after-resume through the same chat bridge); round 384: ACP `session/list` real (`sessionCapabilities.list: {}`, discovery only, metadata only, listed set is exactly the loadable/resumable set — top-level, non-archived, stored folder absolute and present — `cwd` filter, 100/page, opaque filter-bound cursor, unadvertised `archived` filter refuses); round 385: ACP `session/close` real (`sessionCapabilities.close: {}`, detach-only — saved session kept, never deleted/archived, store untouched, still listable and loadable/resumable, prompt-before-reattach refuses; closing the running session mid-prompt cancels its turn with the close answer after the prompt result, closing another leaves the turn alone; unattached/unknown/already-closed close succeeds; strict `sessionId`/`_meta` params, malformed close cancels/closes nothing); round 386: ACP `session/fork` real (`sessionCapabilities.fork: {}`, core fork — transcript/todos/summary, never usage/pin/archive, source unchanged, branch attached and promptable at once, no history replayed, shared stored-session validation with load/resume so the forkable set is exactly the listable set, unadvertised `additionalDirectories`/`systemPrompt`/`configOptions`/`cursorId` refuse by name, mid-prompt fork answers busy and copies nothing; `session/delete` still unadvertised); round 387: read-only web diff review (`GET /api/sessions/{id}/diff` — stored-session folder only, no query/path widening, hardened git like core `git_diff`, capped, untracked contents never shown; Diff button/panel in the near-black page, text-only render; ACP `session/delete` re-checked against documented ACP/OpenCode shape and kept unadvertised — no confirmation field, every other delete here confirm-gated); round 388: read-only web settings (`GET /api/settings` — allowlisted summary only, config/provider/MCP structs never serialized so keys/URLs/commands/headers cannot appear, malformed labels drop to null, unreadable config named, no query selector, no edit route; Settings button/panel in the near-black page, text-only render; web terminal still not added — a shell is not read-only); round 390: ACP `additionalDirectories` inside the session folder (`session/new`/`load`/`resume`/`fork`, up to 16 absolute existing roots canonically inside the folder — a subset of what the turn could already reach, so no access widened and nothing persisted; an outside root, symlink escape, relative/missing/non-string entry or over-cap list refuses by index un-echoed before anything is created/attached/copied; `session/new` strict like the stored-session methods, `systemPrompt` still refuses by name) Round 393: read-only web session search (`POST /api/sessions/search`, query in the JSON body never the URL, core full-text search with stored system messages excluded, archived/child hits labelled, explicit ask only in the sidebar); round 394: read-only web task list (`GET /api/sessions/{id}/todos`, stored checklist + counts, no query selector, no edit route, unknown session 404, cleaned/capped items, Tasks panel). Round 395: read-only web session usage (`GET /api/sessions/{id}/usage` — provider-reported totals/by-model/by-kind/recent, unknown pricing named, no query/edit/reset route, unknown session 404; Usage panel in the page). Round 396: read-only web child-session list (`GET /api/sessions/{id}/children` — stored subagent children oldest first as metadata only, project path/transcript bodies withheld, no query/edit route, unknown session 404, child-of-child honest empty; Children panel with inspect-only child view, composer stays on the parent). Round 397: read-only web session summary (`GET /api/sessions/{id}/summary` — stored on-demand summary text/model/covered count with `stale` vs the current count, no query/generate/edit/delete route, unknown session 404, never-summarized honest empty; showing it contacts no model, generating stays the explicit desktop/CLI job; Summary panel in the page). Round 398: read-only web custom-command list (`GET /api/sessions/{id}/commands` — the `/name`s a turn in the session would expand, discovered over the stored folder as metadata only, bodies/source paths never selected, warning/load-error text counted not echoed, no query/create/edit/delete/expand route, unknown session 404, vanished folder 409, MCP prompt commands unlisted because listing them would connect to servers; Commands panel fills the composer and never sends). Round 399: read-only web custom-tool list (`GET /api/sessions/{id}/tools` — code-defined tools a turn in the session would be offered, discovered over the stored folder with chat's own project-tools opt-in resolution, as metadata only, command argv/env names/cwd/source paths never selected, warning/load-error text counted not echoed, no query/run/enable/edit/delete route (`?enable=` refuses by name), unknown session 404, vanished folder 409; Tools panel in the page, no run or enable control). Round 400: read-only web skill list (`GET /api/sessions/{id}/skills` — skills a turn in the session would be offered, discovered over the stored folder with configured `skills` directories from merged config and `skill.use` policy denies removed as chat removes them, as index metadata only, bodies/resource names/allowed-tools text/source paths never selected, warning/load-error/merged-config text counted not echoed, policy-denied counted never named, no query/load/install/edit/delete route (`?load=` refuses by name), unknown session 404, vanished folder or unreadable config 409; Skills panel in the page, no load control). Round 401: session-scoped web agent list + picker (`GET /api/sessions/{id}/agents` — agents a turn in the session would resolve over its stored folder with merged `default_agent` resolved as chat resolves it, metadata only, prompts/permission patterns/source paths never selected, warning/error text counted/flagged not echoed, no query/create/edit/delete route (`?prompt=` refuses by name), unknown session 404, vanished folder or unreadable config 409; picker rebuilt on session switch offering only visible enabled primary-usable agents with the default named, Agents panel choose-only-sets-picker, never sends). Round 402: read-only session MCP list (`GET /api/sessions/{id}/mcp` — servers a turn in the session would be configured with over its stored folder merged config, metadata only, URLs/commands/args/env/header names+values/OAuth fields/cwd never selected, policy-denied counted never named, listing connects/spawns/signs-in nothing, no query/connect/enable/auth/delete route (`?connect=` refuses by name), unknown session 404, vanished folder/unreadable config 409; MCP panel, no connect control). Round 403: read-only session LSP list (`GET /api/sessions/{id}/lsp` — language servers a turn in the session could use over its stored folder merged `lsp` config, metadata only, commands/args/env names+values/initialization/override values/found paths never selected, listing spawns/downloads/diagnoses nothing, installed/detected are presence/extension checks only, no query/run/enable/install/delete route (`?run=` refuses by name), unknown session 404, vanished folder/unreadable config 409; LSP panel, no run control). Round 404: read-only session formatter list (`GET /api/sessions/{id}/formatters` — formatters a turn in the session would try after a write/edit over its stored folder, metadata only, program/args/env names+values/warning text never selected, listing runs/probes nothing, eligible is config state only, no query/run/enable/edit/delete route (`?run=` refuses by name), unknown session 404, vanished folder/unreadable config 409; Formatters panel, no run control). Round 405: read-only session hook list (`GET /api/sessions/{id}/hooks` — hooks a turn in the session would run over its stored folder, user always on, project only with the persisted/env opt-in, metadata only, command/source path/load-error+warning text never selected, listing runs nothing, no query/run/enable/edit/delete route (`?run=`/`?enable=` refuse by name), unknown session 404, vanished folder/unreadable config 409; Hooks panel, no run/enable control). Round 406: read-only session instruction list (`GET /api/sessions/{id}/instructions` — instruction files a turn in the session would load over its stored folder plus merged `instructions` entries, user/ancestor/project chain then configured in listed order, metadata only, content/full paths/entry/load-error+warning text never selected, listing adds nothing to any context, no query/show/edit/delete/init route (`?show=` refuses by name), unknown session 404, vanished folder/unreadable config 409; Instructions panel, no show control). Round 407: read-only session permission list (`GET /api/sessions/{id}/permissions`; persisted rules + config `permission` layers + `policies` for the session folder, metadata only, pattern/resource/path/warning text never selected, listing writes/decides nothing, no query/check/allow/deny/remove/reset route (`?check=`/`?allow=` refuse by name), unknown session 404, vanished folder/unreadable config or rules file 409; Permissions panel, no check/edit control). Round 408: read-only session memory list (`GET /api/sessions/{id}/memory` — memory files a turn in the session would load over its stored folder plus the config dir, user root/topic then project root/topic, metadata only, content/full paths/load-error text never selected, remember targets flagged, listing adds nothing to any context and writes nothing, no query/show/search/add/delete route (`?show=`/`?search=`/`?add=` refuse by name), unknown session 404, vanished folder/unreadable config 409; Memory panel, no show/add control). Round 409: read-only session worktree list (`GET /api/sessions/{id}/worktrees` — the repo's main/linked checkouts over the session's stored folder, metadata only, full paths/lock-reason text/dirty file names never selected, dirty and bound sessions counted, listing creates/removes/prunes nothing, no query/create/remove/prune route (`?create=`/`?remove=`/`?prune=` refuse by name), unknown session 404, vanished folder/unlistable repo 409, non-repo folder honest `is_git_repo: false`; Worktrees panel, no create/remove control). Round 410: read-only session provider list (`GET /api/sessions/{id}/providers` — merged-config resolved providers/models over the session's stored folder, metadata only, base URLs/keys/header names and values/body fields never selected, key values never read, disabled reason kind and default/small models named, listing contacts nothing and spends nothing, no query/set/enable/disable/key route (`?set=`/`?enable=`/`?key=` refuse by name), unknown session 404, vanished folder/unreadable config 409; Providers panel, no set/key control). Round 412: read-only session config summary (`GET /api/sessions/{id}/config` — the 17 effective merged-config sections a turn would run under, safe scalars/counts/mode names/layer kinds only, shell command/watcher patterns/worktree directory/policy resources/source paths and env names/warning text never selected, listing runs/contacts/checks/spends nothing, no query/set/edit/apply route (`?set=`/`?edit=`/`?apply=` refuse by name), unknown session 404, vanished folder/unreadable config 409; Config panel, no set/edit/apply control). Round 413: read-only library stats (`GET /api/stats` — recorded usage/tool-outcome aggregates in four fixed UTC slices, totals/sessions/active days/by-model/by-kind/by-tool, unknown pricing named, attribution ids/project paths never selected, listing contacts/spends nothing, no query/edit/reset/export route (`?days=`/`?year=`/`?project=` refuse by name); Stats panel, library-wide, no edit/reset/export control). Round 414: image attachments in the web composer + attach clients (Attach/paste/drop chips, `boc attach --image`/`run --attach --image`, strict `images` turn-body field, client name/path never kept/echoed, core validation, private staging to the chat child as `--image=<path>`, 16 MiB body cap only for an authenticated turn route). Round 415: web session organisation — `POST /api/sessions/{id}/rename|pin|archive` (core rename/set_pinned/set_archived, strict one-field bodies, junk un-echoed, running-turn 409) with Rename/Pin/Archive buttons in the page, so an archived session is no longer a browser dead end. Round 416: web manual compaction — `POST /api/sessions/{id}/compact-history` (core `compact_messages_manual`, offline extractive, no model/spend; preview by default, `confirm: true` applies, counts-only response, strict refusals, running-turn 409) with a Compact preview/confirm button in the page. Round 417: web library maintenance — `POST /api/sessions/maintenance` (dedupe-archive/dedupe-delete-archived/archive-stale/prune/compact-db, core plan/apply pairs, preview by default, `confirm: true` applies, counts/capped candidate ids only, strict per-action fields, any running turn 409) with a Maintenance panel in the page.; round 418: text-file attachments in the web UI + attach clients (`files: [{name, content}]` turn body, bare-name label only, core `attach_text_contents` caps exactly like `--file`, private staged manifest named to the chat child by bridge env, stored prompt as typed; `boc attach --file`/`-f` and `run --attach --file` read local text client-side, bare name only sent) |
| 39 | Auth: `auth login/list/logout` for providers | Partial | Keys via env var, OS keyring, or config; MCP OAuth sign-in. Round 356: `boc auth [list\|ls] [--all] [--json\|--format json\|default]` lists authenticated providers by primary key source (env chain, then OS keyring, then literal config key; also-present sources and disabled-by-config named, unreadable keyring unknown never absent, values and argument values never echoed) and `boc auth logout <provider>` previews by default, `--yes` deleting only the keyring entry and naming any env/config key that still authenticates; help/completions carry it. Still missing: `auth login` (interactive secret entry) and subscription/OAuth provider flows, `providers` alias, account switch; credential export deliberately not built (would print secrets) |
| 40 | Stats / cost (`stats --days/--year/--models`) | Partial | `boc usage` + `boc sessions stats` report tokens/cost where pricing is known, unpriced calls counted; round 272 records title/compaction/summary job usage by kind beside turn steps and round 273 records subagent-child steps as kind `subagent` on the parent session (`by_kind`, recent kind labels) and round 275 attributes them to the stored child session (child scope shows the subset, library/parent count once, pre-275 rows unattributed). Round 284: `boc stats [--days <n>|--all] [--models [<n>]] [--limit <n>] [--cost] [--project <path>] [--json]` slices recorded usage by UTC calendar-day window and/or project binding with a per-model table and cost block (below). Round 288: `--year <YYYY>` slices that whole UTC calendar year (mutually exclusive with `--days`/`--all`, strict four-digit 1970–9999, JSON `window.year`/`end_date`) and the desktop panel gains a This year (UTC) preset (below). Round 287: the cache/reasoning split records as reported (cache read/write inside prompt, reasoning inside completion; reporting counts + cached-input share over reporting calls only; cost still at the input rate, no cache price known). Round 286: tool outcomes (name + ok/error only, never arguments/output; unusable names counted under a sentinel, errors include denied/refused calls, child tools parent-owned) record locally in CLI + desktop and slice as `boc stats --tools [<n>]` + the desktop slice's Tools table; pre-286 outcomes were not recorded and are not reconstructed. Round 285: the desktop usage panel slices the same way (All time/Today (UTC)/7/30 days + This-project toggle via `get_usage_stats`, core-validated, older shell unavailable not empty; arbitrary days/model caps/cost averages stay CLI; round 288 adds This year (UTC), arbitrary years stay CLI) Round 276: child steps record against the provider/model the child actually ran on (applied agent model priced from that preset). Round 413: the served web UI shows the same aggregates read-only in fixed UTC slices (today/7/30 days/all time; arbitrary windows/project slices stay CLI/desktop). |
| 41 | `init` / AGENTS.md generation | Present | `boc init` writes AGENTS.md; instructions load into every turn (`crates/core/src/instructions.rs`) |
| 42 | Rules / instructions / memory files | Present | AGENTS.md chain + (round 232) config `instructions` array files/globs loading after it in listed order (`crates/core/src/instructions.rs`, `merged_config.rs`; project entries confined to relative project paths, URL entries not fetched — a stated deviation) + memory notes with `remember`/`memory_search` (`crates/core/src/memory.rs`) Round 353: `remember`/`memory_search` strict shape (junk `scope` refuses instead of defaulting to project memory; unknown keys refuse by name) and the `remember` gate resource is its scope only, never the note text (the approval prompt still shows the note to the human). Round 406: the web UI lists a session's instruction files read-only (`GET /api/sessions/{id}/instructions`, metadata only — name/kind/scope/source layer/original+loaded chars/truncated, per-scope and error counts; bodies stay `boc instructions show`). Round 408: the web UI lists a session's memory files read-only (`GET /api/sessions/{id}/memory`, metadata only — name/scope/location/remember-target/original+loaded chars/lines/truncated, per-scope and error counts; bodies stay `boc memory show`/`search`, adding stays the gated `remember` tool). |
| 43 | Worktrees / git integration | Partial | Worktree create/remove/prune + session binding, `git_status`/`git_diff` tools (`crates/core/src/worktrees.rs`); round 289 `worktree.directory` (trusted/user config) sets the parent new worktrees are created under in CLI + desktop (relative against the main checkout, `~/` home; project config ignored + warned, existing worktrees never move). No PR/GitHub commands, no commit flow, no plugin worktree strategy Round 354: `git_status`/`git_diff` strict shape and path-pinned gate resource (a `description` label cannot smuggle a denied path). Round 409: the web UI lists a session repo's worktrees read-only (main/linked/managed/dirty/locked/prunable, bound sessions; paths withheld, no create/remove/prune route — those stay CLI/desktop). |
| 44 | CLI extras: `agent create`, `mcp add/auth/logout/debug`, `debug paths/config/agents/heap-dump`, `plugin`, `upgrade`, `uninstall`, ACP | Partial | `boc agents list/show`, round 357 `boc agents create` non-interactive (no wizard/model prompt; below), `boc mcp list/connect`, round 358 `boc mcp auth list|ls` + `boc mcp logout`, round 360 `boc mcp debug` offline diagnostics (below; terminal sign-in still missing), round 366 `boc debug paths [home|config|data|db|tmp]` (one selector alone for scripts, legacy-only db reported where it is, cache/state/bin/log/repos refused by name as absent here, round 367 `boc debug config [project-folder]` (resolved merged configuration, secrets redacted, unparseable native config exits 1 with `merged_config: null`) + `boc debug agent <name>`/`agents` (loaded agents via the tested agents surfaces; `--tool`/`--params` manual execution refused by name), `heap-dump` refused — no server, info/skill/scrap/file/rg/lsp/snapshot/startup refused by name with their real route), `boc doctor`/`config` cover debug-config ground. No plugin/upgrade/uninstall/ACP commands |

## Counts

44 features audited, counted from the table: present = rows
1, 8, 10, 12, 14, 20, 23, 24, 25, 26, 28, 29, 30, 31, 41, 42 (16);
missing = none (0);
partial = the remaining 28. **16 present / 28 partial / 0 missing.**
(Round 370 order, per Nibal 2026-12-19: build the missing
rows smallest first — share links (15, partial; hosted
share passed on for now), custom tools (18, partial),
full TUI (36, partial), serve/web/IDE (38, partial rounds
373–388, 390, 393–417), custom-tool `worktree` context
(18, partial round 389, ACP inside-folder
`additionalDirectories` round 390). No row is missing;
the work now is deepening
partials, hardest/product-decision items first.)

## Biggest gaps, ranked

1. **Serve/web/attach is local-first only, no IDE extension**
   (row 38, partial rounds 373–379, 383–388, 390, 393–417) — loopback server + web UI +
   attach (incl. `run --attach`, `--fork`, `--variant`) + ACP
   (incl. `session/load` replay, round 376, image prompt
   blocks, round 377, embedded-context text resources,
   round 379, `session/resume` without replay,
   round 383, `session/list` discovery, round 384, and
   `session/close` detach, round 385, and
   `session/fork` branching, round 386, and read-only web
   diff review, round 387, and read-only web
   settings, round 388, and ACP
   `additionalDirectories` inside the session folder,
   round 390 (an outside root and `systemPrompt` still
   refuse — neither can be accepted trust-safely), and
   read-only web session search, round 393, the
   read-only web task list, round 394, and the
   read-only web session usage, round 395, and the
   read-only web child-session list, round 396, and
   the read-only web session summary, round 397, and
   the read-only web custom-command list, round 398, and
   the read-only web custom-tool list, round 399, and
   the read-only web skill list, round 400, and the
   session-scoped web agent list + picker,
   round 401, the read-only session MCP
   list, round 402, the read-only session
   LSP list, round 403, and the read-only
   session formatter list, round 404, and the
   read-only session hook list, round 405, and the read-only
   session instruction list, round 406, and the
   read-only session permission list, round 407, and the
   read-only session memory list, round 408, and the
   read-only session worktree list, round 409, and the
   read-only session provider list, round 410, and the
   read-only session variant list, round 411, and the
   read-only session config summary, round 412, and the
   read-only library stats view, round 413, web
   image attachments, round 414, and web session
   rename/pin/archive, round 415, and
   manual compaction preview/confirm,
   round 416, and library maintenance
   preview/confirm, round 417;
   ACP `session/delete` stays
   unadvertised — its documented shape has no confirmation
   field and every other delete here is confirm-gated)
   landed; what remains is product decisions:
   extension packaging/marketplace, any hosted/TLS mode,
   built-in browser, and deepening the web UI toward desktop.
2. **Custom agents** (row 2) — CLI (216/217), the
   desktop picker (219), `@mention` subagent
   invocation (220), JSON-config agents /
   `color` / global dir (221) and built-in
   override (225), `default_agent` (229),
   per-agent `variant`/`options` (230, allowlisted)
   built-in Explore/Scout (244) and the
   full-access General subagent (245) and
   child-session storage/navigation (246) all
   apply them; remaining row 2/3 closure is
   per-agent task allowlists beyond patterns,
   continue-in-place/background children.
3. **Config beyond the merged keys** (rows 5, 6) —
   agents (221), formatters (222), the small
   model (224), providers/default model/MCP
   (226), provider lists + MCP timeout/headers
   (227), top-level `permission` (228) and
   `default_agent` (229),
   `command`/`commands` (231),
   `instructions` (232),
   `compaction` (233),
   `snapshots` (234),
   `tool_output` (235),
   `shell` (236),
   `tools` (237),
   `watcher` (238) and
   `update`/`autoupdate` (239),
   `policies` (240),
   `permission.doom_loop` (241),
   global MCP timeouts (260),
   per-server v2 MCP fields (261) and
   OAuth sign-in fields (262) and
   compaction `keep.tokens`/`buffer` (263),
   `lsp` (279), custom LSP servers (281),
   `worktree.directory` (289),
   `subagent_depth` (290), provider timeouts (309) and
   `attachment.image` (291),
   native V2 `media.image` (292),
   native V2 `experimental.subagent_depth` (293),
   native V2 `permissions` array (294) and
   native V2 provider entry (295) and
   native V2 agent/command precedence (296), provider/model/variant
   body/headers (311/312/313),
    model metadata (315), context-tiered
    pricing bands (316) and provider/model
    compatibility fields (317/318) and
   cache lifetime (319),
   reasoning default (320),
   verbosity default (321),
   request encoding (323),
   provider transport (324),
   provider/model compaction type (325) and
   cache warming (326: top-level +
   provider/model, false exact, enabled
   carried/warned parked — no billed
   warming request sent), `websearch`
   (342/343: false removes web_search,
   trusted/user exa/tavily/firecrawl/
   parallel/tinyfish/perplexity/random,
   keys env-only, project disable-only)
   and model
   family/type/releaseDate (327: only
   chat models offered, non-chat refuses
   pre-send), service tier (329) and
   parallel-tool-calls default (330),
   temperature default (331), top-p
   default (332), penalties default
   (333), top-k/min-p defaults
   seed default (335),
    max-tokens default (336),
    stop-sequences default (337) and
    response-format/tool-choice
    defaults (338), the
    json_schema response-format
    default (339) and the
    specific-tool tool-choice
    default (340: opening call
    only, offered tool only)
   merge live; managed/remote config,
   references/warming and most other
   OpenCode keys are still ignored,
   and project provider/mcp/model keys are a
   deliberate safety deviation (ignored + warned).
4. **Provider catalog** (rows 7, 9) — 75+ providers vs our presets +
   custom endpoints; the small model itself landed in round 224
   (configured only — no catalog default).
5. **Plugin/custom-tool code execution** (rows 18, 19) — custom tools
   landed trust-gated (371), multi-tool (381), with invocation
   context (382), a distinct `worktree` field (389) and a
   read-only web list (399, metadata only, no run/enable route); a JS/TS plugin/tool runtime stays parked behind
   a security review; Markdown commands/skills/hooks cover part of it.
6. **Share links, hosted half** (row 15) — local-first
   link/bundle, redaction, open/import, list/unshare and
   config modes landed round 370; a hosted public URL,
   sync and auto-share remain parked on an external
   service/account/publishing decision.
7. **Desktop shell uncompiled** (row 35) — everything desktop is
   written and UI-tested in DEMO, but the Tauri binary has never
   compiled on this VM; the CI Windows build (round 296,
   prepared, not proven) is the proof route — he will not run
   it on his PC, and publishing + enabling Actions +
   dispatching the workflow still need his explicit go.

## Deepened in round 418

- **Text-file attachments in the web UI and attach clients —
`--file` over attach, pick/drop in the page** (rows 38/37/27
improve; counts unchanged **16 present / 28 partial / 0
missing**): the highest-ranked partial is still serve/web/IDE
(row 38), and text files were the composer capability
`boc chat --file` already had that the served page and attach
clients lacked — only `--image` uploaded, and
`boc run --attach --file` refused by name. So the turn body
gains `files: [{name, content}]`: the page's Attach button,
paste and drop stage text files beside images (chips with
remove, duplicate/binary/oversized refuse in the page by
name, staged files stay staged on a server refusal and clear
once the turn starts), and `boc attach --file <path>` / `-f`
(also `boc run --attach --file`, repeatable up to 16) reads
local regular files the user named and validates them before
anything is contacted, so a bad file creates/forks no
session; only the bare file name and its text leave the
client machine, never the local path. The name is a bare
display label only (non-empty, at most 200 characters, no
path separators or control characters, never `.`/`..`,
unique within the turn — core `attach_text_contents`, the
uploaded twin of `--file`'s loader sharing its section
builder), content must be text (no NUL; an image-content
file over attach refuses by name pointing at `--image`),
wire caps are 256k characters each / 1M total, and what
joins the model-facing prompt is capped exactly like
`--file` (32k characters each, 128k total, truncation named
in the section and in the session line's `files` outcomes —
label/kind/status/sizes only) under an attached-context
header labelling the contents data, not instructions; the
stored prompt stays as typed. Unknown fields refuse by
name, junk names/content refuse by file position only
un-echoed, no server-side path is ever read for a client and
nothing is written into the project: the server stages the
validated files as a private manifest (fresh 0700
`boc-web-files-*` directory, 0600 `manifest.json`) for
exactly the turn, names it to the chat child by bridge env
(`BOC_SERVE_ATTACHED_FILES`, set only for that child,
removed for every other including ACP, never in argv), and
the child honours only that staged-manifest shape under the
serve bridge and re-validates through core before storage
or contact; the directory is removed on finish, cancel and
client-gone paths. Settings name `text_file_attachments` +
the caps, help names text-file attachments and attach
`--file`, completions carry `--file`/`-f` on both attach
spellings. The token holder could already paste the same
text into the prompt, so this widens no trust, sandbox,
network or spend surface. Candidates weighed and not
forced: backup/export/import over HTTP (file-writing and
transcript hand-out stay CLI/desktop), a web terminal (a
shell bypasses the turn permission gate), ACP
`session/delete` (stays unadvertised — no confirmation
field), ACP `systemPrompt` (stays a documented refusal),
ACP outside `additionalDirectories` (would widen what an
editor client can make a turn read). Share links were not
expanded (hosted share still passed on). Still missing on
row 38: a web terminal, a packaged IDE extension,
hosted/TLS mode, a built-in browser. Screenshots
`docs/screenshots/serve.png` regenerated (real served page
in the approved near-black design, composer placeholder
naming text files, assertions first — web file turn and
attach `--file` reach the mock under the attached-context
header, stored prompt clean, path-shaped/binary refusals
un-echoed, 401 without token, settings capability, staging
in the page; inspected) and `docs/screenshots/help.png`
regenerated for the help lines. Baseline verified first and
matched round 417 exactly (parity 16/28/0 recounted from the
table, Cargo 1139 = 1134 unit [251 CLI + 883 core] + 5 E2E,
3 LSP + 1 doc ignored, UI 1849/1849, DEMO check-ui 3574
executed checks, docs site 14 pages clean, 369 screenshots
valid and byte-identical mirrored; zero assertion
failures). Validation: Cargo 1142 (1137 unit [253 CLI + 884
core] + 5 E2E, 3 LSP + 1 doc ignored; 1 new core + 2 new
serve tests), UI 1850/1850, DEMO check-ui 3574 executed
checks, clippy/fmt clean, docs site rebuilt (14 pages), 369
screenshots. Experiential Labs untouched (no turn runs, no
provider request reshaped). Recovery audit (same day): the round had landed complete but unreported, with two loose ends — one stale UI contract regex (help wrapping) failing 1/1850 and the regenerated serve/help screenshots not yet mirrored into `site/`; both were repaired, the screenshot scripts re-run with assertions, and the full validation above re-verified.

## Deepened in round 417

**Library maintenance in the web UI — dedupe, archive-stale, prune
and database compact, preview then confirm** (rows 38/14 improve;
counts unchanged **16 present / 28 partial / 0 missing**): the
highest-ranked partial is still serve/web/IDE (row 38), and the
bulk library operations were CLI-only — `boc sessions dedupe`,
`archive-stale`, `prune` and `compact` could clean the library,
the served page could only organise and compact one session at a
time, so housekeeping meant leaving for a terminal. So
`POST /api/sessions/maintenance {"action", "days"?,
"include_worktrees"?, "confirm"?}` lands as core's own plan/apply
pairs for all five actions (`dedupe-archive`,
`dedupe-delete-archived`, `archive-stale`, `prune`,
`compact-db`), so the safety shape is exactly the CLI's: dedupe
deletion stays the second step (only already-archived copies
carrying nothing the keeper does not duplicate; keepers
untouched), stale/prune skip worktree-bound sessions unless
`include_worktrees` is explicitly set (and even then only the
session row goes, never a checkout), pinned sessions are never
candidates, and compact-db rebuilds the file from live data and
deletes no session. The default is a preview — `dry_run: true`,
nothing changed, exact affected/skipped counts — and only
`{"confirm": true}` applies, recomputed from the stored library
at apply time so preview and apply cannot drift in method.
`days` is required for archive-stale/prune (0–36500, the CLI
bound) and refused by name where it does not apply, as is
`include_worktrees`; responses carry counts and capped
candidate ids/message counts only — titles, project paths and
transcript text are never selected. No query parameters (a
`?action=` refuses 400 by name), strict fields (unknown refuse
by name, junk action/days/flags refuse 400 un-echoed, wrong
methods 405, no token 401), and any running turn refuses
preview and apply with 409 (bulk archiving/deleting/rebuilding
under a turn writing its session would race it). Settings name
`library_maintenance` + the action list, help names Maintenance
preview/confirm. The page gains a Maintenance button and panel:
pick an action (days/worktree fields appear only where they
apply), Preview shows the exact counts and candidate ids
(textContent only), a zero-affected preview offers no Apply,
and only the explicit Apply button confirms. The token holder
could already delete any session outright, so confirm-gated
maintenance widens nothing — no new trust, sandbox, network or
spend surface. Candidates weighed and not forced: backup/
export/import over HTTP (file-writing and transcript hand-out
stay CLI/desktop), a web terminal (a shell bypasses the turn
permission gate), ACP `session/delete` (stays unadvertised — no
confirmation field), ACP `systemPrompt` (stays a documented
refusal), ACP outside `additionalDirectories` (would widen what
an editor client can make a turn read), session export download
over HTTP (transcript exfiltration shape). Share links were not
expanded (hosted share still passed on). Still missing on row
38: a web terminal, a packaged IDE extension, hosted/TLS mode,
a built-in browser. Screenshots `docs/screenshots/serve.png`
regenerated (real served page in the approved near-black
design, Maintenance button visible, assertions first —
compact-db/dedupe dry-run previews, junk/inapplicable/query
refusals un-echoed, wrong method 405, 401 without token,
settings capability, button/panel in the page; the apply shapes
are Rust-tested; inspected) and `docs/screenshots/help.png`
regenerated for the help lines. Baseline verified first and
matched round 416 exactly (parity 16/28/0 recounted from the
table, Cargo 1137 = 1132 unit [249 CLI + 883 core] + 5 E2E, 3
LSP + 1 doc ignored, UI 1849/1849, DEMO check-ui 3574 executed
checks, docs site 14 pages clean, 369 screenshots valid and
byte-identical mirrored; /tmp had filled with stale own boc-*
Chrome profiles, cleared only those, zero assertion failures).
Validation: Cargo 1139 (1134 unit [251 CLI + 883 core] + 5 E2E,
3 LSP + 1 doc ignored; 2 new serve tests), UI 1849/1849, DEMO
check-ui 3574 executed checks, clippy/fmt clean, docs site
rebuilt (14 pages), 369 screenshots. Experiential Labs
untouched (no turn runs, no provider request reshaped).

## Deepened in round 416

**Manual compaction in the web UI — preview the shrink, then confirm
it, without leaving the browser** (rows 38/25 improve; counts
unchanged **16 present / 28 partial / 0 missing**): the highest-
ranked partial is still serve/web/IDE (row 38), and a long session
open in the browser could not be compacted there — desktop
`/compact` and `boc sessions compact-history` could shrink its
history, the served page could not, so context management meant
leaving for another surface. So `POST /api/sessions/{id}/compact-
history {"keep_recent"?, "confirm"?}` lands as core's own
`compact_messages_manual`: the deterministic offline extractive
summary (no model contacted, nothing billed), system messages and
the recent tail (default 6, `keep_recent` 0–10000, the CLI `--keep`
bound) kept verbatim, and a summary that would not shrink the
estimated context replaces nothing (`skip_reason`
`nothing_to_summarize`/`would_not_shrink`). The default is a preview
— `dry_run: true`, nothing changed, exact message/token counts — and
only `{"confirm": true}` applies, the CLI's dry-run/`--yes` shape,
recomputed from the stored transcript at apply time so preview and
apply cannot drift in method (if the history changed since the
preview, the apply response reports what actually happened,
including a skip). The response carries counts only: the summary
text and message bodies, which hold excerpts, are never returned on
this route — the compacted transcript reads back through the normal
session route. No query parameters (a `?keep=` refuses 400 by name),
strict fields (unknown refuse by name, junk `keep_recent`/`confirm`
refuse 400 un-echoed, wrong methods 405, unknown session 404, no
token 401), and a turn running in the session refuses preview and
apply with 409, the fork/delete rule. Settings name
`session_compact_history` + `compact_keep_recent_default`, help
names Compact preview/confirm. The page gains a Compact button
beside Rename/Pin/Archive: it previews first, shows the exact counts
and the fork-first warning in an inline row (textContent only), and
only the explicit Compact history button applies; a skip is
explained, not confirmed, and after applying the transcript reloads.
The token holder could already delete the session outright, so
confirm-gated compaction widens nothing — no new trust, sandbox,
network or spend surface; task list and recorded usage stay, forks
and backups are untouched, and the replaced messages are gone from
this session only. Candidates weighed and not forced: a web terminal
(a shell bypasses the turn permission gate), ACP `session/delete`
(stays unadvertised — no confirmation field; every other delete here
is confirm-gated), ACP `systemPrompt` (stays a documented refusal),
ACP outside `additionalDirectories` (would widen what an editor
client can make a turn read), model-generated summary over HTTP (a
billed provider call stays the explicit desktop/CLI summarize job;
this route is offline-only by construction), session export download
over HTTP (transcript exfiltration shape; `boc sessions export`
stays the route), edit/regenerate over HTTP (transcript truncation
plus a billed re-run is a bigger shape than this round). Share links
were not expanded (hosted share still passed on). Still missing on
row 38: a web terminal, a packaged IDE extension, hosted/TLS mode, a
built-in browser. Screenshots `docs/screenshots/serve.png`
regenerated (real served page in the approved near-black design,
Compact button visible, assertions first — dry-run preview honest
skip, confirm-on-skip replaces nothing, junk keep refuses 400 un-
echoed, query selector 400, wrong method 405, 401 without token,
settings capability, button/confirm row in the page; the populated
apply shape is Rust-tested; inspected) and
`docs/screenshots/help.png` regenerated for the help lines. Baseline
verified first and matched round 415 exactly (parity 16/28/0
recounted from the table, Cargo 1135 = 1130 unit [247 CLI + 883
core] + 5 E2E, 3 LSP + 1 doc ignored, UI 1849/1849, DEMO check-ui
3574 executed checks, docs site 14 pages clean, 369 screenshots
valid and byte-identical mirrored). Validation: Cargo 1137 (1132
unit [249 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored; 2 new
serve tests), UI 1849/1849, DEMO check-ui 3574 executed checks,
clippy/fmt clean, docs site rebuilt (14 pages), 369 screenshots.
Experiential Labs untouched (no turn runs, no provider request
reshaped).

## Deepened in round 415

**Session organisation in the web UI — rename, pin and archive
the open session without leaving the browser** (rows 38/14 improve;
counts unchanged **16 present / 28 partial / 0 missing**): the
highest-ranked partial is still serve/web/IDE (row 38), and its
session management stopped at create/fork/delete — desktop and
`boc sessions rename|pin|archive` could organise a session, the
served page could not, so an archived session was a dead end in
the browser (turns refuse it, and unarchiving meant leaving for
the CLI). So `POST /api/sessions/{id}/rename {"title"}`, `/pin
{"pinned": bool}` and `/archive {"archived": bool}` land as core's
own `rename`/`set_pinned`/`set_archived`: the title is trimmed and
validated by core (non-empty, at most 200 characters, no control
characters; a junk title refuses 400 with the value never echoed),
pin and archive are never both set (pinning an archived session
unarchives it, archiving clears any pin and deletes nothing),
and none of the three bumps `updated_at` — organisation is not
activity. Each route takes no query parameters (a `?set=` refuses
400 by name), exactly one strict field (missing/non-boolean refuses
400 un-echoed, unknown fields refuse by name, wrong methods 405,
unknown session 404, no token 401), and a turn running in the
session refuses 409, the fork/delete rule. The response names the
effective verb (`rename`/`pin`/`unpin`/`archive`/`unarchive`)
with the updated session and `deleted: false`; settings name
`session_organize`, help names Rename/Pin/Archive. The page gains
Rename/Pin/Archive buttons beside Fork/New: Rename opens an inline
row prefilled with the current title as an input value (Enter/Save,
Escape/Cancel), Pin/Archive toggle to Unpin/Unarchive following
the stored state the server last returned, the sidebar and search
hits now mark pinned as well as archived sessions, and a running
turn refuses in the page and on the server. The token holder could
already fork and delete the session, so organising it widens nothing
— no new trust, sandbox, network or spend surface. Candidates
weighed and not forced: a web terminal (a shell bypasses the turn
permission gate), ACP `session/delete` (stays unadvertised —
no confirmation field; every other delete here is confirm-gated),
ACP `systemPrompt` (changes what a turn obeys, stays a documented
refusal), ACP outside `additionalDirectories` (would widen what an
editor client can make a turn read), bulk archive/prune over HTTP
(a library-wide destructive sweep stays `boc sessions` with its
dry-run/confirm shape), session export download over HTTP (transcript
exfiltration shape the token does not need; `boc sessions export`
stays the route). Share links were not expanded (hosted share still
passed on). Still missing on row 38: a web terminal, a packaged
IDE extension, hosted/TLS mode, a built-in browser. Screenshots
`docs/screenshots/serve.png` regenerated (real served page in the
approved near-black design, Rename/Pin/Archive buttons visible,
assertions first — rename trims, pin/archive invariants hold,
junk title refuses 400 un-echoed, query selector 400, wrong method
405, 401 without token, settings capability, buttons in the page;
inspected) and `docs/screenshots/help.png` regenerated for the help
lines. Baseline verified first and matched round 414 exactly (parity
16/28/0 recounted from the table, Cargo 1133 = 1128 unit [245 CLI +
883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI 1849/1849, DEMO check-ui
3574 executed checks, docs site 14 pages clean, 369 screenshots valid
and byte-identical mirrored). Validation: Cargo 1135 (1130 unit [247
CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored; 2 new serve tests),
UI 1849/1849, DEMO check-ui 3574 executed checks, clippy/fmt clean,
docs site rebuilt (14 pages), 369 screenshots. Experiential Labs
untouched (no turn runs, no provider request reshaped).

## Deepened in round 414

**Image attachments in the web composer and attach clients — pick,
paste, drop or `--image`, through the same core validation and private
staging ACP already used** (rows 38/31/32/37 improve; counts unchanged
**16 present / 28 partial / 0 missing**): the highest-ranked partial is
still serve/web/IDE (row 38), and its composer was text-only — desktop,
`boc chat --image` and ACP image blocks could attach a screenshot, the
served page and `boc attach` could not, so showing the agent a picture
meant leaving the browser/attach session for another surface. So the web
composer gains an Attach button plus paste/drop staging with removable
chips (client caps mirror core: PNG/JPEG/GIF/WebP, 4 per message, 5 MiB
each, 10 MiB total; a refused file names the reason and stages nothing,
chips render as `textContent`, staged images stay staged if the server
refuses the turn and clear once it starts), and `boc attach --image
<path>` (repeatable, also `boc run --attach --image`) reads local files
the user named, sniffing the media type from the bytes and validating
before anything is contacted, so a bad image creates/forks no session;
it needs a prompt on the same command line (stdin turns stay text-only)
and more than 4 refuses by name. Both send `images: [{media_type,
data_base64}]` on the turn body: the server strict-parses it (unknown
fields refuse by name, a junk media type refuses generically un-echoed,
a client file name/path is not a field at all and is never kept, stored
or echoed — staged files get server names `web-image-<n>.<ext>`), core
validates count/size/total, canonical base64 and magic bytes, and the
bytes stage privately (fresh 0700 directory, 0600 files, the round-377
ACP staging shared) for exactly the turn and ride to the chat child as
`--image=<path>`, so configured `attachment.image` limits and storage
are the one-shot CLI's; the staged directory is removed on finish,
cancel and client-gone paths. The 256 KiB body cap rises to 16 MiB (the
ACP line cap) only for an authenticated `POST
/api/sessions/{id}/messages`, decided from the header, so an
unauthenticated or other-route oversized body still refuses 413 before
it is read; text-only turns are byte-identical to before. Settings name
`image_attachments` plus the three caps, help/completions name
`--image`, and row 32's stale note is corrected (desktop and now web
clipboard-image paste exist; OSC52/terminal clipboard and TUI paste
still do not). Candidates weighed and not forced: a web terminal (a
shell bypasses the turn permission gate), ACP `systemPrompt` (changes
what a turn obeys, stays a documented refusal), ACP outside
`additionalDirectories` (would widen what an editor client can make a
turn read), ACP cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape here), arbitrary
stats windows/project slices over HTTP (a client-supplied path/window
selector is exactly the widening the fixed slices avoid), `--file`
upload over attach (arbitrary file upload is a wider surface than
validated image bytes; it still refuses by name pointing at `boc chat
--file`). ACP `session/delete` stays unadvertised (no confirmation
field; every other delete here is confirm-gated). Share links were not
expanded (hosted share still passed on). Still missing on row 38: a web
terminal, a packaged IDE extension, hosted/TLS mode, a built-in browser.
Screenshots `docs/screenshots/serve.png` regenerated (real served page
in the approved near-black design, Attach button visible, assertions
first — a web turn body image and `boc attach --image` both reach the
mock provider as real `image_url` parts, malformed images refuse 400
un-echoed, 401 without token, settings capability/caps, Attach
button/chips in the page; inspected) and `docs/screenshots/help.png`
regenerated for the help lines. Baseline verified first and matched
round 413 exactly (parity 16/28/0 recounted from the table, Cargo 1130 =
1125 unit [242 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI
1848/1848, DEMO check-ui 3574 executed checks, docs site 14 pages clean,
369 screenshots valid and byte-identical mirrored; stale own `boc-*`
/tmp dirs cleared before the DEMO run). Validation: Cargo 1133 (1128
unit [245 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored; 3 new serve
tests; one transient core failure under parallel load in the first full
run, name not captured by the summary grep, then green on two reruns —
no assertion in the new code), UI 1849/1849, DEMO check-ui 3574 executed
checks, clippy/fmt clean, docs site rebuilt (14 pages), 369 screenshots.
Experiential Labs untouched (no provider request reshaped; images ride
the existing `--image` child path and its guards).

## Deepened in round 413

- **Read-only library stats in the web UI — what the whole
library has cost lately, on which models, and which tools keep
failing, without leaving the browser** (rows 38/40 improve;
counts unchanged **16 present / 28 partial / 0 missing**): the
highest-ranked partial is still serve/web/IDE (row 38), and
its usage visibility was the open session's Usage panel only —
nothing served answered the library-wide question `boc stats`
and the desktop stats panel answer, so checking recent spend
meant leaving the browser for the CLI. So `GET /api/stats`
(token required) now returns the recorded usage and
tool-outcome aggregates in four fixed UTC slices (today, last
7 days, last 30 days, all time; core's own window math — a
days slice ends now, so a future-dated record counts only in
all time, stated in the note): totals with unknown-pricing
calls named, distinct sessions/active days, by-model and
by-kind breakdowns, and per-tool ok/error counts (errors
include permission denials and plan-mode refusals), breakdown
rows capped at 50 with truncation named while totals cover
every record. Session/child attribution ids, transcript text,
tool arguments/outputs and project paths are never selected;
preset/model/kind labels are control-stripped and capped, a
tool name outside the recorded label shape counts under core's
sentinel, and a non-finite/negative stored cost reads as
unknown pricing. There are no query parameters at all (a
`?days=`/`?year=`/`?project=` selector refuses 400 by name —
arbitrary windows and project slices stay `boc stats` /
desktop, and no client path is ever accepted here), wrong
methods 405 (no edit/reset/export route), no token 401;
listing reads only the local accounting tables, contacts no
provider and spends nothing. The Stats panel renders as
`textContent`, is library-wide so it does not hide on session
switch, refreshes after a turn if left open, and has no
edit/reset/export control. Settings name `stats_read_only`,
help names the read-only Stats view. Candidates weighed and
not forced: a web terminal (a shell bypasses the turn
permission gate), ACP `systemPrompt` (changes what a turn
obeys, stays a documented refusal), ACP outside
`additionalDirectories` (would widen what an editor client can
make a turn read), ACP cursor fork points / audio blocks /
client filesystem-terminal capabilities (no trust-safe shape
here), arbitrary stats windows/project slices over HTTP (a
client-supplied path/window selector is exactly the widening
the fixed slices avoid; `boc stats` stays the explicit route),
editing/resetting/exporting accounting history from the panel
(recorded usage is history, not a web form). ACP
`session/delete` stays unadvertised (no confirmation field;
every other delete here is confirm-gated). Share links were
not expanded (hosted share still passed on). Still missing on
row 38: a web terminal, a packaged IDE extension, hosted/TLS
mode, a built-in browser. Screenshots
`docs/screenshots/serve.png` regenerated (real served page in
the approved near-black design, Stats button visible,
assertions first — fixture slices aggregate the recorded mock
usage, attribution ids/project path withheld,
`?days=`/`?year=`/`?project=`/edit-method refusals, 401, Stats
button/panel in the page; inspected) and
`docs/screenshots/help.png` regenerated for the help line.
Baseline verified first and matched round 412 exactly (parity
16/28/0 recounted from the table, Cargo 1128 = 1123 unit [240
CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI 1847/1847,
DEMO check-ui 3574 executed checks, docs site 14 pages clean,
369 screenshots valid and byte-identical mirrored; no
infrastructure flake this round). Validation: Cargo 1130 (1125
unit [242 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored; 2
new serve tests), UI 1848/1848, DEMO check-ui 3574 executed
checks (first validation run stopped incomplete at
2400 checks when /tmp filled with stale own boc-*
Chrome profiles — zero assertion failures; cleared
only those stale dirs and reran, all 3574 passed),
clippy/fmt clean, docs site rebuilt (14 pages), 369
screenshots. Experiential Labs untouched (no turn runs, no
request reshaped; the aggregates select no provider request
fields).

## Deepened in round 412

- **Read-only session config summary in the web UI — the
effective config a turn would run under, without showing
what any command would run or where anything lives**
(rows 38/5/6 improve; counts unchanged **16 present /
28 partial / 0 missing**): the highest-ranked partial
is still serve/web/IDE (row 38), and its config
visibility was the other panels (providers, variants,
agents, MCP, LSP, formatters, hooks, instructions,
permissions, memory, worktrees) plus the server
folder's native Settings — nothing showed the rest of
the effective merged config for the open session's
folder (compaction, snapshots, tool-output limits, the
shell setting, global tool switches, watcher ignores,
update/share modes, policies, MCP timeout defaults,
subagent depth, attachment limits, websearch, the
worktree directory setting, cache warming, project
trust) or which layer set each, so a surprising turn
behaviour meant leaving the browser to guess. So
`GET /api/sessions/{id}/config` (token required) now
returns the 17 effective sections a turn in the open
session would run under (merged config over the
session's stored folder, the same trust rules the chat
bridge resolves — project config tightens only where a
section says so) as safe scalars only: configured
state, layer kinds (raw source labels can carry a
relative path or an env name in their parenthetical;
only the kind — user/global/project/env — rides),
booleans, counts, limits, mode names with the
effective update/share defaults named when unset, and
validated tool/provider/agent names, plus the
configured-section count and the merged-warning count.
The shell command, watcher patterns, the worktree
directory, policy resources, warming
interval/duration and merged-warning text are never
selected; listing runs no turn, contacts no provider,
checks for no update and spends nothing. There is no
set/edit/apply route and no query parameters (a
`?set=`/`?edit=`/`?apply=` selector refuses 400 by
name — changing config stays `boc config` / desktop
Settings on the user's own machine), wrong methods
405, no token 401, unknown session 404 (never an empty
summary posing as measured), a vanished stored folder
or unreadable app config 409 rather than summarising
another folder's config or posing a partial one. The
Config panel renders as `textContent`, hides on
session switch, refreshes after a turn if left open,
names configured sections and their layer kinds, and
has no set/edit/apply control. Settings name
`config_read_only`, help names the read-only Config
summary. Candidates weighed and not forced: a web
terminal (a shell bypasses the turn permission gate),
ACP `systemPrompt` (changes what a turn obeys, stays a
documented refusal), ACP outside
`additionalDirectories` (would widen what an editor
client can make a turn read), ACP cursor fork points /
audio blocks / client filesystem-terminal capabilities
(no trust-safe shape here), editing config from the
panel (would make the read-only summary a
trust-changing control; `boc config` / desktop stays
the explicit route), showing the shell command /
watcher patterns / worktree directory (a summary does
not need what a command would run or where anything
lives). ACP `session/delete` stays unadvertised (no
confirmation field; every other delete here is
confirm-gated). Share links were not expanded (hosted
share still passed on; the share section only reports
the effective mode, and enabled cache warming is named
`enabled_not_applied`, exactly as turns treat it).
Still missing on row 38: a web terminal, a packaged
IDE extension, hosted/TLS mode, a built-in browser.
Screenshots `docs/screenshots/serve.png` regenerated
(real served page in the approved near-black design,
Config button visible, assertions first — fixture
effective sections listed as metadata only with
shell/watcher/worktree/policy/warming markers
withheld, layer kinds path-free, `?set=`/`?edit=`/
`?apply=`/set-method/unknown-session refusals, 401,
Config button/panel in the page; inspected) and
`docs/screenshots/help.png` regenerated for the help
line. Baseline verified first and matched round 411
exactly (parity 16/28/0 recounted from the table,
Cargo 1126 = 1121 unit [238 CLI + 883 core] + 5 E2E,
3 LSP + 1 doc ignored, UI 1846/1846, DEMO check-ui
3574 executed checks, docs site 14 pages clean, 369
screenshots valid and byte-identical mirrored; no
infrastructure flake this round). Validation: Cargo
1128 (1123 unit [240 CLI + 883 core] + 5 E2E, 3 LSP +
1 doc ignored; 2 new serve tests), UI 1847/1847, DEMO
check-ui 3574 executed checks, clippy/fmt clean, docs
site rebuilt (14 pages), 369 screenshots. Experiential
Labs untouched (no turn runs, no request reshaped;
the summary selects no provider request fields).

## Deepened in round 411

- **Read-only session variant list in the web UI — the
declared variants a turn could name, without showing
what any of them would send** (rows 38/9 improve; counts
unchanged **16 present / 28 partial / 0 missing**): the
highest-ranked partial is still serve/web/IDE (row 38),
and its variant visibility was a free-text composer field
with nothing showing which names are actually declared
for which provider/model, which are disabled, or which
reasoning levels exist — guessing a name silently does
nothing. So `GET /api/sessions/{id}/variants` (token
required) now returns the config-declared model variants
a turn in the open session could name (merged config
over the session's stored folder — trusted/user layers
only, project config cannot declare a variant that
raises spend, exactly the chat bridge's resolution) as
metadata only — provider, model, variant name and
`provider/model#variant` reference, disabled/provider/
model state, usable with the unusable reason kind
(`variant_disabled` / `provider_disabled` /
`model_disabled` / `experiential_reasoning_only`),
default/small model flags, option names, header/body
counts, cache/encoding/tier presence, and the reasoning
level only when valid for that provider — plus counts
(declared/usable/disabled/invalid, capped with
truncation named) and the built-in reasoning variant
names (minimal/low/medium/high/max generally, low/high/
max only for Experiential Labs). Option values, stop
text (user text; rides only as the name `stop`),
header/body names and values and merged-warning text
are never selected; a junk variant name is counted
invalid and dropped un-echoed, an invalid or
Experiential-refused reasoning level (minimal/medium
there) is named refused without echoing junk and never
mapped, and a declared Experiential variant beyond
low/high/max reasoning is named not usable — its preset
is never reshaped by a declared overlay. Listing
contacts no provider, runs no turn and spends nothing;
there is no apply/set/edit route and no query parameters
(a `?apply=`/`?set=`/`?edit=` selector refuses 400 by
name — typing a variant stays the composer's field,
declaring one stays config on the user's own machine),
wrong methods 405, no token 401, unknown session 404
(never an empty list posing as measured), a vanished
stored folder or unreadable app config 409 rather than
listing another folder's set or posing a partial one.
The Variants panel renders as `textContent`, hides on
session switch, refreshes after a turn if left open,
names unusable reason kinds and the reasoning names,
and has no apply/set/edit control. Settings name
`variants_read_only`, help names the read-only Variants
list. Candidates weighed and not forced: a web terminal
(a shell bypasses the turn permission gate), ACP
`systemPrompt` (changes what a turn obeys, stays a
documented refusal), ACP outside `additionalDirectories`
(would widen what an editor client can make a turn
read), ACP cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape
here), click-to-apply a variant from the panel (would
make the read-only list a spend-changing control; the
composer field stays the explicit typing route), live
catalog variant discovery over HTTP (contacts providers
and can spend/stall). ACP `session/delete` stays
unadvertised (no confirmation field; every other delete
here is confirm-gated). Share links were not expanded
(hosted share still passed on). Still missing on row 38:
a web terminal, a packaged IDE extension, hosted/TLS
mode, a built-in browser. Screenshots
`docs/screenshots/serve.png` regenerated (real served
page in the approved near-black design, Variants button
visible, assertions first — fixture acme deep variant
listed as metadata only with stop/header/body markers
withheld, reasoning names exact with Experiential Labs
low/high/max only, `?apply=`/`?set=`/`?edit=`/apply-
method/unknown-session refusals, 401, Variants button/
panel in the page; inspected) and
`docs/screenshots/help.png` regenerated for the help
line. Baseline verified first and matched round 410
exactly (parity 16/28/0 recounted from the table, Cargo
1124 = 1119 unit [236 CLI + 883 core] + 5 E2E, 3 LSP +
1 doc ignored, UI 1845/1845, DEMO check-ui 3574 executed
checks, docs site 14 pages clean, 369 screenshots valid
and byte-identical mirrored; stale own `boc-*` /tmp
dirs cleared first, no infrastructure flake this round).
Validation: Cargo 1126 (1121 unit [238 CLI + 883 core]
+ 5 E2E, 3 LSP + 1 doc ignored; 2 new serve tests), UI
1846/1846, DEMO check-ui 3574 executed checks,
clippy/fmt clean, docs site rebuilt (14 pages), 369
screenshots. Experiential Labs untouched (no turn runs,
no request reshaped; its reasoning names list low/high/
max only and a declared medium overlay is named refused,
never mapped).

## Deepened in round 410

- **Read-only session provider list in the web UI — the
providers and models a turn would resolve, without showing
where any request would go or what it would carry** (rows
38/7/9 improve; counts unchanged **16 present / 28
partial / 0 missing**): the highest-ranked partial is still serve/web/IDE
(row 38), and its provider visibility was only the native
config's configured ids in Settings and the server folder's
picker models — not the session's merged-config resolved
set, which providers are disabled and why, which key
variable names are configured, or which model is the
effective default/small model for that session's folder.
So `GET /api/sessions/{id}/providers` (token required)
now returns the providers and models a turn in the open
session would resolve (merged config over the session's
stored folder — trusted/user layers only, project config
cannot add a provider or redirect the default/small
model, exactly the chat bridge's resolution) as metadata
only — id, name, source, configured/config-only/enabled
state with the disabled reason kind (`policy` /
`disabled_list` / `not_in_allowlist`), literal-key
presence, validated key-env names, header count,
disabled-model count, and each provider's models
(capped, truncation named) with context/input/output
limits and free/default/small flags — plus the effective
default/small model and their sources, the disabled/
allowlist ids, and counts. Base URLs (which may carry a
token), literal keys, header names/values, body fields
and merged-warning text are never selected; key-env
names ride only when they validate as env names (a
pasted key in that field is dropped, never echoed) and
their values are never read, so `has_key_env` claims a
name is configured, never that a key is present.
Listing contacts no provider, runs no live model
discovery and spends nothing; there is no
set/enable/disable/key route and no query parameters (a
`?set=`/`?enable=`/`?key=` selector refuses 400 by name
— changing providers stays `boc config` / desktop
Settings on the user's own machine), wrong methods 405,
no token 401, unknown session 404 (never an empty list
posing as measured), a vanished stored folder or
unreadable app config 409 rather than listing another
folder's set or posing a partial one. The Providers
panel renders as `textContent`, hides on session switch,
refreshes after a turn if left open, names disabled
reason kinds and the default/small models, and has no
set/enable/disable/key control. Settings name
`providers_read_only`, help names the read-only Providers
list. Candidates weighed and not forced: a web terminal
(a shell bypasses the turn permission gate), ACP
`systemPrompt` (changes what a turn obeys, stays a
documented refusal), ACP outside `additionalDirectories`
(would widen what an editor client can make a turn
read), ACP cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape
here), a session snapshot/undo list (the snapshot store
is per-turn-process, so a served listing would pose as
session state it is not), live model discovery over HTTP
(contacts providers and can spend/stall; the picker and
`boc models --catalog` stay the explicit routes). ACP
`session/delete` stays unadvertised (no confirmation
field; every other delete here is confirm-gated). Share
links were not expanded (hosted share still passed on).
Still missing on row 38: a web terminal, a packaged IDE
extension, hosted/TLS mode, a built-in browser.
Screenshot `docs/screenshots/serve.png` regenerated (real
served page in the approved near-black design, Providers
button visible, assertions first — fixture acme provider
plus presets listed as metadata only with base-URL/header
markers withheld, default/small models flagged, disabled
provider named by reason, Experiential Labs model exact
(context 655360, output 128000, free),
`?set=`/`?enable=`/`?key=`/set-method/unknown-session
refusals, 401, Providers button/panel in the page;
inspected) and `docs/screenshots/help.png` regenerated
for the help line. Baseline verified first and matched
round 409 exactly (parity 16/28/0 recounted from the
table, Cargo 1122 = 1117 unit [234 CLI + 883 core] + 5
E2E, 3 LSP + 1 doc ignored, UI 1844/1844, DEMO check-ui
3574 executed checks, docs site 14 pages clean, 369
screenshots valid and byte-identical mirrored; no
infrastructure flake this round).
Validation: Cargo 1124 (1119 unit [236 CLI + 883 core] + 5
E2E, 3 LSP + 1 doc ignored; 2 new serve tests), UI
1845/1845, DEMO check-ui 3574 executed checks,
clippy/fmt clean, docs site rebuilt (14 pages), 369
screenshots. Experiential Labs untouched (no turn runs,
no request reshaped; its preset lists exact and its
low/high/max variant guard stays the chat child's).

## Deepened in round 409

- **Read-only session worktree list in the web UI — the repo's
checkouts, without showing where any of them lives** (rows 38/43
improve; counts unchanged **16 present / 28 partial / 0
missing**): the highest-ranked partial is still serve/web/IDE
(row 38), and its worktree visibility was nothing at all — the
page could review the session folder's diff and show its
memory, permissions, instructions, hooks, formatters, LSP/MCP
servers, agents, skills, tools and commands, but not whether
the session runs in the main checkout or a linked `boc/`
worktree, which other checkouts share the repo, which are
dirty, locked or prunable, or how many stored sessions are
bound to each. So `GET /api/sessions/{id}/worktrees` (token
required) now returns the git worktrees of the repo containing
the session's stored folder (the diff route's folder rule —
stored folder, never client-supplied; a vanished folder 409s
rather than listing another repo) as metadata only — checkout
name (basename), branch, short HEAD, main/managed/detached/
bare/locked/prunable flags, dirty-file count, session-folder
containment, bound-session count, main checkout first — plus
linked/managed/dirty/locked/prunable counts and the session's
own worktree binding. Full paths, lock-reason text and dirty
file names are never selected (counted only — a lock reason
can name a path or a person), git runs through the diff
route's hardened read-only runner (argv-fixed, no shell,
fsmonitor off, optional locks off so status never writes the
index, inherited `GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE`
now removed for both routes so a listing cannot be redirected
to a repo the stored folder does not name) with core's
porcelain parser, a dirty count is `null` when not countable
(bare, gone, unreadable — never a posed zero; capped counts
say so), and listing creates, removes and prunes nothing;
there is no create/remove/prune route and no query parameters
(a `?create=`/`?remove=`/`?prune=` selector refuses 400 by
name — those mutate checkouts and branches and stay
`boc worktrees` / desktop on the user's own machine), wrong
methods 405, no token 401, unknown session 404 (never an
empty list posing as measured), a folder outside a git repo
answers honestly with `is_git_repo: false`, a repo git cannot
list (or a listing over the byte cap) 409s rather than posing
as empty or partial, and like the diff route it does not
consult app config or select the configured
`worktree.directory` path. The Worktrees panel renders as
`textContent`, hides on session switch, refreshes after a turn
if left open, names the session's own checkout and
managed/dirty/locked/prunable state, and has no
create/remove/prune control. Settings name
`worktrees_read_only`, help names the read-only Worktrees
list. Candidates weighed and not forced: a web terminal (a
shell bypasses the turn permission gate), ACP `systemPrompt`
(changes what a turn obeys, stays a documented refusal), ACP
outside `additionalDirectories` (would widen what an editor
client can make a turn read), ACP cursor fork points / audio
blocks / client filesystem-terminal capabilities (no
trust-safe shape here), a session snapshot/undo list (the
snapshot store is per-turn-process, so a served listing would
pose as session state it is not). ACP `session/delete` stays
unadvertised (no confirmation field; every other delete here
is confirm-gated). Share links were not expanded (hosted share
still passed on). Still missing on row 38: a web terminal, a
packaged IDE extension, hosted/TLS mode, a built-in browser.
Screenshot `docs/screenshots/serve.png` regenerated (real
served page in the approved near-black design, Worktrees
button visible, assertions first — fixture main + locked
managed linked worktree listed as metadata only with
path/lock-reason/dirty-name markers withheld, dirty counted,
`?create=`/`?remove=`/`?prune=`/create-method/unknown-session
refusals, 401, Worktrees button/panel in the page; inspected)
and `docs/screenshots/help.png` regenerated for the help
line. Baseline verified first and matched round 408 exactly
(parity 16/28/0 recounted from the table, Cargo 1120 = 1115
unit [232 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI
1843/1843, DEMO check-ui passed, docs site 14 pages clean,
369 screenshots valid and byte-identical mirrored; one
infrastructure flake during the round — /tmp filled with this
session's stale `boc-check-*` DEMO Chrome profiles and a git
fixture init hit ENOSPC with zero assertion failures — cleared
only those stale own profiles and the rerun passed).
Validation: Cargo 1122 (1117 unit [234 CLI + 883 core] + 5
E2E, 3 LSP + 1 doc ignored; 2 new serve tests), UI
1844/1844, DEMO check-ui 3574 executed checks, clippy/fmt
clean, docs site rebuilt (14 pages), 369 screenshots.
Experiential Labs untouched (no turn runs, no request
reshaped; its low/high/max variant guard stays the chat
child's).

## Deepened in round 408

- **Read-only session memory list in the web UI — the memory
files a turn would load, without showing any of their text**
(rows 38/42 improve; counts unchanged **16 present / 28 partial / 0
missing**): the highest-ranked partial is still serve/web/IDE
(row 38), and its memory visibility was nothing at all — the
page could show a session's permissions, instructions, hooks,
formatters, LSP/MCP servers, agents, skills, tools and
commands, but not which `MEMORY.md` and topic files shape a
turn, from which scope, how much of each survived the char
caps, which file the gated `remember` tool would append to, or
that a memory file failed to load at all. A web turn already
resolves memory through the chat bridge (core `load_memory`
over the session's stored folder plus the config dir — user
`MEMORY.md` and `memory/*.md` topic files first, then project
`MEMORY.md` and `.boc/memory/*.md` topic files, under core's
per-file/total/file caps; the web turn never passes
`--no-memory`), so `GET /api/sessions/{id}/memory` (token
required) now returns that same catalog as metadata only —
file name (basename), scope, location category
(user/project root/topic), remember-target flag,
original/loaded chars, loaded lines, truncated flag, in load
order — plus per-scope, remember-target, truncated,
total-char and load-error counts and the core caps. File
content, full paths and load-error text are never selected
(counted only), and listing reads the same files a turn would
load (symlinks skipped by core, never followed) but adds
nothing to any context, sends nothing and writes nothing;
there is no show/search/add/delete route and no query
parameters (a `?show=`/`?search=` body selector or a `?add=`
note plant refuses 400 by name — reading/searching a body
stays `boc memory show`/`search` on the user's own terminal,
adding a note stays the gated `remember` tool or
`boc memory add`, so no note can be planted over HTTP),
wrong methods 405, no token 401, unknown session 404 (never
an empty list posing as measured; an honestly empty catalog
answers with its zero counts), a stored folder that no
longer exists 409 rather than listing another folder's
memory, an unreadable app config 409 rather than listing
memory for a turn that cannot start. The Memory panel
renders as `textContent`, hides on session switch, refreshes
after a turn if left open, names truncated files and
remember targets, and has no show/search/add/delete control.
Settings name `memory_read_only`, help names the read-only
Memory list (and the `boc serve` help now also names the
session permissions/memory lists it already served).
Candidates weighed and not forced: a web terminal (a shell
bypasses the turn permission gate), ACP `systemPrompt`
(changes what a turn obeys, stays a documented refusal), ACP
outside `additionalDirectories` (would widen what an editor
client can make a turn read), ACP cursor fork points / audio
blocks / client filesystem-terminal capabilities (no
trust-safe shape here), a session snapshot/undo list (the
snapshot store is per-turn-process, so a served listing
would pose as session state it is not). ACP `session/delete`
stays unadvertised (no confirmation field; every other
delete here is confirm-gated). Share links were not expanded
(hosted share still passed on). Still missing on row 38: a
web terminal, a packaged IDE extension, hosted/TLS mode, a
built-in browser. Screenshot `docs/screenshots/serve.png`
regenerated (real served page in the approved near-black
design, Memory button visible, assertions first — fixture
user/project root and topic memory files listed as metadata
only with body/path/error markers withheld, a binary topic
file counted, remember targets flagged,
`?show=`/`?search=`/`?add=`/show-method/unknown-session
refusals, 401, Memory button/panel in the page; inspected)
and `docs/screenshots/help.png` regenerated for the help
line. Baseline verified first and matched round 407 exactly
(parity 16/28/0 recounted from the table, Cargo 1118 = 1113
unit [230 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI
1842/1842, DEMO check-ui passed, docs site 14 pages clean,
369 screenshots valid and byte-identical mirrored; the SERVE
route table was missing the round-406 instructions row —
prose existed — now restored alongside the memory row).
Validation: Cargo 1120 (1115 unit [232 CLI + 883 core] + 5
E2E, 3 LSP + 1 doc ignored; 2 new serve tests), UI
1843/1843, DEMO check-ui 3574 executed checks, clippy/fmt
clean, docs site rebuilt (14 pages), 369 screenshots.
Experiential Labs untouched (no turn runs, no request
reshaped; its low/high/max variant guard stays the chat
child's).

## Deepened in round 407

- **Read-only session permission list in the web UI — the rules a
turn would run under, without showing any pattern text** (rows
38/12/13 improve; counts unchanged **16 present / 28 partial / 0
missing**): the highest-ranked partial is still serve/web/IDE
(row 38), and its permission visibility was nothing at all — the
page could show a session's instructions, hooks, formatters,
LSP/MCP servers, agents, skills, tools and commands, and it
bridges permission asks, but not which tools allow/ask/deny,
which persisted rules are custom, which config layers tighten or
may loosen, or that a policy hard-denies at all. A web turn
already resolves permissions through the chat bridge (the
persisted gate from `permissions.json` in the config dir —
built-in defaults when no file exists yet — layered with the
merged config `permission` overlay and `policies` for the
session's stored folder), so `GET
/api/sessions/{id}/permissions` (token required) now returns
that same resolution as metadata only — tool, decision,
default/custom, pattern presence and char length in file order
(last match wins), plus allow/ask/deny, default/custom and
patterned counts, config layers by source category/tools/
rule count/can-loosen, policy layers by action/effect counts,
and merged-warning count. Pattern text, policy resources, the
rules-file path and warning text are never selected (counted
only — a pattern can name a path or command fragment), and
listing writes nothing and decides no tool call; there is no
check/allow/deny/remove/reset route and no query parameters (a
`?check=` oracle or `?allow=` mutation selector refuses 400 by
name — changing rules stays `boc permissions` / desktop
Settings on the user's own machine), wrong methods 405, no
token 401, unknown session 404 (never an empty list posing as
measured; no rules file answers honestly with the defaults and
`file_exists: false`, writing nothing), a stored folder that no
longer exists 409 rather than listing another folder's layers,
an unreadable app config or rules file 409 rather than a
partial set. Per-agent `permission:` overlays and plan mode
apply per turn and are named in the note, never listed as
session state. The Permissions panel renders as `textContent`,
hides on session switch, refreshes after a turn if left open,
names patterned rules by length with text withheld, and has no
check/allow/deny/remove/reset control. Settings name
`permissions_read_only`, help names the read-only Permissions
list. Candidates weighed and not forced: a web terminal (a
shell bypasses the turn permission gate), ACP `systemPrompt`
(changes what a turn obeys, stays a documented refusal), ACP
outside `additionalDirectories` (would widen what an editor
client can make a turn read), ACP cursor fork points / audio
blocks / client filesystem-terminal capabilities (no trust-safe
shape here). ACP `session/delete` stays unadvertised (no
confirmation field; every other delete here is confirm-gated).
Share links were not expanded (hosted share still passed on).
Still missing on row 38: a web terminal, a packaged IDE
extension, hosted/TLS mode, a built-in browser. Screenshot
`docs/screenshots/serve.png` regenerated (real served page in
the approved near-black design, Permissions button visible,
assertions first — fixture persisted rules, user config layer
and policy statement listed as metadata only with
pattern/resource/path markers withheld,
`?check=`/`?allow=`/check-method/unknown-session refusals,
401, Permissions button/panel in the page; inspected) and
`docs/screenshots/help.png` regenerated for the help line.
Validation: baseline first (parity 16/28/0, Cargo 1116 = 1111
unit [228 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI
1842, DEMO 3574, docs site 14 pages, 369 screenshots; PARITY
had no Deepened-in-round-406 section and its ranked list
stopped at round 405 — both noted, ranked list now names 406
and 407), then Cargo 1118 (1113 unit [230 CLI + 883 core] + 5
E2E, 3 LSP + 1 doc ignored; 2 new serve tests), UI 1842, DEMO
3574, clippy/fmt clean, docs site rebuilt (14 pages), 369
screenshots (one combined Cargo+UI validation run was cut
short by a service restart with zero assertion failures; the
rerun passed in full). Experiential Labs untouched (no turn
runs, no request reshaped; its low/high/max variant guard
stays the chat child's).

## Deepened in round 405

- **Read-only session hook list in the web UI — the hooks a turn
would run, and the project hooks sitting disabled behind the
opt-in, without running any of them** (rows 38/19 improve; counts
unchanged **16 present / 28 partial / 0 missing**): the
highest-ranked partial is still serve/web/IDE (row 38), and its
hook visibility was nothing at all — the page could show a
session's formatters, LSP/MCP servers, agents, skills, tools and
commands, but not which hooks would fire at turn start, around
tool calls or at turn end, which project hooks are disabled
behind the opt-in, or that a hooks file failed to load at all. A
web turn already resolves hooks through the chat bridge (core
`discover_hooks` over the session's stored folder — user hooks
always on, project `.boc/hooks.json` hooks only with the
persisted `enable_project_hooks` opt-in or the
`BOC_ENABLE_PROJECT_HOOKS` env override, because a hook command
is arbitrary shell code), so `GET /api/sessions/{id}/hooks`
(token required) now returns that same catalog as metadata only
— event, matcher (cleaned/capped), source category,
enabled state, timeout — plus project-hooks-enabled and
enabled/disabled/user/project/per-event/load-error/warning
counts. The command, the source path and load-error/warning
text are never selected (presence/counts only, the disabled
reason a category), and listing runs nothing; there is no
run/enable/edit/delete route and no query parameters (a `?run=`
or `?enable=` selector refuses 400 by name — flipping the
project-hooks opt-in over HTTP would widen trust, so it stays in
desktop Settings / config / env), wrong methods 405, no token
401, unknown session 404 (never an empty list posing as
measured; an honestly empty catalog answers with its zero
counts), a stored folder that no longer exists 409 rather than
listing another folder's hooks, an unreadable app config 409
rather than guessing the opt-in. The Hooks panel renders as
`textContent`, hides on session switch, refreshes after a turn
if left open, names disabled project hooks as opt-in-needed, and
has no run/enable/edit control. Settings name `hooks_read_only`,
help names the read-only Hooks list. Candidates weighed and not
forced: a web terminal (a shell bypasses the turn permission
gate), ACP `systemPrompt` (changes what a turn obeys, stays a
documented refusal), ACP outside `additionalDirectories` (would
widen what an editor client can make a turn read), ACP cursor
fork points / audio blocks / client filesystem-terminal
capabilities (no trust-safe shape here). ACP `session/delete`
stays unadvertised (no confirmation field; every other delete
here is confirm-gated). Share links were not expanded (hosted
share still passed on). Still missing on row 38: a web
terminal, a packaged IDE extension, hosted/TLS mode, a built-in
browser. Screenshot `docs/screenshots/serve.png` regenerated
(real served page in the approved near-black design, Hooks
button visible, assertions first — fixture project hooks listed
disabled as metadata only with command/path/error markers
withheld and the unsupported entry counted,
`?run=`/`?enable=`/run-method/unknown-session refusals, 401,
Hooks button/panel in the page; inspected) and
`docs/screenshots/help.png` regenerated for the help line.
Validation: baseline first (parity 16/28/0, Cargo 1112 = 1107
unit [224 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI
1842, DEMO 3574, docs site 14 pages, 369 screenshots), then
Cargo 1114 (1109 unit [226 CLI + 883 core] + 5 E2E, 3 LSP + 1
doc ignored; 2 new serve tests), UI 1842, DEMO 3574,
clippy/fmt clean, docs site rebuilt (14 pages), 369
screenshots. Experiential Labs untouched (no turn runs, no
request reshaped; its low/high/max variant guard stays the chat
child's).

## Deepened in round 404

- **Read-only session formatter list in the web UI — the formatters a
session would try after a write/edit, without running or probing any
of them** (rows 38/17 improve; counts unchanged **16 present / 28
partial / 0 missing**): the highest-ranked partial is still
serve/web/IDE (row 38), and its formatter visibility was nothing at
all — the page could show a session's LSP/MCP servers, agents,
skills, tools and commands, but not whether formatting is even on,
who turned it on or off, which entries are disabled or incomplete,
or which extensions each covers. A web turn already resolves
formatters through the chat bridge (core `discover_formatters` over
the session's stored folder — trusted/user/global layers may enable
and define `command`/`environment`/`extensions`, project config is
tighten-only and may only disable, because a formatter command is
code execution), so `GET /api/sessions/{id}/formatters` (token
required) now returns that same set as metadata only — name,
built-in/custom, source layer category, extensions,
disabled/runnable/eligible flags, requirement and mode labels,
command/environment presence counts — plus enabled/enabled-by/
disabled-by and built-in/custom/disabled/runnable/eligible/
incomplete/stdin-stdout/warning counts. The program, arguments, env
names and values and warning text are never selected (source labels
are mapped to layer categories, never path-shaped text), and listing
runs and probes nothing (no formatter executes, no `air` identity
probe, no executable or project-requirement check), so `eligible`
is the config state only, never a claim the command is installed or
its requirement is met; there is no run/enable/edit/delete route
and no query parameters (a `?run=` selector refuses 400 by name),
wrong methods 405, no token 401, unknown session 404 (never an
empty list posing as measured), a stored folder that no longer
exists 409 rather than listing another folder's formatters, an
unreadable app config 409 rather than a partial set. The
Formatters panel renders as `textContent`, hides on session switch,
refreshes after a turn if left open, and has no run/enable/edit
control. Settings name `formatters_read_only`, help names the
read-only Formatters list. Candidates weighed and not forced: a web
terminal (a shell bypasses the turn permission gate), ACP
`systemPrompt` (changes what a turn obeys, stays a documented
refusal), ACP outside `additionalDirectories` (would widen what an
editor client can make a turn read), ACP cursor fork points / audio
blocks / client filesystem-terminal capabilities (no trust-safe
shape here). ACP `session/delete` stays unadvertised (no
confirmation field; every other delete here is confirm-gated).
Share links were not expanded (hosted share still passed on).
Still missing on row 38: a web terminal, a packaged IDE extension,
hosted/TLS mode, a built-in browser. Screenshot
`docs/screenshots/serve.png` regenerated (real served page in the
approved near-black design, Formatters button visible, assertions
first — on-by-user/disabled/configured/custom/incomplete fixture
entries listed as metadata only with program/arg/env markers
withheld, `?run=`/run-method/unknown-session refusals, 401,
Formatters button/panel in the page; inspected) and
`docs/screenshots/help.png` regenerated for the help line.
Validation: baseline first (parity 16/28/0, Cargo 1110 = 1105 unit
[222 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI 1842, DEMO
3574, docs site 14 pages, 369 screenshots), then Cargo 1112 (1107
unit [224 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored; 2 new
serve tests), UI 1842, DEMO 3574, clippy/fmt clean, docs site
rebuilt (14 pages), 369 screenshots. Experiential Labs untouched
(no turn runs, no request reshaped; its low/high/max variant guard
stays the chat child's).

## Deepened in round 403

- **Read-only session LSP list in the web UI — the language servers a
session could use, without spawning any of them** (rows 38/16 improve;
counts unchanged **16 present / 28 partial / 0 missing**): the
highest-ranked partial is still serve/web/IDE (row 38), and its LSP
visibility was nothing at all — the page could show a session's MCP
servers, agents, skills, tools and commands, but not which language
servers a turn in that session could call, which are disabled or
incomplete, or which the folder would even detect. A web turn already
resolves LSP through the chat bridge (merged `lsp` config for the
session's stored folder — trusted/user layers may enable and define
`command`/`env`/`initialization`/`extensions`, project config may only
disable, because a server command is code execution), so `GET
/api/sessions/{id}/lsp` (token required) now returns that same set as
metadata only — id, built-in/custom, binary label, extensions,
enabled/usable/detected/installed flags, configured-command/env/
initialization presence — plus configured-enabled/any-enabled and
enabled/disabled/custom/incomplete/detected/installed counts.
Commands, arguments, env names and values, initialization options,
env-override values and found binary paths are never selected (an
unresolvable override is a flag, never its text), and merged-config
warning text is counted not echoed. Listing spawns nothing, downloads
nothing and runs no diagnostics (`installed` is a PATH/presence check
and `detected` the same extension/marker scan a project diagnostics
run starts from — neither is a liveness claim); there is no
run/enable/install/delete route and no query parameters (a `?run=`
selector refuses 400 by name), wrong methods 405, no token 401,
unknown session 404 (never an empty list posing as measured), a stored
folder that no longer exists 409 rather than listing another folder's
servers, an unreadable app config 409 rather than a partial set. The
LSP panel renders as `textContent`, hides on session switch, refreshes
after a turn if left open, and has no run/enable/install control.
Settings name `lsp_read_only`, help names the read-only LSP list.
Candidates weighed and not forced: a web terminal (a shell bypasses
the turn permission gate), ACP `systemPrompt` (changes what a turn
obeys, stays a documented refusal), ACP outside
`additionalDirectories` (would widen what an editor client can make a
turn read), ACP cursor fork points / audio blocks / client
filesystem-terminal capabilities (no trust-safe shape here). ACP
`session/delete` stays unadvertised (no confirmation field; every
other delete here is confirm-gated). Share links were not expanded
(hosted share still passed on). Still missing on row 38: a web
terminal, a packaged IDE extension, hosted/TLS mode, a built-in
browser. Screenshot `docs/screenshots/serve.png` regenerated (real
served page in the approved near-black design, LSP button visible,
assertions first — disabled/configured/custom/incomplete fixture
servers listed as metadata only with command/arg/env/initialization
markers withheld, detected flags from the fixture files, `?run=`/
run-method/unknown-session refusals, 401, LSP button/panel in the
page; inspected) and `docs/screenshots/help.png` regenerated for the
help line. Validation: baseline first (parity 16/28/0, Cargo 1108 =
1103 unit [220 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored, UI
1842, DEMO 3574, docs site 14 pages, 369 screenshots), then Cargo 1110
(1105 unit [222 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc ignored; 2 new
serve tests), UI 1842, DEMO 3574 (first DEMO run stopped incomplete
at 2958 checks when leaked Chromium profiles filled the 512 MiB
tmpfs; only those stale boc-* profiles were cleared and the rerun
passed all 3574), clippy/fmt clean, docs site rebuilt (14 pages), 369
screenshots. Experiential Labs untouched (no turn
runs, no request reshaped; its low/high/max variant guard stays the
chat child's).

## Deepened in round 402

- **Read-only session MCP list in the web UI — the servers a session would
actually be configured with, without connecting to any of them** (rows
38/10 improve; counts unchanged **16 present / 28 partial / 0
missing**): the highest-ranked partial is still serve/web/IDE (row 38),
and its MCP visibility was the server folder's native-config ids in
Settings — never the open session's resolved set, whether an entry is
disabled, or whether it is structurally broken. A web turn already
resolves MCP through the chat bridge (core
`installed_servers_with_trusted` over the merged config for the
session's stored folder — user `config.json`/`mcp.json` plus trusted
OpenCode layers, project config cannot add a server, `mcp.use` policy
denies removed exactly as one-shot chat), so `GET
/api/sessions/{id}/mcp` (token required) now returns that same set as
metadata only — id, transport, source, also-trusted/catalog,
enabled/connectable/problem flags, auth shape, arg/env/header counts,
timeout, protocol/codemode/pool labels, note count — plus
enabled/disabled/problem and policy-denied counts. URLs, commands, args,
env and header names/values, OAuth registration fields and cwd are never
selected, transport/protocol/auth are allowlisted labels (an
unrecognized value reads unknown/null, never echoed), the structural
problem is a flag never its text, policy-denied servers are counted
never named, and merged-config warning text is counted not echoed.
Listing connects to nothing, spawns no stdio child and starts no OAuth
sign-in (`connectable` is the structural check only, never a liveness
claim); there is no connect/enable/auth/delete route and no query
parameters (a `?connect=` selector refuses 400 by name), wrong methods
405, no token 401, unknown session 404 (never an empty list posing as
measured), a stored folder that no longer exists 409 rather than listing
another folder's servers, an unreadable app config or installed-server
list 409 rather than a partial set. The MCP panel renders as
`textContent`, hides on session switch, refreshes after a turn if left
open, and has no connect/enable/sign-in control. Settings name
`mcp_read_only`, help names the read-only MCP list. Candidates weighed
and not forced: a web terminal (a shell bypasses the turn permission
gate), ACP `systemPrompt` (changes what a turn obeys, stays a documented
refusal), ACP outside `additionalDirectories` (would widen what an
editor client can make a turn read), ACP cursor fork points / audio
blocks / client filesystem-terminal capabilities (no trust-safe shape
here). ACP `session/delete` stays unadvertised (no confirmation field;
every other delete here is confirm-gated). Share links were not expanded
(hosted share still passed on). Still missing on row 38: a web terminal,
a packaged IDE extension, hosted/TLS mode, a built-in browser.
Screenshot `docs/screenshots/serve.png` regenerated (real served page in
the approved near-black design, MCP button visible, assertions first —
disabled fixture servers listed as metadata only with
URL/command/arg/env/header markers withheld, policy-denied counted never
named, `?connect=`/connect-method/unknown-session refusals, 401, MCP
button/panel in the page; inspected) and `docs/screenshots/help.png`
regenerated for the help line. Validation: baseline first (parity
16/28/0, Cargo 1106 = 1101 unit [218 CLI + 883 core] + 5 E2E, 3 LSP + 1
doc ignored, UI 1842, DEMO 3574, docs site 14 pages, 369 screenshots),
then Cargo 1108 (1103 unit [220 CLI + 883 core] + 5 E2E, 3 LSP + 1 doc
ignored; 2 new serve tests), UI 1842, DEMO 3574, clippy/fmt clean, docs
site rebuilt (14 pages), 369 screenshots. Experiential Labs untouched
(no turn runs, no request reshaped; its low/high/max variant guard stays
the chat child's).

## Deepened in round 401

- **Session-scoped agent list + picker in the web UI — the agents a
session would actually resolve, not the server folder's** (rows 38/2
improve; counts unchanged **16 present / 28 partial / 0 missing**): the
highest-ranked partial is still serve/web/IDE (row 38), and its composer
agent picker had a real correctness gap — it read `GET /api/agents` (the
server folder) once at boot, so a session bound to another folder was
offered that folder's agents instead of its own, subagent-only agents
(task/general/explore/scout) were offered as if they could be primary,
and the `default` option never said which agent it meant. A web turn
already resolves agents over the session's stored folder through the
chat bridge (core `discover_agents` + `effective_agents`, merged
`default_agent` resolved exactly as one-shot chat), so `GET
/api/sessions/{id}/agents` (token required) now returns that same set as
metadata only — name, description, kind, source, model/variant/color
labels, hidden/disabled/overrides-built-in/usable-as-
primary/subagent/default flags, warning count — plus the resolved
default (configured name, applied/warning/error flags; warning and error
text withheld because it can name paths). Agent prompts, source paths,
permission patterns, tool toggles and model options are never selected,
warning/load-error/merged-config text is counted not echoed, labels are
control-stripped and capped (model/variant labels with
whitespace/control drop to null), rows cap at 100 with truncation named.
Listing runs nothing; there is no create/edit/delete route and no query
parameters (a `?prompt=` selector refuses 400 by name), wrong methods
405, no token 401, unknown session 404 (never an empty list posing as
measured), a stored folder that no longer exists 409 rather than listing
another folder's agents, an unreadable app config 409 rather than
labelling a default it cannot resolve; a disabled build/plan override
still lists, with no default named and the error flagged. The picker is
rebuilt from this list on session switch (only visible, enabled,
primary-usable agents; the default option names the resolved default; a
selection absent in the new session resets to default instead of sending
a name the turn would refuse), the Agents panel renders as
`textContent`, hides on session switch, refreshes after a turn if left
open, and its only action puts a usable primary agent in the picker — it
never sends. Settings name `agents_read_only` (and the previously
missing skills row in the page's web-surface section), help names the
read-only Agents list. Candidates weighed and not forced: a web terminal
(a shell bypasses the turn permission gate), ACP `systemPrompt` (changes
what a turn obeys, stays a documented refusal), ACP outside
`additionalDirectories` (would widen what an editor client can make a
turn read), ACP cursor fork points / audio blocks / client filesystem-
terminal capabilities (no trust-safe shape here). ACP `session/delete`
stays unadvertised (no confirmation field; every other delete here is
confirm-gated). Share links were not expanded (hosted share still passed
on). Still missing on row 38: a web terminal, a packaged IDE extension,
hosted/TLS mode, a built-in browser. Screenshot
`docs/screenshots/serve.png` regenerated (real served page in the
approved near-black design, Agents button visible, assertions first —
fixture reviewer listed as metadata only with prompt/permission/path
withheld, task flagged not primary-usable, default named,
`?prompt=`/create-method/unknown-session refusals, 401, Agents
button/panel/picker-refresh in the page; inspected) and
`docs/screenshots/help.png` regenerated for the help line. Validation:
baseline first (parity 16/28/0, Cargo 1104 = 1099 unit [216 CLI + 883
core] + 5 E2E, 3 LSP + 1 doc ignored, UI 1842, DEMO 3574, docs site 14
pages, 369 screenshots), then Cargo 1106 (1101 unit [218 CLI + 883 core]
+ 5 E2E, 3 LSP + 1 doc ignored; 2 new serve tests), UI 1842, DEMO 3574,
clippy/fmt clean, docs site rebuilt (14 pages), 369 screenshots.
Experiential Labs untouched (no turn runs, no request reshaped; its
low/high/max variant guard stays the chat child's).

## Deepened in round 400

- **Read-only skill list in the web UI** (rows 38/20 improve; counts
unchanged **16 present / 28 partial / 0 missing**): a web turn already
indexes skills through the chat bridge (core
`discover_skills_with_configured` over the turn folder, configured
`skills` directories from merged config, `skill.use` policy denies
removed exactly as one-shot chat), but the served page gave no way to
see which skills exist. `GET /api/sessions/{id}/skills` (token
required) returns the open session's skills as index metadata only —
name, description, source, plugin, license/compatibility, resource
count, warning count — for the token holder, who could already run
turns in that session, so nothing is widened. Skill bodies, sibling
resource names, frontmatter `allowed-tools` text and source paths are
never selected, and warning/load-error/merged-config text is counted,
never echoed; policy-denied skills are counted, never named. Listing
loads nothing into any context and executes nothing; there is no load
route (pulling a body in is a turn's `load_skill` call through the
permission gate, or the explicit `boc skills show`) and no
install/edit/delete route, no query parameters (a `?load=` selector
refuses 400 by name), wrong methods 405, no token 401, unknown session
404 (never an empty list posing as measured), a stored folder that no
longer exists 409 rather than listing another folder's skills, an
unreadable app config 409 rather than listing without configured
directories and policy denies resolved. Labels are control-stripped
and capped, rows cap at 100 with truncation named, rendered as
`textContent`; the Skills panel hides on session switch and refreshes
after a turn if left open. Candidates weighed and not forced: a web
terminal (a shell bypasses the turn permission gate), ACP
`systemPrompt` (changes what a turn obeys, stays a documented
refusal), ACP cursor fork points / audio blocks / client filesystem-
terminal capabilities (no trust-safe shape here). ACP `session/delete`
stays unadvertised (no confirmation field; every other delete here is
confirm-gated). Share links were not expanded (hosted share still
passed on). Still missing on row 38: a web terminal, a packaged IDE
extension, hosted/TLS mode, a built-in browser. See `docs/SERVE.md`.

## Deepened in round 399

- **Read-only custom-tool list in the web UI** (rows 38/18
  improve; counts unchanged **16 present / 28 partial
  / 0 missing**): a web turn already registers
  code-defined custom tools through the chat bridge
  (core `discover_custom_tools` over the turn folder,
  project-tools opt-in resolved from config + env
  exactly as one-shot chat), but the served page gave
  no way to see which tools exist or whether project
  code is still disabled. `GET /api/sessions/{id}/tools`
  (token required) returns the open session's custom
  tools as metadata only — name, export, description,
  argument names/types/required-ness, source, trusted,
  enabled, timeout/output caps, warning count — for
  the token holder, who could already run turns in
  that session, so nothing is widened. The fixed
  command argv, inherited env names, manifest cwd and
  source paths are never selected, argument
  defaults/enums/patterns are not shown, and
  warning/load-error text is counted, never echoed.
  Listing executes nothing; there is no run route (a
  call is a turn's, through the permission gate) and
  no enable route (flipping the project-tools opt-in
  over HTTP would widen trust — it stays in desktop
  Settings / `boc config` / env), no query parameters
  (a `?enable=` selector refuses 400 by name), wrong
  methods 405, no token 401, unknown session 404
  (never an empty list posing as measured), a stored
  folder that no longer exists 409 rather than listing
  another folder's tools, an unreadable config named
  with project tools shown disabled. Labels are
  control-stripped and capped, rows cap at 100 with
  truncation named, rendered as `textContent`; the
  Tools panel hides on session switch and refreshes
  after a turn if left open. Candidates weighed and
  not forced: a web terminal (a shell bypasses the
  turn permission gate), ACP `systemPrompt` (changes
  what a turn obeys, stays a documented refusal), ACP
  cursor fork points / audio blocks / client
  filesystem-terminal capabilities (no trust-safe
  shape here). ACP `session/delete` stays
  unadvertised (no confirmation field; every other
  delete here is confirm-gated). Share links were not
  expanded (hosted share still passed on). Still
  missing on row 38: a web terminal, a packaged IDE
  extension, hosted/TLS mode, a built-in browser.
  See `docs/SERVE.md`.

## Deepened in round 397

- **Read-only session summary in the web UI** (row 38
  improves; counts unchanged **16 present / 28 partial
  / 0 missing**): `boc sessions summarize --show`
  prints the stored on-demand summary (round 270) and
  contacts nothing, but the served web UI could read
  the whole transcript and not the summary written to
  save reading it. `GET /api/sessions/{id}/summary`
  (token required) returns the open session's stored
  summary — text, model, covered message count,
  current count, `stale` when they differ — for the
  token holder, who could already read every message
  it describes, so nothing is widened. Showing it
  contacts no model and spends nothing; there is no
  generate route (generating is an explicit,
  provider-spending desktop/CLI job, never a panel
  side effect) and no edit/delete route (wrong methods
  405), no query parameters (a `?generate=` selector
  refuses 400 by name), no token 401, unknown session
  404 (never an empty summary posing as measured; a
  never-summarized session is an honest empty).
  `project_path` is not selected, text/model are
  control-stripped and capped with truncation named,
  out-of-range counts clamp, rendered as `textContent`;
  the Summary panel hides on session switch and
  refreshes after a turn if left open. Candidates
  weighed and not forced: a web terminal (a shell
  bypasses the turn permission gate), ACP
  `systemPrompt` (changes what a turn obeys, stays a
  documented refusal), ACP cursor fork points / audio
  blocks / client filesystem-terminal capabilities (no
  trust-safe shape here). ACP `session/delete` stays
  unadvertised (no confirmation field; every other
  delete here is confirm-gated). Share links were not
  expanded (hosted share still passed on). Still
  missing on row 38: a web terminal, a packaged IDE
  extension, hosted/TLS mode, a built-in browser.
  See `docs/SERVE.md`.

## Deepened in round 396

- **Read-only child-session list in the web UI** (rows 38/3
  improve; counts unchanged **16 present / 28 partial
  / 0 missing**): the desktop has a child-session bar
  and `boc sessions children` lists them, the served
  web UI could search, diff, show settings, tasks and
  usage but only saw a child count on the session
  payload and children labelled in search.
  `GET /api/sessions/{id}/children` (token required)
  returns the open session's stored subagent children
  oldest first as metadata only — title, agent,
  message count, flags, timestamps — for the token
  holder, who could already read the parent transcript
  and every child a search hit names, so nothing is
  widened. No query parameters (a `?agent=` selector
  refuses 400 by name), no create/rename/delete route
  (wrong methods 405), no token 401, unknown session
  404 (never an empty list posing as measured; no
  subagents yet is an honest empty, and a child asked
  for its own children is an honest empty with
  `parent_is_child` naming depth-one). `project_path`
  and worktree fields are not selected, transcript
  bodies are not in the list payload, labels are
  control-stripped and capped, rows cap at 100 with
  truncation named while count/total messages cover
  every child, rendered as `textContent`; the Children
  panel hides on session switch, refreshes after a
  turn if left open, and viewing a child renders its
  stored messages inside the panel only — the composer
  still targets the parent, so continue-in-place stays
  unbuilt (children inspect/fork only). Candidates
  weighed and not forced: a web terminal (a shell
  bypasses the turn permission gate), ACP
  `systemPrompt` (changes what a turn obeys, stays a
  documented refusal), ACP cursor fork points / audio
  blocks / client filesystem-terminal capabilities (no
  trust-safe shape here). ACP `session/delete` stays
  unadvertised (no confirmation field; every other
  delete here is confirm-gated). Share links were not
  expanded (hosted share still passed on). Still
  missing on row 38: a web terminal, a packaged IDE
  extension, hosted/TLS mode, a built-in browser.
  See `docs/SERVE.md`.

## Deepened in round 395

- **Read-only session usage in the web UI** (row 38
  improves; counts unchanged **16 present / 28 partial
  / 0 missing**): the desktop has a usage panel and
  `boc usage`/`boc stats` report it, the served web UI
  could search, diff, show settings and tasks but not
  what the open session's turns cost in tokens.
  `GET /api/sessions/{id}/usage` (token required)
  returns the open session's provider-reported usage
  — totals with cache/reasoning split, per-model and
  per-kind breakdowns, recent calls — for the token
  holder, who could already run turns in that
  session, so nothing is widened. No query parameters
  (a `?model=` selector refuses 400 by name), no
  edit/reset route (wrong methods 405 — recorded
  usage is accounting history), no token 401,
  unknown session 404 (never zero totals posing as
  measured; no reported usage yet is an honest zero,
  and the note says a provider may not report).
  Cost sums only known-pricing calls with
  `unknown_cost_calls` naming the rest; a stored
  non-finite/negative cost reads as unknown. Labels
  are allowlisted, control-stripped and capped,
  attribution ids are not selected, rows are capped
  with truncation named while totals cover every
  record, rendered as `textContent`; the Usage panel
  hides on session switch and refreshes after a turn
  if left open. Candidates weighed and not forced: a
  web terminal (a shell bypasses the turn permission
  gate), ACP `systemPrompt` (changes what a turn
  obeys, stays a documented refusal), ACP cursor fork
  points / audio blocks / client
  filesystem-terminal capabilities (no trust-safe
  shape here). ACP `session/delete` stays
  unadvertised (no confirmation field; every other
  delete here is confirm-gated). Share links were not
  expanded (hosted share still passed on). Still
  missing on row 38: a web terminal, a packaged IDE
  extension, hosted/TLS mode, a built-in browser.
  See `docs/SERVE.md`.

## Deepened in round 394

- **Read-only task list in the web UI** (row 38
  improves; counts unchanged **16 present / 28 partial
  / 0 missing**): the desktop has a task panel, the
  served web UI could search, diff and show settings
  but not the checklist `todo_write` maintains.
  `GET /api/sessions/{id}/todos` (token required)
  returns the open session's stored checklist with
  counts by status for the token holder, who could
  already read the transcript it summarises, so
  nothing is widened. No query parameters (a
  `?status=` selector refuses 400 by name), no edit
  route (wrong methods 405 — rewriting the plan is
  the agent's `todo_write` act in a turn), no token
  401, unknown session 404 (never an empty list posing
  as measured; no list yet is an honest empty).
  Items are allowlisted (id/content/status/priority),
  control-stripped and character-capped, item-capped
  at core's maximum with `truncated` named, counts
  over the whole stored list, rendered as
  `textContent`; the Tasks panel hides on session
  switch and refreshes after a turn if left open.
  Candidates weighed and not forced: a web terminal
  (a shell bypasses the turn permission gate), ACP
  `systemPrompt` (changes what a turn obeys, stays a
  documented refusal), ACP cursor fork points / audio
  blocks / client filesystem-terminal capabilities
  (no trust-safe shape here). ACP `session/delete`
  stays unadvertised (no confirmation field; every
  other delete here is confirm-gated). Share links
  were not expanded (hosted share still passed on).
  Still missing on row 38: a web terminal, a packaged
  IDE extension, hosted/TLS mode, a built-in browser.
  See `docs/SERVE.md`.

## Deepened in round 393

- **Read-only session search in the web UI, explicit
  ask only** (row 38 improves; counts unchanged
  **16 present / 28 partial / 0 missing**): the desktop
  has full-text session search, the served web UI could
  only list and open. `POST /api/sessions/search`
  (token required) runs core's search — titles,
  project/branch/agent labels and message bodies incl.
  tool-call names/arguments, terms ANDed, quoted
  phrases kept — for a token holder who could already
  read every session a hit can name, so nothing is
  widened. The query rides in the JSON body, never the
  URL (no query parameters at all; `?query=` refuses
  400 by name), is capped at 200 characters with
  control characters refused, and is never echoed,
  including in refusals; unknown fields refuse by
  name, `limit` is an integer 1–50, wrong methods 405
  (`search` is a reserved segment, never a lookup or
  delete target), no token 401. Stored system messages
  are excluded by core (instructions/memory are never
  searchable or snippeted); hits are an allowlisted,
  control-stripped, capped projection with no
  `project_path` selected, rendered as `textContent`;
  archived hits are flagged and subagent-child hits
  are labelled (agent + parent) and open the parent.
  The sidebar search runs only on the explicit
  Search/Enter ask, never per keystroke. Candidates
  weighed and not forced: a web terminal (a shell
  bypasses the turn permission gate, gated or not),
  ACP `systemPrompt` (changes what a turn obeys, stays
  a documented refusal), ACP cursor fork points /
  audio blocks / client filesystem-terminal
  capabilities (no trust-safe shape here). ACP
  `session/delete` stays unadvertised (no confirmation
  field; every other delete here is confirm-gated).
  Share links were not expanded (hosted share still
  passed on). Still missing on row 38: a web terminal,
  a packaged IDE extension, hosted/TLS mode, a
  built-in browser. See `docs/SERVE.md`.

## Deepened in round 392

- **TUI MCP resource picker, explicit listing only**
  (rows 36/11 improve; counts unchanged
  **16 present / 28 partial / 0 missing**): MCP
  resources stay out of the `@` menu — listing them
  means connecting to (stdio: spawning) every enabled
  server, which must never happen on startup or on
  typing `@`. Ctrl+R / bare `/resources` is the
  explicit ask: the runner spawns
  `boc mcp resources --json --timeout 15` off the event
  loop (new CLI verb, same shape for scripts), which
  connects enabled, policy-allowed installed servers
  in parallel for initialize + resources/templates
  list only, then shutdown — no resource read, no tool
  call, nothing sent to a model. Disabled,
  policy-denied and problem servers are named skipped
  and never contacted; a named one refuses before
  contact. Enter inserts `@server:uri` text only (the
  turn fetches it like a typed mention, live-list
  validated); templates insert their `{…}` form with a
  fill-in note; URIs that cannot round-trip the
  mention parser are labelled not attachable and
  refuse in place (attachability re-verified in the
  TUI, rows capped at 500 with truncation named).
  Candidates weighed and not forced: a web terminal
  (a shell is not read-only, gated or not), ACP
  `systemPrompt` (changes what a turn obeys, stays a
  documented refusal), ACP cursor fork points / audio
  blocks / client filesystem-terminal capabilities
  (no trust-safe shape here). ACP `session/delete`
  stays unadvertised (no confirmation field; every
  other delete here is confirm-gated). Share links
  were not expanded (hosted share still passed on).
  Still missing on row 36: MCP resources in the `@`
  menu itself (deliberate), per-hunk diff accept,
  fuzzy palette, proven Windows terminal behaviour.
  See `docs/TUI.md`.

## Deepened in round 391

- **TUI image/file attach picker** (row 36 improves;
  counts unchanged **16 present / 28 partial /
  0 missing**): Ctrl+F / `/attach` over the
  launch-folder snapshot, Enter toggles and stays
  open, cap 16, pending files captured into the
  submitted/queued request and riding as
  `chat --file=<path>` under core validation;
  `/queue edit` merges them back, session switch
  drops them named, and the picker refuses when the
  open session is bound to another folder. (Section
  restored in round 392 — the row table and morning
  summary carried round 391, this section was
  missing.) See `docs/TUI.md`.

## Deepened in round 390

- **ACP `additionalDirectories` inside the session
  folder** (row 38 improves; counts unchanged
  **16 present / 28 partial / 0 missing**): on
  `session/new`/`load`/`resume`/`fork` a client may
  name up to 16 extra roots, each an absolute,
  existing directory canonically inside the session
  folder (duplicates collapse, empty/`null`/omitted
  mean none) — a subset of what the turn could
  already reach, so no access is widened, no grant
  is added and nothing is persisted; validation runs
  against the folder the turn will actually run in,
  before anything is created, attached or copied.
  An outside root (symlink escape and `..` included),
  a relative/missing/non-string entry, a non-array
  value or an over-cap list refuses `-32602` by
  index, value un-echoed — never silently dropped,
  never silently granted; a genuine second workspace
  root outside the folder stays unsupported (open it
  as its own session). `session/new` is now strict
  like the stored-session methods (`systemPrompt`
  refuses by name, non-array `mcpServers` refuses,
  `cwd` un-echoed), one shared validator for all
  four methods. Candidates weighed and not forced:
  a web terminal (a shell is not read-only, gated
  or not), TUI MCP `@` resources / attach picker
  (new trust/connection surfaces), ACP
  `systemPrompt` (changes what a turn obeys). ACP
  `session/delete` stays unadvertised (no
  confirmation field; every other delete here is
  confirm-gated). Share links were not expanded
  (hosted share still passed on). Still missing:
  ACP `session/delete`, outside-folder
  `additionalDirectories`, `systemPrompt`, cursor
  fork points, audio blocks, client
  filesystem/terminal capabilities, a packaged IDE
  extension, hosted/TLS mode, built-in browser, web
  terminal. See `docs/SERVE.md`.

## Deepened in round 389

- **Distinct `worktree` in custom-tool context** (row 18
  improves; counts unchanged **16 present / 28 partial /
  0 missing**): the stdin context now carries
  `worktree` beside `directory` — the git worktree root
  containing the session folder (equal at a checkout
  root, an ancestor for a subdirectory session, the
  linked checkout itself for a linked worktree or
  submodule), or `null` outside a worktree this app can
  honestly name, plus the `BOC_CUSTOM_TOOL_WORKTREE`
  env mirror. Derivation is a pure filesystem walk for
  the nearest valid `.git` marker: git is never
  spawned (no repo config/hook/filter/fsmonitor can
  run), `GIT_DIR`/`GIT_WORK_TREE` are not consulted, a
  malformed marker stops at `null` rather than
  claiming a parent repo, inside-`.git` and bare repos
  report `null`, and absent context mirrors are
  removed from the child env so a manifest cannot
  spoof them. Candidates weighed and not forced: a web
  terminal (a shell is not read-only, gated or not),
  ACP `additionalDirectories`/`systemPrompt` (widen
  what an editor client can make a turn read or obey),
  TUI MCP `@` resources / attach picker (new
  trust/connection surfaces). ACP `session/delete`
  stays unadvertised (no confirmation field; every
  other delete here is confirm-gated). Share links
  were not expanded (hosted share still passed on).
  Still missing: TS/JS custom-tool definitions,
  built-in shadowing, `AbortSignal` polling, camelCase
  exports. See `docs/CUSTOM-TOOLS.md`.

## Deepened in round 388

- **Read-only settings in the web UI** (row 38
  improves; counts unchanged **16 present / 28 partial /
  0 missing**): `GET /api/settings` returns an
  allowlisted summary (bind/loopback/auth, server
  folder, configured `config.json` defaults labelled as
  configured, provider counts + configured ids, MCP ids
  + enabled state, agent counts, project-trust opt-ins
  reported never flipped, web-surface limits) and the
  near-black page gains a Settings button/panel
  (text-only render, no edit control). The payload is
  built field by field — `AppConfig`, provider entries
  and MCP entries are never serialized — so literal
  keys, base URLs, headers, MCP urls/commands/args/env,
  the update URL, the config directory and the token
  cannot appear; malformed labels drop to `null`, an
  unreadable config reads `config_readable: false`, no
  query parameters (`?section=` refuses 400), wrong
  methods 405 (no edit route exists), and asking
  changes nothing on disk. Candidates weighed and not
  forced: a web terminal (a shell is not read-only),
  TUI MCP `@` resources / attach picker (new
  trust/connection surfaces), a distinct custom-tool
  `worktree` field (smaller row-18 deepen), ACP
  `additionalDirectories`/`systemPrompt` (widen what an
  editor client can make a turn read or obey). ACP
  `session/delete` stays unadvertised (no confirmation
  field; every other delete here is confirm-gated).
  Still missing: ACP `session/delete`,
  `additionalDirectories`, `systemPrompt`, cursor fork
  points, audio blocks, client filesystem/terminal
  capabilities, a packaged IDE extension, hosted/TLS
  mode, built-in browser, web terminal. Share links
  were not expanded (hosted share still passed on).
  See `docs/SERVE.md`.

## Deepened in round 387

- **Read-only diff review in the web UI** (row 38
  improves; counts unchanged **16 present / 28 partial /
  0 missing**): `GET /api/sessions/{id}/diff` returns the
  open session's git status/stat/unstaged+staged diff and
  the near-black page gains a Diff button/panel
  (text-only render, refresh after turn, hidden on
  session switch). The folder comes from the stored
  session, never the client — no query parameters at all
  (`?path=` refuses 400), a gone stored folder refuses
  409; git is argv-fixed and hardened like core's
  `git_diff` (`--no-ext-diff --no-textconv`, fsmonitor
  off, optional locks off, `-- .` pathspec scoped to the
  session folder, capped, 10 s timeout-kill); untracked
  files list in status, contents never read; non-git is
  `is_git: false`. ACP `session/delete` was re-checked
  against the documented ACP/OpenCode shape
  (`{sessionId}`, empty result, missing succeeds, active
  prompt ends like cancel) and stays unadvertised: no
  confirmation field, and every other delete path here
  is confirm-gated (HTTP `confirm: true`, CLI preview +
  `--yes`, desktop dialog). Still missing: ACP
  `session/delete`, `additionalDirectories`,
  `systemPrompt`, cursor fork points, audio blocks,
  client filesystem/terminal capabilities, a packaged
  IDE extension, hosted/TLS mode, built-in browser, web
  terminal/settings. Share links were not expanded
  (hosted share still passed on). See `docs/SERVE.md`.

## Deepened in round 386

- **`session/fork` over ACP** (row 38 improves;
  counts unchanged **16 present / 28 partial / 0
  missing**): `initialize` advertises
  `sessionCapabilities.fork: {}` and
  `session/fork {sessionId, cwd?, mcpServers?}`
  branches a stored session through core's fork
  (transcript/todos/summary, never usage/pin/archive),
  attaches the branch, and returns only its new
  `sessionId` — source unchanged, no history replayed,
  promptable immediately. Shared stored-session
  validation with load/resume: forkable = listable
  (top-level, non-archived, stored folder present and
  matching `cwd`); unadvertised
  `additionalDirectories`/`systemPrompt`/
  `configOptions`/`cursorId` refuse by name (no
  cursors announced; fork at the latest stored
  position); mid-prompt fork answers busy and copies
  no half-written transcript; refused forks create
  nothing. Still missing: ACP `session/delete`,
  `additionalDirectories`, `systemPrompt`, cursor
  fork points, audio blocks, client
  filesystem/terminal capabilities, a packaged IDE
  extension, hosted/TLS mode, built-in browser, web
  diff/terminal/settings. Share links were not
  expanded (hosted share still passed on). See
  `docs/SERVE.md`.

## Deepened in round 385

- **`session/close` over ACP** (row 38 improves;
  counts unchanged **16 present / 28 partial / 0
  missing**): `initialize` advertises
  `sessionCapabilities.close: {}` and
  `session/close {sessionId}` detaches the session
  from this ACP process with an empty result. The
  saved session is kept — close is not delete and
  not archive, the store is never touched, list
  still discovers it and load/resume reattach it,
  while prompting before reattaching refuses as an
  unknown sessionId. Closing the running session
  mid-prompt cancels its turn (close answer after
  the prompt result); closing another session
  mid-prompt detaches only that one. Unattached,
  unknown and already-closed closes succeed.
  Strict params (`sessionId`/`_meta` only); a
  malformed close cancels and closes nothing.
  Still missing: ACP `session/fork`/`delete`,
  `additionalDirectories`, `systemPrompt`, audio
  blocks, client filesystem/terminal capabilities,
  a packaged IDE extension, hosted/TLS mode,
  built-in browser, web diff/terminal/settings.
  Share links were not expanded (hosted share
  still passed on). See `docs/SERVE.md`.

## Deepened in round 383

- **`session/resume` over ACP** (row 38 improves;
  counts unchanged **16 present / 28 partial / 0
  missing**): `initialize` advertises
  `sessionCapabilities.resume: {}` and
  `session/resume {sessionId, cwd?, mcpServers?}`
  reattaches to a stored session with an empty
  result and no replay — the stored transcript is
  not even read on this path. It shares load's one
  attach path (`acp_attach_stored`), so strict
  params (unadvertised `additionalDirectories` /
  `systemPrompt` refuse by name), the non-empty
  `mcpServers` refusal, unknown/archived/child
  refusals and the stored-folder `cwd` trust check
  are identical; prompt-after-resume runs through
  the same `boc chat` bridge. Still missing: ACP
  `session/list`/`close`/`fork`/`delete`,
  `additionalDirectories`, `systemPrompt`, audio
  blocks, client filesystem/terminal capabilities,
  a packaged IDE extension, hosted/TLS mode,
  built-in browser, web diff/terminal/settings.
  Share links were not expanded (hosted share
  still passed on). See `docs/SERVE.md`.

## Deepened in round 382

- **Custom-tool invocation context** (row 18 improves;
  counts unchanged **16 present / 28 partial / 0
  missing**): the stdin context always carries
  `sessionID`/`messageID`/`callID`/`agent`/`abort`
  beside tool/directory/source/export. The session is
  the stored session (ephemeral `--no-save` reports
  `null`), the message ID is loop-assigned
  (`msg_<uuid>`) and persisted on the issuing
  assistant message, the agent is the selected custom
  agent or `build`/`plan`, and `abort` states
  `host-kills-process` instead of faking an
  `AbortSignal` — the stop switch kills the tool
  process and a pre-cancelled call spawns nothing.
  Malformed identifiers drop to `null`, safe ones
  ride `BOC_CUSTOM_TOOL_*` env mirrors, trust and
  the permission gate are unchanged, and message IDs
  are stripped from shares/sanitized exports and
  never sent to the provider. Still missing: TS/JS
  definitions, a pollable abort signal/cooperative
  cleanup, a distinct `worktree` field, camelCase
  exports, built-in shadowing (refused). Share links
  were not expanded (hosted share still passed on).
  See `docs/CUSTOM-TOOLS.md`.

## Deepened in round 381

- **Multi-tool custom-tool manifests** (row 18 improves;
  counts unchanged **16 present / 28 partial / 0
  missing**): a manifest whose only top-level key is
  `tools` defines several tools as `<file>_<export>`
  (OpenCode's multiple-exports naming), each with its own
  argv/schema/caps/env/cwd, trust-gated and
  permission-gated by full name, project files disabled
  until opt-in. All-or-nothing per file: mixed keys,
  empty/>16 exports, invalid export names, reserved or
  over-long composed names, or one invalid entry refuse
  the whole file; a trusted collision blocks only that
  export. `context.export`/`BOC_CUSTOM_TOOL_EXPORT` let
  one script dispatch; `boc tools list/show/check`, JSON
  `export`, desktop Settings listing and DEMO
  (`math_add`/`math_multiply`, labelled) name it. Still
  missing: TS/JS definitions, session/agent/message
  context, camelCase exports, built-in shadowing
  (refused). Share links were not expanded (hosted share
  still passed on). See `docs/CUSTOM-TOOLS.md`.

## Deepened in round 380

- **TUI `@` autocomplete** (row 36 improves; counts
  unchanged **16 present / 28 partial / 0 missing**):
  typing `@` at a mention position (core parser positions;
  never an email or `@@`) opens a menu above the composer —
  invocable subagents first (built-ins with overrides plus
  custom subagent/all, disabled/hidden excluded), then
  project files, desktop ranking and caps (4 agents, 8
  files). The file snapshot is core's
  `list_project_files_with_watcher` for the launch folder
  (gitignore/`watcher.ignore`/build dirs pruned, symlinks
  never listed, cap 2000, refreshed at startup and after
  each turn; unrepresentable or non-relative paths never
  list). Enter/Tab inserts `@name`/`@path` text only
  (quoted when the path needs it or shares an agent's name;
  whole-token replacement mid-token) and sends nothing —
  the turn expands mentions as `boc chat` does. Esc
  dismisses for that token without stopping a running turn;
  permission/question overlays close the menu; no-match
  Enter sends as typed, no-match Tab never flips mode;
  history/`/queue edit` restore dismissed. Still missing:
  attach picker, MCP resources in the menu, per-hunk diff
  accept, fuzzy palette, proven Windows terminal behaviour.
  Share links were not expanded (hosted share still passed
  on). See `docs/TUI.md`.

## Deepened in round 379

- **ACP embedded-context blocks** (row 38 improves; counts
  unchanged **16 present / 28 partial / 0 missing**):
  `embeddedContext: true`; `{type: "resource", resource:
  {uri, mimeType?, text}}` blocks inline verbatim in block
  order under a provenance header naming the content
  client-supplied data, not instructions (round-248 MCP
  shape). Strict fields, at most 8 resources, assembled
  prompt still capped at 64k characters (oversized refuses
  whole, never truncates silently). The `uri` is a label
  only — scheme-qualified, no credentials/query/whitespace,
  never fetched or opened; uri-only and `resource_link`
  refuse. Binary `blob`, non-text `mimeType`, empty text
  and control characters refuse by name, values un-echoed.
  A text block is still required (resource-only refuses).
  Share links were not expanded (hosted share still passed
  on). See `docs/SERVE.md`.

## Deepened in round 378

- **TUI prompt queue** (row 36 improves; counts unchanged
  **16 present / 28 partial / 0 missing**): Enter while a
  turn runs queues the prompt (cap 10, in-memory only, full
  queue refuses with text kept), bound to the session, mode,
  agent and model captured at queue time — a Plan-queued
  prompt never drains in Build because Tab moved meanwhile.
  Plain prompts and custom `/commands` queue verbatim;
  built-in slash and `/queue` management act immediately
  mid-turn. A clean finish drains FIFO through the same
  `boc chat --json` bridge child with the captured argv; a
  stopped/failed turn or an other-session head holds the
  queue (`/queue send-next` resumes explicitly, `remove`/
  `edit`/`clear` manage it, unknown verbs/bad indexes refuse
  unrepeated with the composer kept). Share links were not
  expanded (hosted share still passed on). See
  `docs/TUI.md`.

## Deepened in round 377

- **ACP image prompt blocks** (row 38 improves; counts
  unchanged **16 present / 28 partial / 0 missing**):
  `initialize` advertises `promptCapabilities.image: true`
  (audio/embedded-context stay `false` and refuse by type
  name). `session/prompt` parsing is strict (params and
  block fields; unknown fields refuse by name, values never
  echoed) and image validation is core's own before
  anything is staged, stored or contacted (max 4 images,
  5 MiB each, 10 MiB total; PNG/JPEG/GIF/WebP; magic bytes
  must match `mimeType`; canonical base64). Validated bytes
  stage in a fresh CSPRNG-named private temp directory
  (0700/0600 on Unix, deleted when the turn ends) and ride
  to the turn child as `--image=<path>`, so configured
  `attachment.image` limits, storage and the provider wire
  form are `boc chat --image`'s; a block `uri` is metadata
  only, never fetched or opened, and the stored name is
  generated. Image-only prompts refuse (no invented prompt
  words). `session/load` replay inlines a stored image as
  an image block when it still validates and counts one
  that does not. Share links were not expanded (hosted
  share still passed on). See `docs/SERVE.md`.

## Deepened in round 376

- **ACP `session/load`** (row 38 improves; counts unchanged
  **16 present / 28 partial / 0 missing**): `loadSession:
  true`; strict params, top-level non-archived sessions
  only, the stored project folder is the turn folder (a
  mismatched client `cwd` or a vanished stored folder
  refuses by name), and stored history replays as
  `session/update` notifications before the result —
  system messages omitted, chunks capped with the
  truncation named. Prompt-after-load is the same chat
  bridge child. See `docs/SERVE.md`.

## Deepened in round 375

- **`--fork` and `--variant` over serve/attach** (rows
  37/38 improve; counts unchanged **16 present / 28
  partial / 0 missing**): `POST /api/sessions/{id}/fork`
  branches a session server-side with core's fork
  (transcript/todos/summary copied, usage/pin/archive
  never; 409 while a turn runs in the source), and the
  turn body carries an optional `variant` shape-checked
  un-echoed and passed to the child's own `--variant`
  (declared/undeclared/Experiential rules are the chat
  CLI's). `boc attach` and `boc run --attach` take
  `--fork` (needs `--session`/`--continue`, branches
  before the first turn, source untouched) and
  `--variant <name>`; the web UI gains a Fork button and
  a variant field. `--file`/`--share` still refuse by
  name; share links were not expanded (hosted share
  still passed on). See `docs/SERVE.md`.

## Deepened in round 374

- **`boc run --attach <url>` — OpenCode's attach spelling**
  (rows 37/38 improve; counts unchanged **16 present /
  28 partial / 0 missing**): `--attach` in the `boc run`
  flag prefix switches from the shell runner to the attach
  client, translated to canonical `boc attach` argv (one
  parser, one loopback/token policy, one turn path; plain
  `boc run` and `--attach` after the command word or `--`
  stay shell). `--continue`/`-c` (also on `boc attach`)
  resumes the server's most recently updated non-archived
  session, `--auto` is the ask-only `--yes`, `--format
  json|default` maps to `--json`/plain; `--file`, `--share`,
  `--fork`, `--variant` and the shell runner's
  `--cwd`/`--timeout` refuse by name in attach mode.
  Share links were not expanded (hosted share still passed
  on). See `docs/SERVE.md`.

## Closed in round 371

- **Code-defined custom tools, trust-gated — the next missing build (OpenCode custom tools)** (row 18 Missing → Partial; counts **16 present / 26 partial / 2 missing**): OpenCode's public custom-tools documentation (page text read 2026-12-19; no live-browser claim) defines tools as TypeScript/JavaScript files in `.opencode/tools/` (project) or `~/.config/opencode/tools/` (global), filename = tool name, Zod argument schemas, `execute(args, context)` returning text, and a custom name colliding with a built-in takes precedence. This app has no JS runtime and will not evaluate checkout code in-process, so the deviation is stated everywhere it matters: a `.ts`/`.js` definition is recognised and named unsupported, never executed or silently ignored, and the supported definition is a declarative JSON manifest (`<name>.json`, filename = tool name) naming an executable/script argv in any language (`docs/CUSTOM-TOOLS.md`, `examples/tools/`). Discovery is trusted-first (user `<config_dir>/tools/`, global OpenCode `tools/`+`tool/`, then project `.boc/tools/`, `.opencode/tools/`+`tool/`) so a checkout cannot shadow the user's own tool, and a name colliding with a built-in or the `mcp__` namespace is refused instead of replacing it. Project tools are code from the checkout and stay **disabled by default**, listed with the reason, until the explicit opt-in (Settings → Project context toggle, `enable_project_tools` in config.json via `boc config set`, `boc chat --enable-project-tools` for one turn, or `BOC_ENABLE_PROJECT_TOOLS=1`; `--no-custom-tools` registers none, trusted included) — the project-hooks trust model, applied to tools. Execution is argv-fixed with no shell and no interpolation (placeholder-shaped argv refuses at load): model arguments are validated against the declared schema subset (types, required/default, enum, numeric bounds, string length/pattern, array items, nested object properties with additional properties refused; unknown/missing/mistyped refuse by name, values never echoed) and delivered as one JSON object on stdin with context (tool, directory, source); cwd is confined to the project root, the environment is scrubbed to a minimal base plus explicitly declared variable names (no secret inherited by default, no HOME, and a project tool may not declare a secret-shaped name at all), relative programs are confined and symlinks refused, timeout (default 30s, max 120s) and stdout caps kill the child, and non-zero/timeout/oversize/non-UTF-8 output is a tool error, never a guessed success. Enabled tools register in the CLI and desktop turn registries before the tool filter and config/agent disable removal, so `--tools`/`--exclude-tools`, config/agent `tools` disables, `policies` hard-denies, permission overlays and the gate (ask by default) all apply by name; they are never read-only, so Plan mode never offers them and subagent children do not inherit them. `boc tools list|show|check [--json] [--enable-project-tools]` inspects without executing (`check` validates manifest/schema/program/cwd, spawns nothing, exit 1 on a problem); desktop Settings lists enabled/disabled tools with command, caps and env names, DEMO stages a mock trusted + disabled project tool, labelled, toggle simulated. Honest limits: no TS/JS definitions, multi-tool files or npm dependencies; no session/message/agent/abort context; the sandbox is process-level (cwd/env/caps/gate), not an OS sandbox — enabled code runs with the user's rights, which is why project tools are opt-in and every call asks by default; a tool that daemonises grandchildren can outlive its timeout (direct child killed); no Plan/subagent execution. Share links were not expanded this round (Nibal passed on hosted share for now; round 370 local-first stands). Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, base `https://api.experientiallabs.ai/v1`, context 655360, output 128000, low/high/max only, `parallel_tool_calls` still never sent, its own key never bundled or printed — a custom tool is local code, it reshapes no request field). Help and shell completions carry the new command and flags. Screenshot `docs/screenshots/custom-tools.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; project tool DISABLED with the opt-in reason, trusted user tool enabled, TypeScript definition named unsupported, `bash` collision refused, `check` ok with the script's marker file asserted absent, opt-in `show` with schema). Baseline verified first and matched round 370 exactly (Cargo 1007: 1002 unit, 135 CLI + 867 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1812/1812; DEMO check-ui 3564 executed checks; docs-site clean at 11 pages; parity 16/25/3; 366 screenshots valid and mirrored). Validation: Cargo 1015 passed (1010 unit: 136 CLI + 874 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1816/1816, DEMO check-ui 3571 executed checks, docs site 12 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 367 screenshots valid and mirrored. Transients: the screenshot fixture first caught named `boc tools check` failing on unrelated skipped definitions (named check now judges that tool, skipped definitions still reported), and one `json!` recursion-limit overflow in the import payload (field inserted after the macro); both fixed then clean. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, uploaded, or run on Nibal's PC. Next missing build: full TUI (row 36), then serve/web/IDE (row 38, hardest; server/auth surface is Nibal's decision).

## Closed in round 370

- **Local-first share links — the smallest missing build, end to end (OpenCode `share`)** (row 15 Missing → Partial; counts **16 present / 25 partial / 3 missing**): Nibal reordered the work on 2026-12-19 — build the four missing rows smallest first, hardest last (share links, then code-defined custom tools, then full TUI, then serve/web/IDE) — and OpenCode's public share documentation (page text read 2026-12-19; no live-browser claim) describes a hosted public URL synced to its servers, `share` modes manual (default)/auto/disabled, `/share` and `/unshare`. There is no Better OpenCode server, account or publishing approval, so the hosted half is not faked: a share here is a self-contained redacted bundle (`better-opencode-share` v1, SHA-256 checksummed) handed over as a `boc-share:v1:` link containing the whole transcript or as a bundle file (`boc share create <id> [--out <path>] [--force] [--json]`, alias `boc sessions share <id>`; stdout is the link alone, the report goes to stderr; too large for a pasteable link — 256k chars — refuses before registering and names `--out`, bundle cap 16 MiB). Redaction is the default, not an option: system messages, reasoning, image data, the stored summary, pin/archive state, parent/agent labels and the project/worktree binding never enter the bundle, and known secret shapes (private-key blocks, bearer/provider tokens, JWTs, URL credentials, `key = value` assignments, secret-named tool-argument keys) plus home/project paths are replaced with counts reported — ordinary prose like `password: required` survives. `boc share open <link|file|->` renders Markdown storing nothing (and creates no library), `boc share import` stores a fresh unbound session (`--directory` binds, `--skip-duplicates` skips), both strictly validating format/version/checksum and refusing hosted claims or smuggled system/reasoning/image/binding payloads, then re-redacting so a hand-crafted bundle cannot propagate a known secret shape. Creation registers the share locally (`session_shares`), so `boc share list` and `boc share unshare <share-id|session-id>` are real: unsharing revokes in this library and this app then refuses to open/import that share — handed-out copies cannot be recalled because there is no hosted copy to delete, and every surface says so. Config `share` merges like OpenCode's modes with tighten-only project layers: `disabled` anywhere refuses creation and a project `disabled` sticks over user/global (team enforcement), project `auto` warns and is ignored, `auto` from trusted/user config is recognised and reported but never applied (auto means hosted sync; inventing local files would be a fake), junk warns by key with the value never echoed; `boc config get/set share`, config inspection, merged-config summary and `boc debug config` all carry it. Desktop: `/share` mints through core and copies the link, `/share status` reports mode/shares mid-turn, `/unshare` revokes, palette entries included; DEMO and an older shell without the commands refuse rather than sharing unredacted (shell commands written, still uncompiled on this VM). Honest limits: no hosted/public URL, no sync as the conversation grows (a share is a snapshot), no auto-share, unshare cannot recall copies, images/reasoning/summary do not travel, redaction is known-shape only (a secret in an unrecognised shape, or sensitive prose, still travels — read before handing out), and `chat --share` is not built yet. Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, base `https://api.experientiallabs.ai/v1`, context 655360, output 128000, low/high/max only, `parallel_tool_calls` still never sent, its own key never bundled or printed — sharing contacts no provider). Help and shell completions carry the new command. Screenshot `docs/screenshots/share.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; create/open/list/unshare, fixture secrets asserted absent from the decoded bundle and every shown line, revoked open refuses; the screenshot script caught a real bug — a tool argument's project path survived as `~/<project>` because the home-path collapse ran before the exact-path pass — fixed with a regression assertion, and re-redaction no longer double-counts `[redacted]`). Baseline verified first and matched round 369 exactly (Cargo 1000: 995 unit, 134 CLI + 861 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1804/1804; DEMO check-ui 3548 executed checks; docs-site clean at 11 pages; parity 16/24/4; 365 screenshots valid and mirrored). Validation: Cargo 1007 passed (1002 unit: 135 CLI + 867 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1812/1812, DEMO check-ui 3564 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 366 screenshots valid and mirrored. Transients: one clippy `single_match` in the new parser and one DEMO scene toast-order failure (final toast was the unshare-wait, not status), both fixed then clean; stale `boc-*` temp profiles cleared. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, uploaded, or run on Nibal's PC. Next smallest missing build: code-defined custom tools (row 18), then full TUI (row 36), then serve/web/IDE (row 38).

## Closed in round 369

- **`boc chat --file <path>` / `-f <path>` — attach files to the turn (OpenCode `run --file`)** (row 37 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's public CLI documentation (page text read 2026-12-19; no live-browser claim) lists `run --file`/`-f` as file(s) to attach to the message; here only `--image` attached anything from the command line, and text context needed an `@path` mention typed inside the prompt. Now `--file`/`-f` (repeatable, max 16, `--file=<path>`/`-f=<path>` too, flag order preserved, prompt words after the model stay verbatim) loads each named file before any worktree, storage or contact, against the root the turn will use (a continued session's binding, else `--cwd`/process folder; a `--worktree` turn attaches from the main checkout it was named in): text joins the model-facing prompt — and a mentioned subagent child's prompt — under the same caps as `@path` mentions (32k chars per file, 128k total, truncation named in the outcome and the section, contents fenced and labelled data-not-instructions), while a file whose content is PNG/JPEG/GIF/WebP attaches as an image under the same configured limits `--image` gets, whatever its name. The stored prompt stays as typed; stderr, the only-when-asked dry-run `files` report (text + JSON, expanded bytes include the section) and the `--json` session line name paths/kinds/statuses/sizes only, never content, and an unset flag leaves every preview and line byte-identical. Honest limits: attachments are confined to the turn root like `@path` mentions (absolute paths outside it and symlink escapes refuse — `external_directory` loosening stays parked, so a file elsewhere still needs `--image` for pictures or a copy into the project for text); unlike a mention, which reports and carries on, an explicitly named file that is missing, a directory, non-regular, over 16 MiB, binary/non-UTF-8 (PDFs included — no PDF pass-through) or a duplicate of an earlier attachment refuses the whole turn by path before anything is stored or contacted, and `--file -` refuses (stdin is the prompt's); text attachments are not stored in the session (the typed prompt is, images are), so a later continue does not re-attach them; it is CLI-only (the desktop composer already attaches via `@path` and images); and Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, base `https://api.experientiallabs.ai/v1`, context 655360, output 128000, low/high/max only, `parallel_tool_calls` still never sent, its own key never bundled or printed — an attached file is prompt content, it reshapes no request field). Help and shell completions carry the flag. Screenshot `docs/screenshots/chat-file.png` is real CLI dry-run output against a throwaway fixture (assertions first, inspected in the approved near-black theme; text + image-content attachments named by kind/size with content never echoed, JSON `files` report, missing/directory/binary/escape/duplicate refusals, Experiential Labs at its exact free identity, no sessions.db created). Baseline verified first and matched round 368 exactly (Cargo 998: 993 unit, 133 CLI + 860 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1804/1804; DEMO check-ui 3548 executed checks; docs-site clean at 11 pages; parity 16/24/4; 364 screenshots valid and mirrored). Validation: Cargo 1000 passed (995 unit: 134 CLI + 861 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1804/1804, DEMO check-ui 3548 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 365 screenshots valid and mirrored. Transients: the first post-change DEMO run died mid-check when /tmp filled with stale boc-* browser profiles (3134 checks ok, no FAIL) — cleared only those stale boc-* dirs and the rerun passed all 3548; a service restart during a further rerun wiped /tmp, and the final rerun passed clean. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 368

- **`boc chat --variant <name>` — select a model variant directly on the turn (OpenCode `run --variant`)** (rows 9/37 improve; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's public CLI documentation (page text read 2026-12-19; no live-browser claim) lists `run --variant` as the model variant (provider-specific reasoning effort); here a declared variant could only be selected indirectly through an agent's or a slash command's `variant`/`model#variant`, so a one-off turn could not pick the variant its trusted config already declared. Now `boc chat --variant <name>` (also `--variant=<name>`; names normalize trimmed/lowercased like agent/command variants, junk and duplicates refuse with the value never echoed, prompt words after the model stay verbatim) selects a reasoning level (`minimal|low|medium|high|max`, applied as `reasoning_effort`) or a variant declared for the final provider/model in trusted/user config (its allowlisted sampling overlay plus body/headers/cache/encoding/service-tier identity, values never shown) after the agent and command layers, so the explicit flag is the selection and replaces their variant identity, while explicit sampling flags still win field-by-field and applied fields report source `variant` in the dry-run sampling line, the stderr note and the only-when-asked dry-run JSON `flag_variant` report (an unset preview is byte-identical). Honest limits: unlike an agent/command variant (config authored elsewhere, reported not applied when undeclared), a name typed on this command line that is neither a reasoning level nor declared enabled for the final provider/model refuses before anything is stored or contacted — catalog reasoning options are still not applied and no definition is invented from a name; it is CLI-only (the desktop Reasoning picker already covers levels, declared-variant picking there is not built); and Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, base `https://api.experientiallabs.ai/v1`, context 655360, output 128000, low/high/max only — `minimal`/`medium` refuse in the preset guard naming `--variant` as the fix, a named declared overlay refuses rather than reshaping that route, `parallel_tool_calls` is still never sent, and its own key is never bundled or printed). Help and shell completions carry the flag. Screenshot `docs/screenshots/chat-variant.png` is real CLI dry-run output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the declared `fast` variant applies temperature/reasoning/body/headers by name only, an explicit `--temperature` wins its field, unknown/disabled/Experiential/junk refusals shown, no sessions.db created). Baseline verified first and matched round 367 exactly (Cargo 996: 991 unit, 132 CLI + 859 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1801/1801; DEMO check-ui 3548 executed checks; docs-site clean at 11 pages; parity 16/24/4; 363 screenshots valid and mirrored). Validation: Cargo 998 passed (993 unit: 133 CLI + 860 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1804/1804, DEMO check-ui 3548 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 364 screenshots valid and mirrored. Transients: the new CLI test first named a completions helper that does not exist and one test `ChatArgs` initializer lacked the new field, and one UI contract needle was split by `cargo fmt` line-wrapping (all fixed, then clean); no validation failures remained. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 367

- **`boc debug config [project-folder]` + `boc debug agent <name>` / `boc debug agents` — resolved configuration and loaded agents (OpenCode `debug config`/`debug agent`)** (row 44 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's public CLI documentation (page text read 2026-12-19; no live-browser claim) shows `debug config` printing the resolved configuration and `debug agent build` showing a loaded agent's configuration (newer builds list them all as `debug agents`), without starting a server; here both forms refused pointing at `boc config show` / `boc agents list`, and `boc config show` alone never showed the merged OpenCode layers a turn would actually run under. Now `boc debug config [project-folder] [--json|--format json|default]` prints that resolved view for the folder (default: current directory; a missing/non-directory folder refuses with the value not shown): native `config.json` inspection state plus the labels-only merged summary — default model/agent with their sources, providers and MCP servers with source/enabled/model counts and header/body field *names*, permission layers with sources/rule counts/trust, instruction/skill layers, the effective settings blocks, unknown keys with did-you-mean, and every merged/native warning; `--json` carries `native` (the same redacted inspection `boc config show` reports) plus `merged_config`. An unparseable native config reports `merged_config: null` with the inspection errors and exits 1 instead of guessing defaults. `boc debug agent <name>` and `boc debug agents` reuse the tested `boc agents show`/`list` surfaces verbatim (same text/JSON), so the loaded-agent view cannot drift from them. Honest limits: secret values are never shown (literal keys by presence only, provider/MCP header and body fields by name only, permission patterns never — a project provider entry stays ignored and warned, exactly as in a turn); `debug agent --tool/--params` manual tool execution is not built and refuses by name with nothing executed; `heap-dump` still refuses (no server), and `info`/`skill`/`scrap`/`file`/`rg`/`lsp`/`snapshot`/`startup` refuse by name with their real route here. Duplicate/conflicting `--json`/`--format`, extra positionals and unknown flags refuse with junk values never echoed; it is CLI-only and read-only (creates, moves, opens and contacts nothing). Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only, no `parallel_tool_calls`, own key never bundled or printed). Screenshot `docs/screenshots/debug-config.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture config holds a literal key and the project tries to add its own provider — neither secret nor project provider appears, the project permission layer is tighten-only, `debug agent reviewer` shows the loaded agent, `--tool`/heap-dump/missing-folder refusals shown, no sessions.db created), and `docs/screenshots/debug-paths.png` was regenerated for the new `debug skill` refusal route. Baseline verified first and matched round 366 exactly (Cargo 994: 989 unit, 130 CLI + 859 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1798/1798; DEMO check-ui 3548 executed checks; docs-site clean at 11 pages; parity 16/24/4; 362 screenshots valid and mirrored). Validation: Cargo 996 passed (991 unit: 132 CLI + 859 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1801/1801, DEMO check-ui 3548 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 363 screenshots valid and mirrored. Transients: `cargo fmt --check` first flagged only the new code's wrapping (formatted, then clean); one completions spec test caught an apostrophe in a completion description and one UI contract needle needed the new indentation (both fixed, then clean); no validation failures remained. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 365

- **`boc models --verbose` — per-model pricing/capability metadata in the text listing, and `--refresh` refused honestly (OpenCode `models --verbose/--refresh`)** (row 7 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's public CLI documentation (page text read 2026-12-19; no live-browser claim) lists `models [provider]` with `--verbose` (more verbose model output, includes metadata like costs) and `--refresh` (refresh the models cache from models.dev); here `--verbose` was an unknown flag and the text listing showed limits but no per-model pricing or capabilities (only `--json` carried them), so checking what a configured model costs meant reading JSON or the provider-level metadata label. Now `boc models [provider-id] [--free] [--verbose]` adds one indented `verbose:` line under each model with the published/configured cost (in/out/cache-read/cache-write per million, plus context-tier bands) and capabilities (tools/temperature/input/output modalities) in the same label style as the configured-metadata line; unknown pricing is named `cost unknown (not guessed)` and undeclared capabilities `capabilities unknown` — nothing is invented, and `cost.multipliers` still warns as not applied. `--json --verbose` gains `verbose: true` only when the flag is set, so an unflagged report is byte-identical to before and the plain text listing is unchanged. Honest limits: `--refresh` refuses by name instead of pretending — there is no on-disk models cache here to refresh and `boc models` downloads/caches nothing on its own; `--catalog` remains the explicit read-only Models.dev browse (nothing installed), and `--verbose` with `--catalog` refuses because the catalog already shows published pricing/limits. Duplicate and `--verbose=<value>`/`--refresh=<value>` refuse with junk never echoed. It is CLI-only (the desktop picker already shows its own metadata); `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields) and other-API compatibility fields still warn by name as not applied, warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame. Help and shell completions carry `--verbose`; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only, no `parallel_tool_calls`, own key never bundled or printed — its verbose line reads `cost in $0/M, out $0/M`). Screenshot `docs/screenshots/models-verbose.png` is real CLI output against a throwaway fixture config (assertions first, inspected in the approved near-black theme; plain listing has no verbose line, the priced model shows cost/cache/tier/capabilities, the unpriced model names cost and capabilities unknown, Experiential Labs shows $0 at exact limits, JSON carries `verbose` only when asked, and refresh/catalog/duplicate/junk refusals never echo junk; nothing contacted). Baseline verified first and matched round 364 exactly (Cargo 990: 985 unit, 127 CLI + 858 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1795/1795; DEMO check-ui 3548 executed checks; docs-site clean at 11 pages; parity 16/24/4; 360 screenshots valid and mirrored). Validation: Cargo 991 passed (986 unit: 128 CLI + 858 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1795/1795, DEMO check-ui 3548 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 361 screenshots valid and mirrored. Transients: the first UI-test invocation used a bare directory path Node would not load (invocation error, not a suite failure; the glob form passed at the exact baseline), `cargo fmt --check` first flagged only the new code's wrapping (formatted, then clean), and the final DEMO run first failed partway with /tmp at 78% from stale own `boc-check-*` Chrome profiles — cleared only those stale own temp dirs and re-ran to the exact 3548. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 363

- **`boc sessions import --directory <dir>` — import into a specific directory (OpenCode `session import --directory`)** (row 14 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's public CLI documentation (page text read 2026-12-19; no live-browser claim) shows `opencode session import session.json --directory ~/code/project` to import into a specific directory; here import only dropped the export's binding or kept it verbatim with `--keep-project`, so a session exported on another machine — or from a worktree that no longer exists — could not land bound to the folder it now belongs to, and continuing it rooted tools at the caller's folder instead. Now `--directory <dir>` (or `--directory=<dir>`, either side of the file) binds the imported session to that folder: core takes an explicit `ImportBinding` (drop / keep / directory) through `import_session_with_binding[_options]`, so the directory form stores a plain project binding and any worktree repo/branch in the export never carries over, while the export's own binding is reported replaced (and dropped only when it named a different folder — binding to the same folder drops nothing but still sheds the worktree). The folder is resolved before the export file is even read: a leading `~/` expands against HOME (the documented example), a relative path resolves against the process folder, and the result is canonicalised so the stored binding names the real folder (symlinks, `.`/`..` resolved, the `chat --cwd` rule); a missing path or a file is refused by name and the directory is never created, and `~user` is refused rather than guessed. It contradicts `--keep-project` (keep the export's folder or name the new one, not both); duplicate, missing-value and flag-as-value forms refuse by name with junk values un-echoed, and a literal `--directory` file after `--` stays a file. Text output names `project: <dir> (--directory)` plus the replaced binding; `--json` gains a canonical `directory` field only when the flag is set, so plain and `--keep-project` imports are byte-identical to before. Honest limits: `--skip-duplicates` still compares title/messages/tasks/summary, never the folder, so it can skip an import whose directory would have differed — that is now said plainly (`--directory was not applied`, JSON `directory_applied: false`) and nothing is stored; whole-library `restore` has no `--directory` (OpenCode documents it on single import only, and rebinding a whole library to one folder is a different decision); import from a URL stays missing (server downloads/share links are parked, rows 15/38); and it is CLI-only, the desktop app picks the folder in its own UI. Help and shell completions carry the flag; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only, no `parallel_tool_calls`, own key never bundled or printed). Screenshot `docs/screenshots/import-directory.png` is real CLI output against throwaway fixture libraries (assertions first, inspected in the approved near-black theme; a worktree-bound export imports bound to `~/code/project` with the replaced binding named and no worktree stored, the relative `--directory=code/project --json` form reports the canonical directory, a plain import stays unbound with no `directory` field, `--skip-duplicates` reports the directory not applied storing nothing, and missing-folder/file/contradiction/duplicate refusals store nothing and create nothing). Baseline verified first and matched round 362 exactly (Cargo 986: 981 unit, 124 CLI + 857 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1790/1790; DEMO check-ui 3548 executed checks; docs-site clean at 11 pages; parity 16/24/4; 358 screenshots valid and mirrored). Validation: Cargo 989 passed (984 unit: 126 CLI + 858 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1793/1793, DEMO check-ui 3548 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 359 screenshots valid and mirrored. Transients: the screenshot script's first run asserted the session list as a bare array instead of the `{count, sessions}` object and failed before rendering, fixed in the script; and the first real fixture run showed multi-space gaps in two refusal messages from string continuations, fixed before the screenshot was taken. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 362

- **`boc chat --archived` — create the session already archived (OpenCode `run --archived`)** (rows 14/37 improve; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's public CLI documentation (page text read 2026-12-19; no live-browser claim) says `run --archived` creates the session archived so scripted or CI runs stay out of session lists and the inbox, while the session still exists and can be opened by ID; here every headless run landed in the active list, so automation polluted exactly the list a person scans, and archiving afterwards was a second command racing the turn. Now `--archived` creates a fresh, `--worktree` or `--fork` session already archived: core stamps `archived_at` at the creation moment in the same insert/transaction (`create_archived` / `create_worktree_session_archived` / `fork_with_archived`), so it is never briefly active and a failed or killed turn still leaves it archived, stored and searchable (`boc sessions --archived`, search flags it) with its transcript, todos and usage intact. A fork's source keeps its own state, and the fork line no longer claims an archived source's branch starts active when it was created archived. It contradicts `--session`/`--continue` (an existing session's organisation is never a turn side effect — `boc sessions archive <id>` is the explicit verb) and `--no-save` (nothing stored to archive); duplicate and `--archived=<value>` refuse by name with the value never echoed, and in the prompt it is a word. Honest limits: continuing it afterwards needs the explicit `boc sessions unarchive <id>` first — our archived sessions refuse `--session` and are skipped by `--continue`, unlike OpenCode's open-by-ID — and it is CLI-only, the desktop app archives from its sidebar; `--share`/`--attach` stay missing (rows 15/38), so row 37 stays Partial. `--dry-run` previews it (`session.archived: true`, named in the text preview, nothing created or contacted) and the `--json` session/result lines plus the stderr saved line name the archived state and the unarchive route — only when the flag is set, so unset preview/JSON/stderr output is byte-identical and a plain turn stays active with no `archived` field. Help and shell completions carry the flag; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only, no `parallel_tool_calls`, own key never bundled or printed). Screenshot `docs/screenshots/chat-archived.png` is real CLI output against a throwaway fixture with a local mock endpoint (assertions first, inspected in the approved near-black theme; preview names archived with 0 requests and no `sessions.db`, the real turn stores `archived_at_ms == created_at_ms` and lists/searches as archived, `--continue` skips it and `--session` refuses it until unarchived and then it continues, the archived fork leaves its source archived, a plain turn stays active, and duplicate/value/session/continue/no-save refuse with zero requests, nothing stored and the junk value un-echoed). Baseline verified first and matched round 361 exactly (Cargo 983: 978 unit, 122 CLI + 856 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1790/1790; DEMO check-ui 3548 executed checks; docs-site clean at 11 pages; parity 16/24/4; 357 screenshots valid and mirrored). Validation: Cargo 986 passed (981 unit: 124 CLI + 857 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1790/1790, DEMO check-ui 3548 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 358 screenshots valid and mirrored. Transients: the first baseline Cargo run failed one `air` formatter test under parallel load (`air_wrong_tool_is_skipped_and_r_formatter_runs` picked the cached `air` verdict); it passed alone and the full suite then passed at the exact baseline, so it is reported as a flake, not hidden; the screenshot script's first assertions used the wrong refusal wording (`no session` for `no active session`) and an unguarded `in` check on a string event payload, both fixed in the script; and the first real fixture run caught a fork stderr line still claiming `fork starts active` beside `--archived`, fixed to name the archived branch before the screenshot was taken. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 361

- **Desktop `/export --sanitize` — core redaction through the native save dialog, never an unsanitized fallback** (row 14 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's `session export <id> --sanitize` redacts sensitive transcript and file data when exporting (public CLI documentation and search results read as page text; no live-browser claim), and round 359 built that for `boc sessions export --sanitize`, but the desktop `/export` had no redaction toggle, so sharing a session safely from the app meant dropping to the terminal. Now `/export [--sanitize] [markdown|json] [--sanitize]` (bare `--sanitize` is sanitized Markdown; palette entries Export session sanitized (Markdown/JSON) too) passes `sanitize: true` to the shell's `export_session`, which runs core's exact `export_from_store_with_options` — the same code the CLI runs, no JS reimplementation: title, project/worktree paths and branch, parent/agent labels, message/reasoning/tool-result text, tool arguments, image data/names, task contents and summary text are redacted keeping structure only (roles, tool names, ids, timestamps, counts, char lengths), sanitized JSON is marked `"sanitized": true` so import refuses it, the dialog is titled Export sanitized session, the suggested file name is built from the redacted title with a `-sanitized` marker, and the result/toast report `sanitized` with the redacted title — the stored title is never echoed back for a redaction export, and a stored summary is named as redacted with the rest. A duplicate `--sanitize` refuses by name, `status`/`report` never combine with it, and junk still refuses unrepeated exporting nothing; sanitized forms wait mid-turn like the other export forms, and `/export status` states the sanitize route for the route it reports. Honest limits: sanitized export is native-only — DEMO (mock transcript, labelled) and an older shell without `export_session` cannot run core, so a sanitized request there refuses and downloads nothing rather than falling back to an unsanitized file, naming the native dialog / `boc sessions export --sanitize` route; unsanitized `/export` is unchanged (same invoke shape, same fallback download, same restorable JSON). Screenshot `docs/screenshots/export-sanitize-desktop.png` is the DEMO-labelled scene through the real handler (either-side parsing, duplicate refusal, DEMO refusal toast downloading nothing, composer holding `/export json --sanitize`; inspected in the approved near-black theme), and `docs/screenshots/export-status.png` was regenerated for the status sanitize note. Baseline verified first and matched round 360 exactly (Cargo 983: 978 unit, 122 CLI + 856 core, + 5 E2E, 3 ignored LSP + 1 doc, with one transient core failure on a repeat run that passed on the runs before and after; UI 1784/1784; DEMO check-ui 3533 executed checks; docs-site clean at 11 pages; parity 16/24/4; 356 screenshots valid and mirrored). Validation: Cargo 983 passed (978 unit: 122 CLI + 856 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1790/1790, DEMO check-ui 3548 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 357 screenshots valid and mirrored. Transients: the first DEMO run after the status wording change failed 3 export-status scene checks on the scene's own outdated mid-turn assertion, corrected and rerun; the baseline Cargo repeat-run failure above did not recur. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 360

- **`boc mcp debug <id>` — offline OAuth/connection diagnostics for one installed MCP server, verdict plus next steps** (row 44 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's `mcp debug <name>` debugs OAuth connection issues for an MCP server (public CLI documentation, page text read 2026-12-19), but here there was no debug command — working out why a server would not connect meant combining `boc mcp installed`, `boc mcp auth list` and guesswork. Now `boc mcp debug [--json] <id>` (`crates/core/src/mcp.rs` `mcp_debug_report`, `crates/cli/src/main.rs`; help and completions updated) reports one installed (user + trusted-merged, policy-filtered) server's transport, enabled state, source/catalog/trusted origin, redacted target, env/header names, OAuth capability/`oauth: false`, stored sign-in presence, Authorization-header credential, OAuth registration presence (callback port only), timeouts, protocol/codemode/pool/cwd presence, the structural problem and unapplied-field notes, a verdict (`problem` / `disabled` / `needs_sign_in` / `sign_in_unknown` / `ready_to_check`, in that precedence) and the next steps that state implies. It is the offline half, stated plainly: nothing is contacted or spawned, no OAuth flow is started, sign-in is presence only (an unreadable keyring is `sign_in_unknown`, never absent), and env/header/arg values, redirect paths, metadata URLs and secrets are never shown. Exit is 1 only on a problem entry, so scripts can gate on a broken entry while disabled/needs-sign-in stay reportable; an unknown id refuses naming the installed ids, a case-variant refuses naming the installed spelling, and misplaced edit/probe flags (`--yes`/`--dry-run`/`--all`/`--timeout`) refuse by name. Honest limits: this does not probe OAuth discovery or connectivity — `boc mcp check <id>` remains the explicit probe, named as a next step only when the entry is structurally ready — terminal sign-in still refuses naming the desktop browser flow, and there is no desktop/DEMO surface. `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/mcp-debug.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; OAuth server verdict sign_in_unknown on this VM, oauth:false server ready via its Authorization header, problem entry exit 1, fixture header value asserted absent; nothing contacted or spawned). Baseline verified first and matched round 359 exactly (Cargo 981: 976 unit, 121 CLI + 855 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1781/1781; DEMO check-ui 3533 executed checks; docs-site clean at 11 pages; parity 16/24/4; 355 screenshots valid and mirrored). Validation: Cargo 983 passed (978 unit: 122 CLI + 856 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1784/1784, DEMO check-ui 3533 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 356 screenshots valid and mirrored. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 359

- **`boc sessions export --sanitize` — redacted session export, structure only, import refuses it** (row 14 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's `session export <id> --sanitize` redacts sensitive transcript and file data when exporting (public CLI documentation, page text read 2026-12-19), but here every export carried the full transcript — sharing a session shape for a bug report meant sharing prompts, tool arguments and file contents, or hand-redacting. Now `boc sessions export <id> [--format markdown|json] [--sanitize] [--out <path>] [--force] [--json]` (`crates/core/src/export.rs` `export_from_store_with_options`/`sanitize_export_parts`, `crates/cli/src/main.rs`; help and completions updated) redacts the title, project/worktree paths and branch, parent/agent labels, message/reasoning/tool-result text, tool arguments (`{"redacted": true}`), image data and names (counted as omitted), task contents and the stored summary text, keeping only structure: session/message/tool-call ids, timestamps, roles, tool names, message/task counts, char lengths, todo status/priority and the summary model. Markdown is headed `[redacted title]` with a `Sanitized: yes` line; JSON carries `"sanitized": true`, the `--json` report names `sanitized` and `images_included: false`, and the plain report title is the redacted one, so the CLI never echoes what the file hid. `boc sessions import` refuses a sanitized export (a forged non-boolean marker refuses too) instead of restoring a hollow session, and backups are never sanitized. Unsanitized exports are unchanged in shape (no marker field, still importable). Honest limits: ids, timestamps, tool names, char lengths and the summary model still travel — this is transcript/file redaction, not anonymisation; there is no desktop/`/export` sanitize toggle yet and no singular `session`/top-level `export` alias (the `boc sessions export` spelling is the surface); `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/export-sanitize.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; fixture title/path/prompt/answer/tool argument/output/task/summary asserted absent from the sanitized Markdown, JSON and report, import refusal shown; nothing contacted or stored). Baseline verified first and matched round 358 exactly (Cargo 979: 974 unit, 120 CLI + 854 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1778/1778; DEMO check-ui 3533 executed checks; docs-site clean at 11 pages; parity 16/24/4; 354 screenshots valid and mirrored). Validation: Cargo 981 passed (976 unit: 121 CLI + 855 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1781/1781, DEMO check-ui 3533 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 355 screenshots valid and mirrored. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 358

- **`boc mcp auth list|ls` + `boc mcp logout <id>` — OAuth-capable MCP servers and sign-in presence, logout clears only the OS keyring** (row 44 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's `mcp auth list` lists OAuth-capable servers and their authentication status and `mcp logout [name]` removes OAuth credentials (public CLI documentation, page text read 2026-12-18), but here the only sign-in surface was the desktop connect flow plus `boc mcp remove --forget-sign-in` — no way to see which installed servers hold a stored sign-in, or to clear one without uninstalling the entry. Now `boc mcp auth list|ls [--all] [--json]` (`crates/core/src/mcp.rs` `mcp_auth_statuses`, `crates/cli/src/main.rs`) lists installed (user + trusted-merged, policy-filtered) OAuth-capable servers — declared `auth: "oauth"`/`oauth: {...}` and not `oauth: false` — with sign-in presence only (`signed_in`/`not_signed_in`/`unknown`; token values are never read into a report, an unreadable keyring is unknown, never absent, nothing is contacted or spawned), and `--all` also lists non-OAuth servers named as such (OAuth off / no OAuth sign-in, Authorization header named by presence). `boc mcp logout [--json] [--dry-run] [--yes] <id>` previews by default and `--yes` deletes only the OS-keyring sign-in (tokens + server-issued client secret); the entry stays, a configured Authorization header is named as still authenticating, a removed server's kept sign-in can still be cleared by exact id, and a case-variant id refuses naming the installed spelling (keyring accounts are case-sensitive). `boc mcp ls` is now the catalog alias OpenCode documents. Honest limits: signing in from the terminal is not built — `boc mcp auth` / `boc mcp auth <name>` refuse naming the desktop browser flow — and `mcp debug` (OAuth discovery/connectivity probe) is not built; `boc mcp check` remains the connectivity probe. No desktop/DEMO surface; this is a terminal command. Screenshot `docs/screenshots/mcp-auth.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; header value asserted absent, logout previewed only, nothing contacted or deleted).

## Closed in round 357

- **`boc agents create` — OpenCode `agent create` non-interactive form, omitted permissions denied in the generated file** (rows 2/44 improve; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's `agent create` guides through creating an agent and, passing all of `--path`, `--description`, `--mode` and `--permissions`, runs non-interactively, with anything not allowed denied in the generated frontmatter (public CLI documentation, page text read 2026-12-18), but here there was no create command at all — a custom agent meant hand-writing the Markdown file and its permission map. Now `boc agents create <name> --path <config-dir> --description <text> --mode all|primary|subagent --permissions <csv|all|none> [--model provider/model|-m] [--prompt <text>] [--dry-run] [--json]` (`crates/core/src/agents.rs` `create_agent_file`, `crates/cli/src/main.rs`; `boc agent` is an alias, OpenCode's spelling) writes `<config-dir>/agents/<name>.md` (nested slash names included, `--path` is the config directory whose `agents/` receives the file, as documented; a leading `~/` expands). `--permissions` (alias `--tools`, the two must agree) takes the documented names `bash, read, edit, glob, grep, webfetch, task, todowrite, websearch, lsp, skill`, `all`, or `none`/empty; the generated frontmatter names every gate this app checks, allowed only where a documented permission covers it and denied otherwise — MCP tools (`mcp__*`), question, memory and git included — plus a `tools:` map removing the denied registry tools (`false` entries only, so creation cannot re-enable a globally disabled tool). The expansions are named in the output: `edit` also covers the `write` gate, `lsp` also covers diagnostics, and `glob`/`grep` are one search family here (rounds 344/345 aliasing), so allowing either allows search, glob and grep. The rendered file is parsed back before anything is written and must load with no warnings and exactly the requested description/mode/model/permissions, or nothing is created; description/model are quoted so colons and quotes survive. Create-new only: an existing file, a case-variant sibling or a built-in name (`build`/`plan`/`task`/… — overriding a built-in stays a hand-edited file) refuses and is never overwritten, a symlinked directory under `agents/` is never followed, `--dry-run` creates nothing (not even directories), and a same-name agent already loading from elsewhere is named as a precedence warning. Argument values are never echoed in refusals (unknown permission/mode/model/description name the field, not the value), and the report carries names/counts only. Honest limits: the interactive wizard is not built — a missing flag refuses naming what is missing instead of prompting — and no model is contacted to generate a prompt or an identifier: the name is explicit, and without `--prompt` the body deterministically restates the description and the permission posture. There is no desktop/DEMO surface; this is a terminal command. `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/agent-create.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; dry-run writes nothing, create writes `.opencode/agents/reviewer.md` with read+grep allowed, `boc agents show` reads it back with omitted tools denied, and a second create refuses). Baseline verified first and matched round 356 exactly (Cargo 972: 967 unit, 118 CLI + 849 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1775/1775; DEMO check-ui 3533 executed checks; docs-site clean at 11 pages; parity 16/24/4; 352 screenshots valid and mirrored). Validation: Cargo 977 passed (972 unit: 119 CLI + 853 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1775/1775, DEMO check-ui 3533 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 353 screenshots valid and mirrored. Transients: the first generated file named `lsp_diagnostics` beside `lsp`, which the parser expands to both, so the round-trip check refused it as a duplicate — the generator now names `lsp` once (the check doing its job, nothing written); one help test then caught the `agent` alias about-text drifting from `agents`, aligned. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 356

- **`boc auth list|ls` and `boc auth logout` — authenticated providers by key source, logout clears only the OS keyring** (row 39 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's `auth list` lists the authenticated providers from its credentials file (alias `auth ls`, `--format json` in the newer CLI docs) and `auth logout` clears a provider from that file (public CLI documentation, page text read 2026-12-18), but here there was no `auth` command at all, so the terminal could not answer which providers were authenticated or which source would supply the key — `boc models` deliberately does not read the keyring, and a key saved in Settings was invisible from the CLI. Now `boc auth [list|ls] [--all] [--json|--format json|default]` (`crates/core/src/auth.rs`, `crates/cli/src/main.rs`) lists authenticated providers over the merged config (trusted OpenCode layers included, project provider keys still ignored) naming the primary key source in chat resolution order — first set non-empty environment variable in the chain, then the OS keyring, then a literal config key — plus any other present sources behind it, with a disabled-by-config provider named as never contacted; `--all` shows every resolvable provider including none/unknown, and JSON carries `authenticated: true/false/null`, source label, env chain names, keyring present/absent/unknown, also-present labels, configured/enabled state and counts. An unreadable keyring reports `unknown`, never absent (a Settings-saved key must not read as logged out), an empty keyring entry counts as absent matching chat resolution, and key values are never printed — argument values are never echoed either, so a key pasted on this command line does not bounce back. `boc auth logout <provider-id>` previews by default (`--dry-run` explicit, `--json` report) and `--yes` deletes only the OS keyring entry, reporting whether one existed and naming any env/config key that still authenticates the provider afterwards; an unavailable keyring errors with nothing deleted, and an unknown provider refuses without echoing the value. Help (`boc help auth [list|ls|logout]`) and the shell-completions spec carry the new command. Honest limits: `boc auth login` is not built and refuses by name storing nothing — interactive secret entry and subscription/OAuth provider sign-in stay parked, keys are added in Settings, by environment variable, or in config; there is no `providers` alias, no account switch, and deliberately no credential export (it would print secrets); logout cannot clear an environment variable or a literal config key, only name them; listing reads keyring presence (unlike `boc models`/`boc doctor`), which on some systems may prompt to unlock it; and there is no new desktop/DEMO surface, this is a terminal command. `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only, its env chain is exactly `EXPERIENTIAL_LABS_API_KEY`; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/auth-list.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; acme listed by env source, beta by literal config key and disabled, gamma without a key unlisted, logout previewed only with the surviving env key named, fixture key values asserted absent; nothing external contacted, no keyring entry created or deleted). Baseline verified first and matched round 355 (Cargo 965: 960 unit, 116 CLI + 844 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1772/1772; DEMO check-ui 3533 executed checks; docs-site clean at 11 pages; parity 16/24/4; 351 screenshots valid and mirrored), with one transient: a repeat baseline cargo run showed 843 core passed / 1 failed (the failing test name was not captured) and the immediate rerun was clean at 965, so it is reported as an unidentified transient, not hidden. Validation: Cargo 972 passed (967 unit: 118 CLI + 849 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1775/1775, DEMO check-ui 3533 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 352 screenshots valid and mirrored. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 355

- **`air` identity probe verdict is cached — one `air --help` per binary identity, not per `.R` format attempt** (row 17 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode caches formatter detection for its server lifetime (public documentation and search results read as page text 2026-12-18; its Formatters page requires an "`air` command that identifies itself as the R formatter"), but here the round-307 self-identification probe re-ran on every `.R` write/edit/patch format attempt — a bounded but real process spawn, up to the 5s probe timeout for a hanging same-named tool, every time. Now a completed probe verdict (`crates/core/src/formatters.rs`) is cached for the process lifetime, bounded at 32 entries with least-recently-used eviction, and served only when the key still matches exactly: the resolved program's canonical path (a repointed symlink is a different key), file identity (device/inode on Unix, volume/file index on Windows), length and modification time, the project root (the probe's working directory), and a SHA-256 digest of the configured environment (values are never stored in the cache or echoed). A swapped or updated binary, a different project or a changed environment therefore re-probes and never inherits a trusted verdict, and the verdict is stored only if the binary identity is unchanged after the probe, so a swap during probing cannot file its verdict under the previous binary. A completed non-identifying verdict is cached for that identity too; a spawn failure, a failed wait or a timeout is inconclusive — skipped for that attempt exactly as before, but never cached, so a transient failure cannot disable `air` for the process lifetime. When no key can be derived (unreadable metadata, pre-epoch mtime) the probe runs per attempt, as before; documented shapes, matching order, first-success-wins and the tighten-only project trust model are unchanged, and a trusted command override still replaces the detection entirely. Honest limits: the cache is process-lifetime only (a fresh CLI process re-probes once; the desktop process keeps it across turns, and a config change that matters is a different key rather than an invalidation event), the key pins binary identity metadata rather than a content hash — a binary deliberately replaced in place preserving identity, length and mtime is not detected, and no probe could tell it apart anyway since it could simply print the identity phrases, so this remains an accidental name-collision guard, not a security boundary; a wrapper whose `--help` depends on mutable external state or a swapped interpreter is likewise not detected, the check-then-run race between verdict and format execution remains as it was with per-attempt probing, and only the `air` probe is cached — other formatters' project-requirement checks (package.json dependency, biome/clang-format/ruff/ocamlformat config, composer Pint) still run per attempt. `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/air-cache.png` is real CLI output against a throwaway fixture with a local mock provider (assertions first, inspected in the approved near-black theme; the mock writes a.R and b.R in one turn, both are formatted by the fake project-local `air`, and its counted `--help` probes total exactly one; nothing external contacted or stored). Baseline verified first and matched round 354 exactly (Cargo 962: 957 unit, 116 CLI + 841 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1772/1772; DEMO check-ui 3533 executed checks; docs-site clean at 11 pages; parity 16/24/4; 350 screenshots valid and mirrored). Validation: Cargo 965 passed (960 unit: 116 CLI + 844 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1772/1772, DEMO check-ui 3533 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 351 screenshots valid and mirrored. Transients: the first formatter-filtered test run after the change failed `requirement_gates_prettier_on_dependency` once (no formatter ran where prettier was expected); it passed alone immediately after and in the full suite, and the prettier path is untouched by this change — reported, cause not established. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 349

- **Webfetch takes OpenCode's shape — `format` and `timeout` on `web_fetch`** (row 29 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's documented `webfetch` retrieves one HTTP/HTTPS URL as `markdown` (its default), `text` or `html`, with `timeout` in seconds (default 30, maximum 120) and the requested URL as its permission resource, but `web_fetch` here only accepted `url`, so a model speaking OpenCode's argument shape had its format and timeout silently ignored — every fetch came back as readable text under the configured client timeout whatever it asked for. Verified against OpenCode's public Tools documentation (page text read 2026-12-18: `webfetch` `markdown`/`text`/`html`, markdown default, `timeout` up to 120 seconds, textual responses only, permission `webfetch` with the requested URL as its resource). Now `web_fetch` (`crates/core/src/web.rs`) accepts `format` and `timeout`, and `boc web fetch` takes the matching `--format`/`--timeout` flags (completions and help updated; `--json` names `format`/`timeout_secs`/`timeout_capped` only when explicitly asked): `markdown` converts HTML with a hand-rolled converter (headings, links, images, emphasis, inline/fenced code, lists, blockquotes, rules, table rows; script/style/head chrome dropped, nested lists flatten — not a full CommonMark converter), `html` returns the capped raw markup, and `text` is the standing readable-text rendering. Safety is tightened, never loosened, in stated places: unset keeps the standing readable-text rendering and configured client timeout byte-identically — OpenCode's markdown default and 30s default are not adopted, the same stated-deviation shape as the bash timeout default; a requested timeout can only shorten the configured client timeout (a larger request caps at it and the output header names the cap), and a junk, zero, negative or over-120 timeout, a junk/non-string `format`, and any unknown argument (previously ignored) refuse by argument name with values never echoed and nothing fetched. Honest limits: the SSRF guard, per-hop redirect re-validation, body/output caps, untrusted labelling and binary refusal apply identically to every format — raw `html` is still capped text to the model, never rendered or executed here, and image/PDF pass-through stays parked; and the permission resource is now pinned to the requested URL (the query for `web_search`) before the generic argument scan, so a benign `description` label can no longer become the resource and smuggle a denied URL past a pattern rule. `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/webfetch-format.png` is real CLI output against a throwaway local fixture page (assertions first, inspected in the approved near-black theme; unset readable text, `--format markdown --timeout 5` converting the fixture page, `--timeout 60` capping at the configured 20s and saying so, junk `--format` and over-maximum `--timeout 121` refusing by name, and `boc permissions check webfetch https://example.com/docs` naming the `web_fetch` gate at its default `ask`; nothing external contacted or stored). Baseline verified first and matched round 349 exactly (Cargo 945: 940 unit, 116 CLI + 824 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1760/1760; DEMO check-ui 3531 executed checks; docs-site clean at 11 pages; parity 16/24/4; 345 screenshots valid and mirrored). Validation: Cargo 948 passed (943 unit: 116 CLI + 827 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1764/1764, DEMO check-ui 3531 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 346 screenshots valid and mirrored. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.
- **Bash tool takes OpenCode's shape — `description`, `workdir` and millisecond `timeout` on `bash`** (row 28 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's documented `shell` tool takes `workdir` instead of a `cd` in the command and `timeout` in milliseconds (default two minutes; `background` for long-running processes), and its v1 `bash` also took a short `description`, but `bash` here only accepted `command` and `timeout_secs`, so a model speaking OpenCode's argument shape had its working directory, timeout and label silently ignored — the command ran in the project root under the 30s default whatever it asked for. Verified against OpenCode's public Tools documentation (page text read 2026-12-18: `shell` `workdir`, `timeout` in milliseconds with a two-minute foreground default, `background` returning immediately, permission `shell` with each command as its resource). Now `bash` (`crates/core/src/tools.rs`) accepts `description` (optional label), `workdir` with `cwd` as an alias, and `timeout` in milliseconds beside the existing `timeout_secs`: the workdir resolves through the same sandbox as file paths (relative or absolute-inside-root, must already exist as a directory; `..`/symlink escapes refuse), both timeout spellings together must agree exactly, and a sub-second timeout reports in milliseconds while whole-second timeout messages stay byte-identical. Safety is tightened, never loosened, in stated places: conflicting `workdir`/`cwd` or `timeout`/`timeout_secs`, a non-string `description`/`workdir`, and a junk, zero, negative or fractional timeout (including a junk `timeout_secs`, which used to fall back silently to the default) now refuse by argument name with values never echoed and nothing run; `background: true` refuses by name instead of silently running in the foreground (`background: false` runs as before); and the 30s default and 300s cap are unchanged — OpenCode's 120s default, its 10-minute foreground cap and background process management are not adopted, so timeout safety never loosens. Honest limits: the workdir only confines where the command starts — the command itself is still not sandboxed and can reach outside the project, external workdirs stay refused (no `external_directory` loosening), and the permission gate is unchanged with the command as its resource, so a benign `description` or `workdir` cannot smuggle a denied command past a pattern rule. `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/bash-workdir.png` is real CLI output against a throwaway fixture with a local mock provider (assertions first, inspected in the approved near-black theme; the mock calls `bash {command:"cat marker.txt", description:"read the marker", workdir:"src", timeout:5000}` and the real tool runs in `src` and returns the marker, an escaping `workdir:"../outside"` and `background:true` both refuse by argument name, and `boc permissions check bash "cat marker.txt"` names the `bash` gate at its default `ask`; nothing external contacted or stored). Baseline verified first and matched round 348 exactly (Cargo 944: 939 unit, 116 CLI + 823 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1756/1756; DEMO check-ui 3531 executed checks; docs-site clean at 11 pages; parity 16/24/4; 344 screenshots valid and mirrored). Validation: Cargo 945 passed (940 unit: 116 CLI + 824 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1760/1760, DEMO check-ui 3531 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 345 screenshots valid and mirrored. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 348

- **Edit tool replaces all — OpenCode `edit` `replaceAll` and `filePath`/`oldString`/`newString` spellings on `edit_file` (plus `filePath` on `write_file`)** (row 27 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's documented `edit` takes `filePath`, `oldString`, a different `newString`, and `replaceAll` (default false, replace every occurrence), but `edit_file` here only accepted `path`/`old_text`/`new_text` (plus snake_case aliases) and always required a unique match, so a model speaking OpenCode's argument shape failed outright and a deliberate rename-every-occurrence had no route short of `bash`. Verified against OpenCode's public Tools documentation (page text read 2026-12-18: `edit` parameters `filePath`/`oldString`/`newString` with `newString` required to differ and `replaceAll` defaulting false; `write` parameters `filePath`/`content`, creating parent directories, permission `edit` with the target path as resource). Now `edit_file` (`crates/core/src/tools.rs`) accepts the OpenCode spellings beside the existing ones and `replaceAll`/`replace_all`: without it the old text must still occur exactly once and the success output is byte-identical to before (the non-unique error now also names the `replaceAll` route); with `replaceAll: true` every exact occurrence is replaced in one snapshot/formatter pass and the output reports the count (`edited <path> (replaced N occurrence(s))`). `write_file` likewise accepts `filePath`. This is a stated semantics change in one place: an edit whose old and new text are identical now refuses by name (OpenCode's must-differ rule) instead of rewriting the file as a no-op. Mutating-call safety: two spellings of one argument carrying different values, a non-string spelling, or a non-boolean/conflicting `replaceAll` refuse by argument name with values never echoed, instead of silently picking one target or text; the path stays sandboxed to the project root and the permission gate already names `filePath` as the resource (never the old/new text), so the alias cannot bypass a path rule. Honest limits: matching stays exact only (none of OpenCode's fuzzy replacer strategies — a loose match could edit the wrong text), no read-first prerequisite is enforced (the undo snapshot is the safety net), and relative paths remain accepted beside absolute-in-root ones. `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/edit-replace-all.png` is real CLI output against a throwaway fixture with a local mock provider (assertions first, inspected in the approved near-black theme; the mock calls `edit_file {filePath:"src/notes.txt", oldString:"cat", newString:"dog"}` and the real tool refuses the 3-occurrence match naming the `replaceAll` route, the same call plus `replaceAll:true` reports `edited src/notes.txt (replaced 3 occurrences)`, and `boc permissions check edit src/notes.txt` names the `edit` gate at its default `ask`; nothing external contacted or stored). Baseline verified first and matched round 347 exactly (Cargo 943: 938 unit, 116 CLI + 822 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1752/1752; DEMO check-ui 3531 executed checks; docs-site clean at 11 pages; parity 16/24/4; 343 screenshots valid and mirrored). Validation: Cargo 944 passed (939 unit: 116 CLI + 823 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1756/1756, DEMO check-ui 3531 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 344 screenshots valid and mirrored. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Transient: the first screenshot run refused to render because its assertion expected the `edit` gate to answer `allow` where the honest default is `ask`; the assertion was corrected to the real output and the rerun passed — no validation failures remained. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 347

- **Read tool pages files numbered — OpenCode `read` numbered-line paging on `read_file`** (row 27 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's documented `read` returns numbered text lines capped per page, but an explicitly paged `read_file` here returned a bare unnumbered slice with no header, no stated total, no continue offset, no per-page line/byte cap of its own, and silent empty results past the end or at `limit: 0`, so a model paging a large file could not cite line numbers or know where to continue. Verified against OpenCode's public Tools documentation (page text read 2026-12-18: `read` returns a file or a non-recursive directory listing, `offset`/`limit` page large results, text reads contain numbered lines limited to 2,000 lines and 50 KiB per page, individual lines are shortened after 2,000 characters, PNG/JPEG/GIF/WebP/PDF pass through up to 20 MiB, permission is `read` with the normalized path as resource). Now `read_file` (`crates/core/src/tools.rs`) returns a numbered page when `offset` and/or `limit` is supplied for a regular file: a header naming the project-relative file and its line count, `N: ` prefixes (1-based, stated in the tool description as not part of the file), at most 2,000 lines and 50 KiB per page and never past `tool_output` (the header and note count inside `tool_output`, so a default page carries 1,998 numbered lines; a smaller `tool_output` wins and a larger one does not widen the page), individual lines shortened after 2,000 characters with a stated marker, a byte-capped page still advancing by at least one shortened line, and an honest showing/continue note whose `offset=` really continues (empty file, past-the-end and `limit: 0` stated plainly, junk paging types still refusing by name un-echoed). This is a stated semantics change for paged reads only, which previously returned bare lines. A read with neither argument stays the exact whole-file content, byte-identical to before (CRLF, missing final newline and long lines preserved), so `edit_file`/`apply_patch` exact text never carries number prefixes — the deliberate deviation from OpenCode, whose every text read is numbered; the paged view is display only and does not preserve CRLF/final-newline shape. Honest limits: `offset` stays 0-based here (OpenCode counts from 1), no image/PDF pass-through (binary files still fail), no instruction-file reminder appended, and there is still no ripgrep engine. `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/read-paging.png` is real CLI output against a throwaway fixture with a local mock provider (assertions first, inspected in the approved near-black theme; the mock calls `read_file {path:"src/config.txt", offset:2, limit:3}` and echoes the real numbered page, a second whole read echoes exact unnumbered content, and `boc permissions check read src/config.txt` names the `read` gate; nothing external contacted or stored). Baseline verified first and matched round 346 exactly (Cargo 942: 937 unit, 116 CLI + 821 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1749/1749; DEMO check-ui 3531 executed checks; docs-site clean at 11 pages; parity 16/24/4; 342 screenshots). Validation: Cargo 943 passed (938 unit: 116 CLI + 822 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1752/1752, DEMO check-ui 3531 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 343 screenshots valid and mirrored. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Transient: one post-format workspace rerun showed a single core failure (821 passed / 1 failed; the grep filter did not capture its name) while /tmp was 52% full of stale `boc-*` fixture dirs; only those stale own `boc-*` dirs were cleared and the immediate core rerun passed 822/822 with 5/5 E2E. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 346

- **Read tool lists directories — OpenCode `read` directory-listing semantics on `read_file`** (row 27 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's documented `read` returns a file or a non-recursive directory listing, but `read_file` on a directory errored, so a model (or a prompt written for OpenCode) had to misuse `glob`/`bash` just to see what is in a folder; there is still no separate `list` tool, matching current OpenCode docs. Verified against OpenCode's public Tools documentation (page text read 2026-12-18: `read` returns a file or a non-recursive directory listing, `offset`/`limit` page large results, text reads are numbered lines capped at 2,000 lines/50 KiB, PNG/JPEG/GIF/WebP/PDF pass through up to 20 MiB, permission is `read` with the normalized path as resource). Now `read_file` (`crates/core/src/tools.rs`) lists a directory when `path` names one (`.` is the project root, `filePath`/`file_path` accepted as aliases and the permission detail is that path, never the arguments JSON): a header naming the project-relative directory and entry count, then entries one per line, directories with a trailing `/`, symlinks with a trailing `@` and their targets never disclosed or followed, case-insensitive order with an exact-name tiebreak, hidden/gitignored/build entries included (an explicit read is not discovery, like an explicit file read bypassing `watcher.ignore`; the `@dir` mention listing is unchanged), control characters in names escaped so a filename cannot forge listing lines, and `offset`/`limit` paging entries with an honest showing/continue note (default page at most 2,000 entries and never past `tool_output`, scan capped at 50,000 entries with the true count refusing past it rather than paging an arbitrary subset, empty/past-the-end/`limit: 0` stated plainly). Safety shape unchanged: the directory must resolve inside the project root, an escaping symlinked directory refuses, an inside-pointing alias lists, no absolute path is printed, it stays read-only (plan mode and subagent children included) under the existing `read` gate, and regular-file reads are byte-identical. Honest limits: `offset` stays 0-based here (OpenCode counts from 1), no numbered lines, no image/PDF pass-through, no instruction-file reminder appended, junk `offset`/`limit` types refuse by name un-echoed instead of coercing, and there is still no ripgrep engine. `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; Experiential Labs is untouched (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/read-directory.png` is real CLI output against a throwaway fixture with a local mock provider (assertions first, inspected in the approved near-black theme; the mock calls `read_file {path:"src", offset:1, limit:3}` and echoes the real listing, `boc permissions check read src` names the `read` gate; nothing external contacted or stored). Baseline verified first and matched round 345 exactly (Cargo 940: 935 unit, 116 CLI + 819 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1749/1749; DEMO check-ui 3531 executed checks; docs-site clean at 11 pages; parity 16/24/4; 341 screenshots). Validation: Cargo 942 passed (937 unit: 116 CLI + 821 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1749/1749, DEMO check-ui 3531 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 342 screenshots valid and mirrored. Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven — manual, unsigned, secret-free, read-only, blocked on Nibal's explicit publish go, Actions enablement and dispatch; SignPath Foundation free signing and Microsoft Store MSIX remain prepared only. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 343

- **Remaining documented web search providers apply — `websearch.provider` firecrawl/parallel/tinyfish/perplexity beside exa/tavily/random** (rows 5/6/13/29 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 342 built the `websearch` config with Exa/Tavily only and warned the other OpenCode built-in providers by name, so a config already selecting one of them silently fell back to the keyless default here. Verified against OpenCode's public web-search documentation (page text read 2026-12-18: five built-in providers exa/firecrawl/parallel/tavily/tinyfish with their env vars, plus perplexity when a key is connected and claude-agent when Claude Agent is connected; random retries another available provider on a rate limit) and each provider's own documented API: Firecrawl `POST https://api.firecrawl.dev/v2/search` with Bearer `FIRECRAWL_API_KEY`, `{query, limit}` and `data.web[]` title/url/description; Parallel `POST https://api.parallel.ai/v1/search` with `x-api-key: PARALLEL_API_KEY`, `{objective, search_queries, advanced_settings.max_results}` (each search_queries entry capped at the documented 200 chars, the full query rides as objective) and `results[]` title/url/excerpts; TinyFish `GET https://api.search.tinyfish.ai?query=…` with `X-API-Key: TINYFISH_API_KEY` and `results[]` title/url/snippet; Perplexity `POST https://api.perplexity.ai/search` with Bearer `PERPLEXITY_API_KEY`, `{query, max_results}` and `results[]` title/url/snippet. Same trust rules as round 342, unchanged: trusted global/`OPENCODE_CONFIG` + native user layers select, project/ancestor may only disable (`false` sticks, never choose a billed/egress backend or re-enable), keys come from the user's environment only and are never stored, imported, or shown (key-like config fields still warn by name and are ignored), a pinned provider without its key refuses naming the env var with no silent fallback, non-200 bodies are never echoed, redirects are not followed with a key attached, the SSRF guard applies, non-http(s) result URLs are dropped, `websearch.use` policy matches the effective provider, read-only children never regain `web_search` from config while Explore/Scout/General inherit the parent's provider and disabled removes it for all, and `random` now picks among every keyed provider actually available (Exa/Tavily/Firecrawl/Parallel/TinyFish/Perplexity when their key is set) plus the keyless default, failing over on any provider error and naming who answered. Honest limits: OpenCode lists TinyFish's key as optional, but TinyFish's own REST documentation requires the `X-API-Key` header, so here a pinned TinyFish without `TINYFISH_API_KEY` refuses naming the variable and `random` includes TinyFish only when keyed — no unauthenticated request is sent; `claude-agent` (needs a connected Claude Agent account) and plugin search providers (code execution) still warn by name as not applied, unknown providers warn without echoing the value, and no live Firecrawl/Parallel/TinyFish/Perplexity call was made (documented endpoints/auth plus local mocks only). Unset `websearch` keeps the keyless DuckDuckGo/SearXNG default byte-identically, and the Experiential Labs preset is untouched. Baseline verified first and matched round 342 exactly (Cargo 935: 930 unit, 116 CLI + 814 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1743/1743; DEMO check-ui 3531 executed checks; docs-site clean at 11 pages; parity 16/24/4; 338 screenshots). Tests: Cargo 936 passed (931 unit: 116 CLI + 815 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1743/1743, DEMO check-ui 3531 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 339 screenshots valid. Screenshot `docs/screenshots/websearch-providers.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; trusted firecrawl applies, project perplexity ignored, pinned firecrawl/tinyfish without keys refuse naming the env var, claude-agent warns not applied; nothing contacted or stored), and `docs/screenshots/merged-config.png` was regenerated for the DEMO semantics label. Tauri shell remains uncompiled on this VM (webkit/gtk missing) — desktop behaviour is DEMO/UI-tested and shell-code-reviewed, not shell-compiled. Nothing was published, sent, signed, applied for, enabled, dispatched or run on Nibal's PC; the prepared manual unsigned secret-free `windows-build` workflow remains not proven and blocked on his explicit publish go, Actions enablement and dispatch, SignPath free SignPath.io/Foundation remains prepared not applied, and Microsoft Store remains the second channel.

## Closed in round 342

- **Web search provider config applies — `websearch: false` removes `web_search`, `{provider: exa/tavily/random}` selects the backend** (rows 5/6/13/29 improve; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's documented top-level `websearch` key previously warned as unknown here, so a user who had chosen a search provider (or turned search off) in their OpenCode config silently got keyless DuckDuckGo instead. Verified 2026-12-18 against OpenCode's public Config documentation and public search results (page text read: `websearch: { "provider": "random" }` selects an available provider automatically, `websearch: false` removes the web search tool, built-in providers include exa/firecrawl/parallel/tavily/tinyfish with perplexity when a key is connected, and random fails over between available providers on rate limit, quota, or provider error; Exa's `POST https://api.exa.ai/search` with `x-api-key` and Tavily's `POST https://api.tavily.com/search` with a bearer key were likewise verified from public docs). Now `websearch` merges live from trusted global/`OPENCODE_CONFIG` layers and native user config, and `boc import` carries it raw as the explicit trust act: `false` removes the `web_search` tool from the registry entirely (chat, desktop, subagent children, and direct `boc web search` all refuse; `web_fetch` stays), `true` keeps the keyless default, and `{provider: "exa"}` / `{provider: "tavily"}` search that provider directly while `{provider: "random"}` picks among the providers actually available — keyed Exa/Tavily when their keys are present, plus the keyless default — and fails over on any provider error, with the rendered result naming who actually answered. Keys come from your environment only (`EXA_API_KEY` / `TAVILY_API_KEY`): they are never stored in config, never imported, never shown in listings, warnings, or screenshots, and a key-like field inside the config object warns by name and is ignored; a pinned provider with no key refuses honestly naming the env var instead of silently falling back, and a non-200 provider body is never echoed because it could reflect a key. Trust rules hold: project/ancestor config may only disable (`websearch: false` sticks over a trusted provider choice), never choose a billed/egress backend or re-enable search, so a checkout cannot redirect searches or spend your quota; read-only children never regain `web_search` from config alone, and Explore/Scout/General inherit the parent setting. The `websearch.use` policy resource now matches the effective provider (`exa`/`tavily`/`random`/`searxng`/`duckduckgo`), `boc config get websearch` shows a redacted label only, wholesale `boc config set|unset websearch` refuses like other structured keys, and CLI help, the dry-run merged-config line, and the Settings merged-config row state the semantics (DEMO-labelled provider exa from global, persists nothing, searches nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). Honest limits: OpenCode's firecrawl, parallel, tinyfish, perplexity, and claude-agent providers (and plugin search providers) are not built here and warn by name as not applied, an unknown provider warns without echoing its value and overrides nothing, random failover here triggers on any provider error rather than only rate-limit/quota errors, and no live Exa/Tavily account call was made — the endpoints, headers, and payloads are verified from public docs and exercised against local mock servers in tests; unset `websearch` preserves the prior keyless DuckDuckGo/SearXNG behaviour byte-identically; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields with no honest Chat Completions counterpart), other-API compatibility fields, and `cost.multipliers` (still unverified in OpenCode's public docs, so no pricing was invented) still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs keeps its exact free identity (`deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; websearch never reshapes its body, headers ride except `Content-Encoding`, own key never bundled or printed). Screenshot `docs/screenshots/websearch.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; trusted provider exa applies, a project tavily choice is shown ignored, the missing-key refusal and the project `false` disable are shown, and no key value appears), and `docs/screenshots/merged-config.png`, `settings.png`, `custom-provider.png`, and `model-status.png` were regenerated for the DEMO label. Baseline verified first and matched round 341 exactly (Cargo 928: 923 unit, 116 CLI + 807 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1740/1740; DEMO check-ui 3528; parity 16/24/4; 337 screenshots valid). Validation: Cargo 935 passed (930 unit: 116 CLI + 814 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1743/1743, DEMO check-ui 3531 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean, shell rustfmt (edition 2021) clean, 338 screenshots valid and mirrored. The Tauri shell remains uncompiled on this VM (webkit2gtk/gtk dev libraries missing; parse/rustfmt and contract/UI/DEMO tests only), and the Windows CI workflow remains prepared, not proven. Nothing was published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 341

- **Expanded model selector object applies — `{providerID, model, variant}` beside the string form** (rows 2/4/5/6/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's documented expanded selector was only understood for hidden system-agent jobs (round 269), so a config generated programmatically — root `model` as an object, or a JSON agent/command naming its model that way — warned as the wrong type and silently fell back to another model. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: root, agent and command `model` fields accept the string form or the expanded object, a selector object uses `model` while a provider catalog entry uses `modelID` for the wire id, the provider ends at the first `/` and cannot contain `/` or `#`, the model may contain `/` but not `#`, and the root retains only the default provider and model, not a variant). Now one shared core parser (`parse_model_selector`) serves every surface: root `model`/`small_model` (and the native `default_model` alias) merge live from trusted/user layers only with a root variant named not applied, JSON agent and command `model` objects apply with their variant winning over a separate `variant` field exactly like `model#variant`, system-agent jobs keep their no-sampling variant warning through the same parser, `boc import` (including `--ancestors`, which deep-merges before import) carries the plain reference into native config, and a native `config.json` carrying the object deserializes to the plain reference instead of failing to load (an unusable object still errors by field shape only, so `boc config validate` still fails). Unknown object keys warn by name as not applied, a provider id containing `/` or `#` and a model containing `#` refuse the object, and values are never echoed in warnings; CLI help and the Settings merged-config row state the semantics (DEMO-labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). Honest limits: Markdown frontmatter `model:`, CLI flags and `boc config set` stay string forms; the root variant is not retained anywhere (no standing variant for new sessions was invented), and `small_model`/system-job variants stay not applied because those calls carry no sampling; a project root `model` object is ignored whole like the string form, so a checkout still cannot redirect the turn, and project agent/command trust rules are unchanged; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs keeps its exact free identity (`deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; a selector naming it is just a reference — headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/model-selector.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming its own root model is shown ignored and its values never appear), and `docs/screenshots/merged-config.png` was regenerated for the Settings wording. Baseline verified first and matched round 340 exactly (Cargo 926: 921 unit, 116 CLI + 805 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1738/1738; DEMO check-ui 3527; parity 16/24/4; 336 screenshots valid). Validation: Cargo 928 passed (923 unit: 116 CLI + 807 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1740/1740, DEMO check-ui 3528 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 337 screenshots valid. Transients: one malformed-value assertion still expected the old string-only warning wording and was updated, and the new selector test caught a provider id containing `/` slipping through as a longer reference, fixed in the parser before the suite passed; `cargo fmt` reformatted the new code. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 340

- **Specific-tool tool-choice default applies safely — provider/model `settings.toolChoice` object forces that tool on a turn's opening call only** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 338 applied provider/model `auto`/`none`/`required` defaults but the specific-tool object warned as not applied, because forcing one named tool on every completion risks a tool loop until the step cap and could name a tool a turn does not offer. Verified 2026-12-18 against OpenCode's public Models documentation (provider values apply first, model second, selected variant last; options are provider-specific and may be ignored or rejected by another package), the AI-SDK `toolChoice: {type: "tool", toolName}` shape, and public OpenAI Chat references (`tool_choice: {"type": "function", "function": {"name": "..."}}` forces that function). Now both exact object shapes parse at provider and model level from trusted/user layers only — v2 `settings.toolChoice` (Chat spelling `settings.tool_choice` also accepted) and v1 `options.toolChoice` at both levels, a usable settings value winning over the v1 spelling and a higher string layer clearing a lower name — merging across trusted layers, carried through `boc import` as native `tool_choice: "tool"` plus `tool_choice_name` (provider entry and model metadata; hand-edited Experiential Labs, unpaired or unusable values are inspection errors named by field only), and named by the label `tool` only in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `none` with model `tool` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills it only when the turn set none, model wins over provider, and explicit flag/config/agent/command/selected-variant sampling wins, so agent steps and subagent children inherit the default. Safety shape, stated plainly as a deviation from a standing force: the named tool is sent only on a turn's opening call (last message from the user) and only when that exact tool is among the tools actually offered in the final body — after tool results the standing `auto` returns so the turn can finish instead of looping, and an absent, disabled, plan-mode-withheld or `capabilities.tools: false` tool is never resurrected (the request keeps `auto`). Honest limits: it is a provider/model default only — no CLI flag, native top-level turn value, agent option or selected-variant form was added, those surfaces still accept only auto/none/required where they already did; listings, summaries, Debug, warnings, UI and screenshots name only `tool`, never the tool name; the provider may still reject a forced choice its package does not support; junk, extra-key and unusable-name values warn by field name un-echoed and override nothing; a project provider entry stays ignored whole, so a checkout cannot force a tool call; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs toolChoice warns and never applies (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/specific-tool-choice.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming its own tool is shown ignored and no tool name appears), and `docs/screenshots/merged-config.png` was regenerated for the DEMO label. Baseline verified first and matched round 339 exactly (Cargo 923: 918 unit, 116 CLI + 802 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1734/1734; DEMO check-ui 3526; parity 16/24/4; 335 screenshots valid). Validation: Cargo 926 passed (921 unit: 116 CLI + 805 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1738/1738, DEMO check-ui 3527 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 336 screenshots valid. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 339

- **JSON-schema response-format default applies — provider/model `settings.responseFormat` `json_schema` object sent as Chat `response_format`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 338 applied provider/model `text`/`json` defaults but a `json_schema` object warned as not applied, so a trusted config could not set a standing structured-output schema once. Verified 2026-12-18 against OpenCode's public Models documentation (provider values apply first, model second, selected variant last; options are provider-specific and may be ignored or rejected by another package) and public OpenAI Chat references (`response_format: {"type":"json_schema","json_schema":{"name": "...", "description": "...", "schema": {...}, "strict": true}}`, name alphanumeric/underscore/dash up to 64 chars, `description` and `strict` optional). Now the exact documented object parses at provider and model level from trusted/user layers only — v2 `settings.responseFormat` (Chat spelling `settings.response_format` also accepted) and v1 `options.responseFormat` at both levels, a usable settings value winning over the v1 spelling and a higher text/json layer clearing a lower schema — merging across trusted layers, carried through `boc import` as native `response_format: "json_schema"` plus `response_schema` (provider entry and model metadata; hand-edited Experiential Labs, unpaired or unusable values are inspection errors named by field only), and named by label only in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `text` with model `json_schema` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The schema is bounded and shape-validated locally (16 KiB wire cap, depth 16, 512 nodes, string/key caps, no NULs, external `$ref` refused so the endpoint is never asked to fetch an unvetted document; local fragment refs ride), and the shared OpenAI-Chat client fills it only when the turn set none: model wins over provider, explicit flag/config/agent/command/selected-variant sampling and a configured `body.response_format` win, so agent steps and subagent children inherit the default. Honest limits: it is a provider/model default only — no CLI flag, native top-level turn value, agent option or selected-variant form was added, those surfaces still accept only text/json where they already did; internal prose jobs (titles, compaction/session summaries) suppress it exactly as they drop the turn-level format; listings, summaries, Debug, warnings, UI and screenshots name only `json_schema`, never the schema, its name or its description; the provider still validates its own JSON Schema subset and may reject unsupported keywords or the field entirely, and the reply is not locally validated or repaired against the schema, so callers must still parse defensively; junk, incomplete, extra-key, bad-name/strict, oversized and external-`$ref` values warn by field name un-echoed and override nothing; a project provider entry stays ignored whole, so a checkout cannot reshape replies; specific-tool `toolChoice` (forcing one named tool on every completion risks a tool loop until the step cap here), `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs responseFormat warns and never applies (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/response-schema.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming its own schema is shown ignored and no schema content appears), and `docs/screenshots/merged-config.png` was regenerated for the DEMO label. Baseline verified first and matched round 338 exactly (Cargo 920: 915 unit, 116 CLI + 799 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1730/1730; DEMO check-ui 3526; parity 16/24/4; 334 screenshots valid). Validation: Cargo 923 passed (918 unit: 116 CLI + 802 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1734/1734, DEMO check-ui 3526 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 335 screenshots valid. Transients: the first new-test compile failed on format-string brace counts in two fixtures (rebuilt with serde_json) and clippy flagged one redundant closure; both were fixed and rerun, and no validation failures remained. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 338

- **Response-format / tool-choice defaults apply — provider/model `settings.responseFormat` / `settings.toolChoice` sent as Chat `response_format` / `tool_choice`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the turn-level controls already worked (`--response-format` / `--tool-choice`, native top-level `response_format` / `tool_choice`, agent `options.responseFormat` / `options.toolChoice`, and a selected declared variant's), but provider- or model-level values warned as not applied, so a trusted config for an endpoint/model that wants a standing reply shape or tool posture could not set those defaults once. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: a model's options are configured globally through the config, agent config overrides those global options, and provider/model entries customize requests with `settings`/`options`) and public OpenAI Chat references (search results: `response_format` is `{"type": "text"}` / `{"type": "json_object"}` / `{"type": "json_schema", …}`, JSON mode needs the prompt itself to ask for JSON, and `tool_choice` is `none` / `auto` (the default) / `required` or a specific-function object). Now `text`/`json` (the Chat `json_object` spelling canonicalises to `json`, and an object naming only `{"type": …}` with one of those values applies, exactly as agent options already parse) and `auto`/`none`/`required` parse at provider and model level from trusted/user layers only — v2 `settings.responseFormat` / `settings.toolChoice` (Chat spellings `settings.response_format` / `settings.tool_choice` also accepted) and v1 `options.responseFormat` / `options.toolChoice` at both levels, a usable settings value winning over the v1 spelling — merging field-for-field across trusted layers, carried through `boc import` as native `response_format` / `tool_choice` (provider entry and model metadata; hand-edited Experiential Labs or unusable values are inspection errors named by field only), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `text` / `none` with model `json` / `required` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills both only when the turn set none: model wins over provider, and explicit flag/config/agent/command/selected-variant sampling wins over both, with a configured `body.response_format` also winning (a configured `body.tool_choice` stays a reserved key, never a back door), so agent steps and subagent children inherit the same defaults. Honest limits: unset sends no `response_format` and keeps the standing `tool_choice: "auto"` beside offered tools, so existing requests are byte-identical; `toolChoice` is sent only beside tools actually present in the final body, so no-tools calls send nothing and `capabilities.tools: false` withholding is never resurrected, and `required` applies to every completion of a turn, so a model that keeps calling tools ends at the step cap, not with final text; internal prose jobs (titles, compaction/session summaries) suppress the response-format default exactly as they drop the turn-level format, so a `json` default never turns a summary into a JSON ask; a `json_schema` object, an object carrying a schema or any extra key, the specific-tool object form, and every other unusable value warn by field name un-echoed and override nothing — a schema is a document and forcing one named tool needs registry validation, neither is half-supported here; whether a reply actually parses as JSON, and whether a tool call is actually made or withheld, is the provider/model's business, and nothing here validates or repairs the reply; a project provider entry stays ignored whole, so a checkout cannot reshape replies or force/forbid tool calls; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs responseFormat/toolChoice warn and never apply (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/response-format-tool-choice.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming its own values is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 337 exactly (Cargo 917: 912 unit, 116 CLI + 796 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1725/1725; DEMO check-ui 3521; parity 16/24/4; 333 screenshots valid). Validation: Cargo 920 passed (915 unit: 116 CLI + 799 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1730/1730, DEMO check-ui 3526 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 334 screenshots valid. Transients: the first UI-test run failed on a label regex (`responseFormat {value}`, not `{}`) and the first config test on the two native provider keys missing from the known-keys list; both were fixed and rerun, and no validation failures remained. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 337

- **Stop-sequences default applies — provider/model `settings.stopSequences` sent as Chat `stop`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the turn-level control already worked (`--stop`, native top-level `stop_sequences`, agent `options.stop`/`stopSequences`, and a selected declared variant's stop), but a provider- or model-level `stopSequences` warned as not applied, so a trusted config for an endpoint/model that emits a known terminator could not set that default once. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: a model's options are configured globally through the config, agent config overrides those global options, and provider/model entries customize requests with `settings`/`options`) and public AI SDK generation-option references (search results: `stopSequences` is a `string[]` of sequences that stop generation when the model generates them, with provider limits on the count). Now an array of 1..4 usable sequences (the standing bound every surface here validates against; each non-empty, bounded, no duplicates, verbatim) parses at provider and model level from trusted/user layers only — v2 `settings.stopSequences` (Chat spelling `settings.stop` also accepted) and v1 `options.stopSequences` at both levels, a usable settings value winning over the v1 spelling — merging field-for-field across trusted layers, carried through `boc import` as native `stop_sequences` (provider entry and model metadata; hand-edited Experiential Labs or unusable values are inspection errors named by field only), and named by count only in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider count `3` with model count `2` winning, labelled, persists nothing; sequences are user text and never ride a listing, label, summary or Debug output; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills `stop` only when the turn set none: model wins over provider, and explicit flag/config/agent/command/selected-variant sampling and a configured `body.stop` all win over both, so agent steps, subagent children, titles and summaries inherit the same default. Honest limits: unset sends nothing, so existing requests are byte-identical and the endpoint's own stopping behaviour stands; a sequence asks the endpoint to halt when the text appears — whether it does, and whether the sequence itself is excluded from the reply, is the provider/model's business, and a sequence that appears in ordinary prose or a tool call will truncate there, which is why it is never sent unasked; an unusable, empty, oversized or duplicated list warns by field name un-echoed and overrides nothing; a project provider entry stays ignored whole, so a checkout cannot truncate replies; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs stopSequences warns and never applies (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/stop-sequences.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming its own sequence is shown ignored and no sequence appears in the render), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 336 exactly (Cargo 914: 909 unit, 116 CLI + 793 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1720/1720; DEMO check-ui 3518; parity 16/24/4; 332 screenshots valid). Validation: Cargo 917 passed (912 unit: 116 CLI + 796 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1725/1725, DEMO check-ui 3521 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 333 screenshots valid. Transients: two anchored UI/screenshot edit scripts stopped before writing on non-unique anchors or a bad replacement escape and were corrected and rerun; no validation failures remained. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 336

- **Max-tokens default applies — provider/model `settings.maxTokens` sent as Chat `max_tokens`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the turn-level control already worked (`--max-output-tokens`, native top-level config, agent `options.maxTokens`, and a selected declared variant's maxTokens), but a provider- or model-level `maxTokens` warned as not applied, so a trusted config for an endpoint/model that wants a standing output cap could not set that default once. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: provider and model entries customize requests with `settings`, provider values apply first, model values second, and the selected variant last; options are provider-specific and may be ignored or rejected by another provider package) and public OpenCode generation-option references (search results: `maxTokens` is the semantic output-token limit). Now a whole number in 1..1000000 (the standing bound every surface here validates against; zero would forbid any reply) parses at provider and model level from trusted/user layers only — v2 `settings.maxTokens` and v1 `options.maxTokens` at both levels, a usable settings value winning over the v1 spelling — merging field-for-field across trusted layers, carried through `boc import` as native `max_tokens` (provider entry and model metadata; hand-edited Experiential Labs or out-of-range values are inspection errors), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `8192` with model `4096` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills the output cap only when the turn set none under either spelling: model wins over provider, and explicit flag/config/agent/command/selected-variant sampling and a configured `body.max_tokens` or `body.max_completion_tokens` all win over both, so agent steps, subagent children, titles and summaries inherit the same default; the filled value is capped at a declared `limit.output` and then sent under `compatibility.maxTokensField` when one is declared. Honest limits: unset sends nothing, so existing requests are byte-identical and the endpoint's own output default stands; a cap can truncate a reply (including a tool call) at the limit, which is why it is never sent unasked; an unusable, fractional, zero or out-of-range value warns by field name un-echoed and overrides nothing; a project provider entry stays ignored whole, so a checkout cannot cap or raise how much a turn may spend; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs maxTokens warns and never applies (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/max-tokens.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming `512` is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 335 exactly (Cargo 911: 906 unit, 116 CLI + 790 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1715/1715, so the round-334 UI discrepancy did not recur; DEMO check-ui 3515; parity 16/24/4; 331 screenshots valid). Validation: Cargo 914 passed (909 unit: 116 CLI + 793 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1720/1720, DEMO check-ui 3518 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 332 screenshots valid. Transients: the first screenshot-script run wrote the max-tokens render over `seed.png` because its output path had not been renamed, caught immediately, fixed, and `seed.png` was regenerated from its own script; no validation failures remained. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 335

- **Seed default applies — provider/model `settings.seed` sent as Chat `seed`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the turn-level control already worked (`--seed`, native top-level config, agent `options.seed`, and a selected declared variant's seed), but a provider- or model-level `seed` warned as not applied, so a trusted config for an endpoint/model that wants reproducible sampling could not set that default once. Verified 2026-12-18 against OpenCode's public Models documentation (search results: provider, model and selected-variant settings overlay in that order, and a variant's values apply after provider and model values) and the OpenAI Chat Completions reference (search results: `seed` is an integer asking the system to sample deterministically on a best-effort basis, determinism is not guaranteed, and the field is beta/deprecated there — so it stays opt-in only). Now a whole number in 0..2147483647 (the standing bound every surface here validates against; seed 0 is a real seed) parses at provider and model level from trusted/user layers only — v2 `settings.seed` and v1 `options.seed` at both levels, a usable settings value winning over the v1 spelling — merging field-for-field across trusted layers, carried through `boc import` as native `seed` (provider entry and model metadata; hand-edited Experiential Labs or out-of-range values are inspection errors), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `7` with model `42` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills `seed` only when the turn set none: model wins over provider, and explicit flag/config/agent/command/selected-variant sampling and a configured `body.seed` all win over both, so agent steps, subagent children, titles and summaries inherit the same default. Honest limits: unset sends nothing, so existing requests are byte-identical and the endpoint samples as it would have; a fixed seed asks for reproducibility, it does not guarantee identical replies, and an endpoint without seed support may ignore the field or reject the request, which is why it is never sent unasked; an unusable, fractional, negative or out-of-range value warns by field name un-echoed and overrides nothing; a project provider entry stays ignored whole, so a checkout cannot pin how a turn samples; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs seed warns and never applies (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/seed.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming `1` is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first: Cargo 908 (903 unit, 116 CLI + 787 core, + 5 E2E, 3 ignored LSP + 1 doc), DEMO check-ui 3512 and parity 16/24/4 with 330 screenshots matched round 334 exactly; the UI suite measured 1710/1710 on this VM, not the 1715 round 334 recorded, and that gap is stated rather than papered over. Validation: Cargo 911 passed (906 unit: 116 CLI + 790 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1715/1715, DEMO check-ui 3515 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 331 screenshots valid. Transients: one bulk anchored edit also matched sampling-parameter literals that already carried a seed and duplicated the field there, caught by the compiler and removed before any test ran; no validation failures remained. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 334

- **Top-k / min-p defaults apply — provider/model `settings.topK` / `settings.minP` sent as Chat `top_k` / `min_p`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the turn-level controls already worked (`--top-k` / `--min-p`, native top-level config, agent `options.topK` / `options.minP`, and a selected declared variant's settings), but provider- or model-level topK/minP warned as not applied, so a trusted config for an endpoint/model that wants a narrower candidate pool or a relative-probability floor could not set those defaults once. Verified 2026-12-18 against OpenCode's public Models documentation (search results: provider, model and selected-variant settings overlay in that order, and a variant's values apply after provider and model values) and public OpenAI-compatible Chat references (search results: `top_k` is an integer candidate-pool size and `min_p` a number in 0..1 dropping tokens below that fraction of the top token's probability; both are provider-specific extensions, not OpenAI spec fields, so they stay opt-in only). Now a whole number in 1..1000 for topK and a finite number above 0 and at most 1 for minP parse at provider and model level from trusted/user layers only — v2 `settings.topK` / `settings.minP` and v1 `options.topK` / `options.minP` at both levels, a usable settings value winning over the v1 spelling field-for-field — merging field-for-field across trusted layers, carried through `boc import` as native `top_k` / `min_p` (provider entry and model metadata; hand-edited Experiential Labs or out-of-range values are inspection errors), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `40` / `0.05` with model `20` / `0.1` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills each field only when the turn set none (minP in shortest-display form like the turn min-p): model wins over provider field-for-field, and explicit flag/config/agent/command/selected-variant sampling and configured `body.top_k` / `body.min_p` all win over both, so agent steps, subagent children, titles and summaries inherit the same defaults. Honest limits: unset sends nothing, so existing requests are byte-identical and the endpoint's own default stands; zero for either field is refused rather than sent (endpoints disagree on whether it disables the pool/floor, which unset already spells), and an unusable, fractional-topK or out-of-range value warns by field name un-echoed and overrides nothing; a project provider entry stays ignored whole, so a checkout cannot change how a turn samples; a strict endpoint may reject `top_k`/`min_p` outright, which is why they are never sent unasked; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs topK/minP warn and never apply (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/top-k-min-p.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming `1` / `0.9` is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 333 exactly (Cargo 905: 900 unit, 116 CLI + 784 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1710/1710; DEMO check-ui 3507; parity 16/24/4; 329 screenshots valid). Validation: Cargo 908 passed (903 unit: 116 CLI + 787 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1715/1715, DEMO check-ui 3512 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 330 screenshots valid. Transients: one anchored edit script stopped before writing anything on a non-unique anchor and was corrected and rerun; no validation failures remained. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 333

- **Penalties default applies — provider/model `settings.frequencyPenalty` / `settings.presencePenalty` sent as Chat `frequency_penalty` / `presence_penalty`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the turn-level controls already worked (`--frequency-penalty` / `--presence-penalty`, native top-level config, agent `options.frequencyPenalty` / `options.presencePenalty`, and a selected declared variant's settings), but provider- or model-level penalties warned as not applied, so a trusted config for an endpoint/model that repeats itself could not set the repetition defaults once. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: provider, model and selected-variant settings overlay in that order, and a variant's values apply after provider and model values) and the OpenAI Chat Completions reference (search results: `frequency_penalty` and `presence_penalty` are each a number between -2.0 and 2.0, positive values penalising repetition). Now a finite number in -2..2 parses at provider and model level from trusted/user layers only — v2 `settings.frequencyPenalty` / `settings.presencePenalty` and v1 `options.frequencyPenalty` / `options.presencePenalty` at both levels, a usable settings value winning over the v1 spelling field-for-field — merging field-for-field across trusted layers, carried through `boc import` as native `frequency_penalty` / `presence_penalty` (provider entry and model metadata; hand-edited Experiential Labs or out-of-range values are inspection errors), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `0.4` / `0.3` with model `0.6` / `-0.2` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills each penalty only when the turn set none, in shortest-display form like the turn penalty: model wins over provider field-for-field (a model zero is a real override, not unset), and explicit flag/config/agent/command/selected-variant sampling and configured `body.frequency_penalty` / `body.presence_penalty` all win over both, so agent steps, subagent children, titles and summaries inherit the same defaults. Honest limits: unset sends nothing, so existing requests are byte-identical and the endpoint's own default stands; an unusable or out-of-range value warns by field name un-echoed and overrides nothing; a project provider entry stays ignored whole, so a checkout cannot change how a turn samples; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs penalties warn and never apply (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/penalties.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming `-1.5` is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 332 exactly (Cargo 902: 897 unit, 116 CLI + 781 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1706/1706; DEMO check-ui 3502; parity 16/24/4; 328 screenshots valid). Validation: Cargo 905 passed (900 unit: 116 CLI + 784 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1710/1710, DEMO check-ui 3507 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 329 screenshots valid. Transients: the first provider test expected the exact f32 expansion on the wire; the default fill now uses the same shortest-display form as the turn penalty, so `0.6` sends as `0.6`. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 332

- **Top-p default applies — provider/model `settings.topP` sent as Chat `top_p`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the turn-level controls already worked (`--top-p`, native top-level config, agent `top_p`, and a selected declared variant's `settings.topP`), but a provider- or model-level `topP` warned as not applied, so a trusted config for an endpoint/model that wants a narrower or wider nucleus default could not set it once. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: provider, model and selected-variant settings overlay in that order, and a variant's values apply after provider and model values) and its public Migrate-from-V1 documentation (top_p is set on a model variant rather than an agent `request.body`, which is not sent); the standing OpenAI-compatible top-p range here is 0–1. Now a finite number in 0–1 parses at provider and model level from trusted/user layers only — v2 `settings.topP` and v1 `options.topP` at both levels, a usable settings value winning over the v1 spelling — merging field-for-field across trusted layers, carried through `boc import` as native `top_p` (provider entry and model metadata; hand-edited Experiential Labs or out-of-range values are inspection errors), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `0.9` with model `0.95` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills `top_p` only when the turn set none: model wins over provider, and explicit flag/config/agent/command/selected-variant sampling and a configured `body.top_p` all win over both, so agent steps, subagent children, titles and summaries inherit the same default. Honest limits: unset sends nothing, so existing requests are byte-identical and the endpoint's own default stands; an unusable or out-of-range value warns by field name un-echoed and overrides nothing; a project provider entry stays ignored whole, so a checkout cannot change how a turn samples; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs topP warns and never applies (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/top-p.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming `0.1` is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 331 exactly (Cargo 899: 894 unit, 116 CLI + 778 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1702/1702; DEMO check-ui 3499; parity 16/24/4; 327 screenshots valid). Validation: Cargo 902 passed (897 unit: 116 CLI + 781 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1706/1706, DEMO check-ui 3502 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 328 screenshots valid. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 331

- **Temperature default applies — provider/model `settings.temperature` sent as Chat `temperature`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the turn-level controls already worked (`--temperature`, native top-level config, agent `temperature`, and a selected declared variant's `settings.temperature`), but a provider- or model-level `temperature` warned as not applied, so a trusted config for an endpoint/model that wants a cooler or warmer default could not set it once. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: provider, model and selected-variant settings overlay in that order, and a variant's values apply after provider and model values) and its public Migrate-from-V1 documentation (temperature is set on a model variant rather than an agent `request.body`, which is not sent); the standing OpenAI-compatible temperature range here is 0–2. Now a finite number in 0–2 parses at provider and model level from trusted/user layers only — v2 `settings.temperature` and v1 `options.temperature` at both levels, a usable settings value winning over the v1 spelling — merging field-for-field across trusted layers, carried through `boc import` as native `temperature` (provider entry and model metadata; hand-edited Experiential Labs or out-of-range values are inspection errors), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `0.7` with model `0.2` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills `temperature` only when the turn set none: model wins over provider, and explicit flag/config/agent/command/selected-variant sampling and a configured `body.temperature` all win over both, so agent steps, subagent children, titles and summaries inherit the same default. Honest limits: unset sends nothing, so existing requests are byte-identical and the endpoint's own default stands; `capabilities.temperature: false` withholding is not resurrected; an unusable or out-of-range value warns by field name un-echoed and overrides nothing; a project provider entry stays ignored whole, so a checkout cannot change how a turn samples; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs temperature warns and never applies (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/temperature.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming `1.5` is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 330 exactly (Cargo 896: 891 unit, 116 CLI + 775 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1698/1698; DEMO check-ui 3496; parity 16/24/4; 326 screenshots). Validation: Cargo 899 passed (894 unit: 116 CLI + 778 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1702/1702, DEMO check-ui 3499 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean, shell rustfmt-checked (edition 2021), 327 screenshots valid. Tauri shell remains uncompiled on this VM (webkit/gtk missing) — desktop behaviour is DEMO/UI-tested and shell-code-reviewed, not shell-compiled. Nothing was published, signed, applied for, enabled, dispatched or sent, and nothing was run on Nibal's PC; the prepared manual unsigned secret-free `windows-build` workflow remains not proven and blocked on his explicit publish go, Actions enablement and dispatch, SignPath free SignPath.io/Foundation remains prepared not applied, and Microsoft Store remains the second channel.

## Closed in round 330

- **Parallel tool calls default applies — provider/model `settings.parallelToolCalls` sent as Chat `parallel_tool_calls`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the turn-level controls already worked (`--parallel-tool-calls`, native top-level config, agent `options.parallelToolCalls`, and a selected declared variant), but a provider- or model-level `parallelToolCalls` warned as not applied, so a trusted config for an endpoint that mishandles parallel tool calls could not set the default once. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: provider, model and selected-variant settings overlay in that order) and its public Chat lowering behaviour (typed options lowered to `parallel_tool_calls`, withheld when no tools are active), plus the OpenAI Chat reference (`parallel_tool_calls` is a boolean controlling whether multiple tool calls may be emitted in one completion). Now a boolean parses at provider and model level from trusted/user layers only — v2 `settings.parallelToolCalls` and v1 `options.parallelToolCalls` at both levels, a usable settings value winning over the v1 spelling — merging field-for-field across trusted layers, carried through `boc import` as native `parallel_tool_calls` (provider entry and model metadata; a hand-edited Experiential Labs value is an inspection error), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `true` with model `false` winning, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client fills `parallel_tool_calls` only when the turn set none and tools are actually present in the final body: model wins over provider, and explicit flag/config/agent/command/selected-variant sampling wins over both. Honest limits: unset sends nothing, so existing requests are byte-identical; no-tools calls (title/small/summary/compaction shapes) send nothing; `capabilities.tools: false` withholding is not resurrected; a configured `body.parallel_tool_calls` stays a reserved body key, never a back door; an unusable non-boolean value warns by field name un-echoed and overrides nothing; a project provider entry stays ignored whole, so a checkout cannot change tool behaviour; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs parallelToolCalls warns and never applies (exact free identity `deepseek-v4.1-flash-1214-uncensored:free`, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped, own key never bundled or printed). Screenshot `docs/screenshots/parallel-tool-calls.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming a value is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 329 exactly (Cargo 893: 888 unit, 116 CLI + 772 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1694/1694; DEMO check-ui 3493; parity 16/24/4; 325 screenshots). Validation: Cargo 896 passed (891 unit: 116 CLI + 775 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1698/1698, DEMO check-ui 3496 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean, shell rustfmt-checked (edition 2021), 326 screenshots valid. Tauri shell remains uncompiled on this VM (webkit/gtk missing) — desktop behaviour is DEMO/UI-tested and shell-code-reviewed, not shell-compiled. Nothing was published, signed, applied for, enabled, dispatched or sent, and nothing was run on Nibal's PC; the prepared manual unsigned secret-free `windows-build` workflow remains not proven and blocked on his explicit publish go, Actions enablement and dispatch, SignPath free SignPath.io/Foundation remains prepared not applied, and Microsoft Store remains the second channel.

## Closed in round 329

- **Service tier applies — provider/model/variant `settings.serviceTier` sent as Chat `service_tier`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): `serviceTier` warned as not applied at provider, model and variant level, so a trusted config naming a processing tier (a cheaper flexible lane, or a priority lane for latency) silently sent no tier at all. Verified 2026-12-18 against OpenCode's public Models documentation (page text read: provider, model and variant settings overlay in that order) and the OpenAI Chat Completions reference (search results: `service_tier` accepts `auto`, `default`, `flex`, `scale`, `priority` and `fast`, unset behaves as `auto`, and `fast` is reported back as `priority`). Now a usable exact-lowercase tier parses at provider, model and selected-variant level from trusted/user layers only — v2 `settings.serviceTier` and v1 `options.serviceTier` at provider/model level (a usable settings value wins over the v1 spelling), v2 variant `settings.serviceTier` and the v1 variant-object `serviceTier` — merging field-for-field across trusted layers, carried through `boc import` as native `service_tier` (provider, model metadata and variant alike; hand-edited unusable native values are inspection errors), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO stages provider `flex`, model `priority` and variant `fast`, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). The shared OpenAI-Chat client sends the most specific tier (selected variant over model over provider) as `service_tier` on chat/stream requests, keyed by the exact model and variant the request names, so agent steps and children selecting that variant carry it and other models or variants do not. Honest limits: unset sends no `service_tier`, so existing requests are byte-identical and the endpoint's own `auto` behaviour stands; a configured `body.service_tier` wins over the settings-derived tier; `fast` is sent as written and never remapped, so the endpoint may serve or report it as `priority`; a tier can change turn cost and speed and endpoint support is not guaranteed — this client sends the field and claims nothing about the tier actually served; because a tier can raise billing there is deliberately no agent option for it, and a project provider entry stays ignored whole, so a checkout or a project agent cannot raise turn cost; an unusable value warns by field name un-echoed and overrides nothing; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; warming enabled remains carried and warned with no billed warming request sent, `websocket` transport still falls back to HTTP, native compaction still falls back to the local summary, and zstd request encoding remains a stored frame; and Experiential Labs serviceTier warns and never applies (exact free identity, context 655360, output 128000, low/high/max only; headers ride except `Content-Encoding`, body never reshaped). Screenshot `docs/screenshots/service-tier.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme; the fixture's project checkout naming `priority` is shown ignored), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first and matched round 328 exactly (Cargo 889: 884 unit, 116 CLI + 768 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1690/1690; DEMO check-ui 3490; parity 16/24/4; 324 screenshots valid). Validation: Cargo 893 passed (888 unit: 116 CLI + 772 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1694/1694, DEMO check-ui 3493 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 325 screenshots valid in both trees. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 328

- **Model family grouping applies — related models sit together** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): `family`/`releaseDate` were carried and listed (round 327) but not a picker grouping, so related models from a trusted config stayed scattered through the listing in declaration order. Verified against OpenCode's public Providers documentation (page text read 2026-12-18: `family` is the "Model family used for grouping related models", `releaseDate` is `YYYY-MM-DD` or `YYYY-MM`; no listing order for the date is stated, so none is invented). Now the declared family and release date ride the catalog entry (`ModelInfo.family`/`release_date`) and `group_models_by_family` groups a provider's offered models by family — groups in first-appearance order, original order inside a group, an undeclared model keeping its own place — in the resolved listing, live `GET /models` discovery, and the shell's live-plus-configured merge. `boc models` prints a `family <name>:` heading with its members indented under it and the release date beside each model, JSON carries per-model `family`/`release_date` plus machine-readable `model_families`, help names the grouping, the desktop picker optgroups by provider then family (`Provider — family`), `/model status` names a usable family/releaseDate, and Settings states the semantics (DEMO stages two family members around a placeholder, labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). Honest limits: grouping is presentation only — selection, defaults, requests and billing are unchanged, a saved/default selection still wins exactly as before, and there is no release-date sort; a declared non-chat family member stays out of the offered group and labelled not offered (round 327); `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; and Experiential Labs metadata warns and never applies, so it is never grouped or retyped (exact free identity, context 655360, output 128000, low/high/max only; headers ride, body never reshaped). Screenshot `docs/screenshots/model-family.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png`, `docs/screenshots/settings.png` and `docs/screenshots/model-status.png` were regenerated for the DEMO labels. Baseline verified first: Cargo 888, DEMO check-ui 3488, parity 16/24/4 and 323 screenshots matched round 327, but the UI suite actually held 1686 tests with one stale metadata-label needle failing (1685 passing), not the claimed 1689/1689 — the needle is fixed here and four family tests added. Validation: Cargo 889 passed (884 unit: 116 CLI + 768 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1690/1690, DEMO check-ui 3490 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 324 screenshots valid in both trees. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 327

- **Model family/type/releaseDate apply — only chat models are offered** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): `family`/`releaseDate` warned as not applied and a declared non-chat `type` warned while staying selectable as chat, so an embedding/image/transcription model in a trusted config could be picked for a session and sent a chat request it cannot answer. Verified against OpenCode's public Providers and Models documentation (page text read 2026-12-18: `family` groups related models, `type` is what the model produces — `chat`, `decision`, `image`, `video`, `realtime`, `embedding` or `transcription`, defaulting to `chat`, with only chat models offered for sessions — and `releaseDate` is `YYYY-MM-DD` or `YYYY-MM`). Now all three parse in the shared metadata parser from trusted/user layers only (a project provider entry stays ignored whole, so a checkout cannot hide or retype a model; a higher trusted layer retypes field-for-field, omission keeps the lower value), are carried through `boc import` inside native `model_metadata` (`model_type`/`release_date`), and are named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO-labelled staging persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). A declared non-chat type leaves chat selection everywhere it could be offered — built-in, configured, alias and metadata-only entries and live `GET /models` discovery alike — while its metadata label still names it `type embedding (not offered for chat)`, and a chat request naming it refuses pre-send in the shared client, so agent steps, subagent children, titles and summaries inherit the refusal and nothing is contacted or billed. Honest limits: undeclared defaults to chat, so existing configs and requests are unchanged; only the exact lowercase types ride, so a capitalised/unknown type, an unusable family, or a non-calendar date warns by field name un-echoed and guesses neither chat nor non-chat; family/releaseDate are carried and listed, not a picker grouping or sort; `capabilities.freeform`, `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; hand-edited unusable native values are inspection errors; and Experiential Labs metadata warns and never applies (exact free identity, context 655360, output 128000, low/high/max only; headers ride, body never reshaped). Screenshot `docs/screenshots/model-type.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png` and `docs/screenshots/settings.png` were regenerated for the DEMO labels. Baseline verified first and matched round 326 exactly (Cargo 885: 880 unit, 116 CLI + 764 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1686/1686; DEMO check-ui 3485; parity 16/24/4; 322 screenshots valid). Validation: Cargo 888 passed (883 unit: 116 CLI + 767 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1689/1689, DEMO check-ui 3488 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 323 screenshots valid in both trees. Transients: the first DEMO run caught the Settings metadata-label filter dropping a family/type-only label (allowlist widened) and one DEMO check expectation needed the joined non-chat label; both fixed and rerun clean. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 326

- **Cache warming named honestly — top-level `warming` and provider/model `settings.cache.warming`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): top-level `warming` was silently ignored and `settings.cache.warming` warned as a generic not-applied key, so a config that enabled OpenCode's prompt-cache warming (or explicitly disabled it per model) got no honest answer about whether billed warming requests would run. Verified against OpenCode's public Warming, Config and Models documentation (page text read 2026-12-18: warming is disabled by default, `true` or an object with `prompt`/`interval`/`duration` sends periodic real model requests that consume tokens, incur costs and count against rate limits, `interval` defaults to `"auto"` at 90% of the model's `cache.ttl` or every four minutes, durations must be finite and positive with interval shorter than duration, a model `settings.cache.warming` overrides the provider setting which overrides the top level, provider/model objects take the same values except `prompt`, and `false` disables it explicitly). Now `false`/`true`/object parses at top level and provider/model level from trusted/user layers only (a project provider entry stays ignored whole and a project top-level value may only disable warming, so a checkout cannot trigger billed requests; a variant spelling warns as not applied, since warming is top-level/provider/model in OpenCode), merging with a higher trusted layer replacing the top-level and provider values and the model value winning over provider over top-level, carried through `boc import` (top-level raw minus its `prompt`, provider native `cache_warming`, model inside native `model_metadata`), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO-labelled staging persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). Honest limits: `false` applies exactly, because no warming is this client's standing behaviour, so unset/`false` requests and sessions are unchanged; an enabled value is carried and listed as `enabled (not applied — no warming requests sent)` with any usable interval/duration and a warning at config load and on inspection — warming requests are billed and parked, so none is sent, no cache is kept warm by this client, and warming is never claimed; the object `prompt` text is never stored or echoed (dropped on import, presence-only at the top level, refused by name at provider/model level); any other shape or value, an unusable duration, or an explicit interval not shorter than its duration warns by field name un-echoed and overrides nothing; hand-edited unusable native values are inspection errors; `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; and Experiential Labs warming warns and never applies (exact free identity, context 655360, output 128000, low/high/max only; headers ride, body never reshaped). Screenshot `docs/screenshots/cache-warming.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png` and `docs/screenshots/settings.png` were regenerated for the DEMO labels. Baseline verified first and matched round 325 exactly (Cargo 881: 876 unit, 116 CLI + 760 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1683/1683; DEMO check-ui 3483; parity 16/24/4; 321 screenshots valid). Validation: Cargo 885 passed (880 unit: 116 CLI + 764 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1686/1686, DEMO check-ui 3485 executed checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 322 screenshots valid in both trees. Transients: the first full run caught a clippy identical-branch in the new provider test, the dry-run merged-line expectation needed the new warming field, and one DEMO check expectation needed the model warming label; all fixed and rerun clean. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 325

- **Compaction type applies — provider/model `settings.compaction.type`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): `settings.compaction` warned as a generic not-applied settings key, so a config that chose OpenCode's summary compaction (or asked for provider-native compaction) got no honest answer about which kind of compaction would actually run. Verified against OpenCode's public Config and Compaction documentation (page text read 2026-12-18: provider or model `settings.compaction: {type: "native" | "summary"}` selects the compaction policy, a model setting overrides the provider setting, local summaries stay the default, `summary` is OpenCode's own summary compaction, and `native` sends the conversation to a provider compaction endpoint — supported for OpenAI Responses models, varying by deployment/model). Now exact lowercase `summary`/`native` parses at provider and model level from trusted/user layers only (a project provider entry stays ignored whole, so a checkout cannot choose how history is compacted or trigger a provider request; a variant spelling warns as not applied, since the policy is provider/model in OpenCode), merging with a higher trusted layer replacing the provider type and the model type winning over the provider type, carried through `boc import` (provider native `compaction_type`, model inside native `model_metadata`), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO-labelled staging persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). Honest limits: `summary` applies exactly, because local summary compaction is this client's only kind, so unset/`summary` compaction is unchanged; `native` is carried and listed as `native (falls back to summary)` with a warning at config load and on inspection — this OpenAI-Chat client has no Responses/native compaction endpoint, so compaction falls back to the local summary, no provider compaction endpoint is contacted, no billed compaction request is sent, and native compaction is never claimed; any other shape or value (including a capitalised spelling, a missing `type`, or unknown sibling keys) warns by field name un-echoed and applies nothing; hand-edited unusable native values are inspection errors; `settings.cache.warming` (parked, billed), `reasoningSummary`/`include` (Responses-API fields), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; and Experiential Labs compaction warns and never applies (exact free identity, context 655360, output 128000, low/high/max only; headers ride, body never reshaped). Screenshot `docs/screenshots/compaction-type.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme), and `docs/screenshots/merged-config.png` was regenerated for the DEMO labels. Baseline verified first and matched round 324 exactly (Cargo 877: 872 unit, 116 CLI + 756 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1680/1680; DEMO check-ui 3478; parity 16/24/4; 320 screenshots valid). Validation: Cargo 881 passed (876 unit: 116 CLI + 760 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1683/1683, DEMO check-ui 3483 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 321 screenshots valid. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 324

- **Provider transport applies — provider `settings.transport`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): `settings.transport` warned as a generic not-applied settings key, so a config that pinned a provider to HTTP (or asked for the session WebSocket) got no honest answer about which transport its requests actually used. Verified against OpenCode's public Providers and Config documentation (page text read 2026-12-18: provider `settings.transport: "websocket"` enables the session WebSocket, `"http"` disables it, and `"websocket"` on a route without a WebSocket channel logs a warning and falls back to HTTP). Now exact lowercase `http`/`websocket` parses at provider level only (provider-wide, like the timeouts; a model/variant spelling still warns as not applied) from trusted/user layers only (a project provider entry stays ignored whole, so a checkout cannot change how requests leave the machine), merging with a higher trusted layer replacing it, carried through `boc import` (provider native `transport`), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO-labelled staging persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). Honest limits: `http` applies exactly and unset/`http` requests stay byte-identical, because HTTP is this client's only transport; `websocket` is carried and listed as `websocket (falls back to HTTP)` with a warning at config load and on inspection — this OpenAI-Chat client has no WebSocket channel for any route, so it falls back to HTTP exactly as OpenCode states for such routes, and a WebSocket is never claimed; any other value (including a capitalised spelling) warns by field name un-echoed and applies nothing; hand-edited unusable native values are inspection errors; and Experiential Labs transport warns and never applies (exact free identity, context 655360, output 128000, low/high/max only; headers ride, body never reshaped). Screenshot `docs/screenshots/transport.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png` and `docs/screenshots/settings.png` were regenerated for the DEMO labels. Baseline verified first and matched round 323 exactly (Cargo 874: 869 unit, 116 CLI + 753 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1677/1677; DEMO check-ui 3475; parity 16/24/4; 319 screenshots valid). Validation: Cargo 877 passed (872 unit: 116 CLI + 756 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1680/1680, DEMO check-ui 3478 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 320 screenshots valid. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 323

- **Request encoding applies — provider/model/variant `settings.encoding`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): `settings.encoding` warned as not applied at provider level and was dropped at model/variant level, so an endpoint that decodes compressed request bodies still received plain JSON from the config the user already had. Verified against OpenCode's public Providers documentation (page text read 2026-12-18: `settings.encoding` compresses HTTP request bodies with `"zstd"` or `"gzip"`, or sends plain JSON with `"none"`; it may be set on the provider, model or variant and the most specific value wins; only enable an encoding the endpoint decodes; WebSocket messages are unaffected). Now exact lowercase `none`/`gzip`/`zstd` parses at provider, model and selected-variant level from trusted/user layers only (a project provider entry stays ignored whole, so a checkout cannot change how bodies leave the machine), merging with the most specific value winning — including a model/variant `none` turning a provider encoding back off — carried through `boc import` (provider native `encoding`, model inside native `model_metadata`, variant native `encoding`), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO-labelled staging persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). On the wire, in the shared client so agent steps, subagent children, titles and summaries inherit it: chat and streaming chat encode the JSON body once (retries clone the wire bytes) and send `Content-Encoding` to match, while `GET /models` has no body and is unaffected; a configured `Content-Encoding` header is now refused by name because the client owns that header. Honest limits: unset or `none` sends plain JSON byte-identical to before with no `Content-Encoding` header; `gzip` really compresses (std-only fixed-Huffman DEFLATE with hash-chain LZ77, round-tripped through the system gzip decoder in validation); `zstd` sends a valid zstd frame with raw/stored blocks, which satisfies endpoints requiring zstd framing but does not shrink the body in this build — that limit is stated in help, Settings semantics and the screenshot, and zstd is never claimed as compression here; any other value (including a capitalised spelling) warns by field name un-echoed and applies nothing; v1 `options.encoding` is not a documented spelling and still warns; catalog encodings/variants still do not apply; hand-edited unusable native values are inspection errors; and Experiential Labs encoding warns and never applies (exact free identity, context 655360, output 128000, low/high/max only; headers ride, body never reshaped). Screenshot `docs/screenshots/encoding.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme), and `docs/screenshots/merged-config.png`, `docs/screenshots/custom-provider.png` and `docs/screenshots/settings.png` were regenerated for the DEMO labels. Baseline verified first and matched round 322 exactly (Cargo 870: 865 unit, 116 CLI + 749 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1674/1674; DEMO check-ui 3472; parity 16/24/4; 318 screenshots valid). Validation: Cargo 874 passed (869 unit: 116 CLI + 753 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1677/1677, DEMO check-ui 3475 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 319 screenshots valid. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 322

- **Model reasoning default, V1 spelling — model `options.reasoningEffort` applies** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): provider `options.reasoningEffort` and model `settings.reasoningEffort` already applied (round 320), and model `options.textVerbosity` applied (round 321), but the documented V1 model `options.reasoningEffort` still warned as not applied, so a V1 config pinning a model's reasoning level silently did nothing. Verified against OpenCode's public Models documentation (search-result page text read 2026-12-18: V1 documents model `options: {reasoningEffort: "high", textVerbosity: "low", reasoningSummary: "auto", include: [...]}`); `reasoningSummary`/`include` were checked too and stay warn-only, because they are Responses-API fields with no Chat Completions counterpart this client can send honestly. Now the model options level parses in the shared metadata parser from trusted/user layers only (a project provider entry stays ignored whole; a usable V2 `settings.reasoningEffort` wins over it, an unusable settings level warns un-echoed and leaves the options level standing), merges through the merged config, is carried through `boc import` inside native `model_metadata`, and is named in `boc models`/`boc config`, help and Settings semantics (DEMO-labelled, persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). On the wire it is the same default as round 320, in the shared client so agent steps, subagent children, titles and summaries inherit it: it fills `reasoning_effort` only when the turn set none, so flag/config/agent/command/selected-variant sampling and a configured `body.reasoning_effort` (or nested `reasoning` object) all win. Honest limits: unset sends nothing and existing configs stay byte-identical; only the standing minimal/low/medium/high/max levels ride, so `none`, a capitalised level or any other value warns un-echoed instead of being normalised or sent; `options.reasoningSummary`, `options.include` and other model/provider `settings`/`options` keys, `settings.cache.warming` (parked, billed), other-API compatibility fields and `cost.multipliers` (semantics not publicly verified) still warn by name as not applied; catalog reasoning options still do not apply; hand-edited unusable native values are inspection errors; and Experiential Labs reasoningEffort warns and never applies (exact free identity, context 655360, output 128000, low/high/max variants chosen per turn only; headers ride, body never sent). Screenshot `docs/screenshots/model-options-reasoning.png` is real CLI output against a throwaway fixture (assertions first, inspected in the approved near-black theme). Baseline verified first and matched round 321 exactly (Cargo 869: 864 unit, 116 CLI + 748 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1671/1671; parity 16/24/4; 317 screenshots valid; one core test failed on the first baseline run and did not reproduce on rerun). Validation: Cargo 870 passed (865 unit: 116 CLI + 749 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1674/1674, DEMO check-ui 3472 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 318 screenshots valid. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 321

- **Verbosity default applies — provider/model `settings.textVerbosity`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): agent/variant `textVerbosity` already applied, but the provider/model spelling warned as not applied (and the documented v1 model `options.textVerbosity` was dropped silently), so a model pinned to low verbosity silently did nothing and every turn ran at the endpoint default. Verified against OpenCode's public Models documentation (page text read 2026-12-18: V1 documents model `options: {reasoningEffort, textVerbosity: "low", reasoningSummary, include}` and variant `textVerbosity`; V2 provider/model entries carry `settings` package options applied provider first, model second, selected variant last). Now it parses at provider and model level from trusted/user layers only (a project provider entry stays ignored whole; v1 provider/model `options.textVerbosity` reads too and a valid V2 settings value wins over it at each level), merging with the model overriding the provider, carried through `boc import` (provider native `text_verbosity`, model inside native `model_metadata`), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO-labelled staging persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). On the wire, in the shared client so agent steps, subagent children, titles and summaries inherit it: it fills `verbosity` only when the turn set none, so agent/command/selected-variant sampling and a configured `body.verbosity` (or nested `text` object) all win — a default, never an override. Honest limits: unset sends nothing and existing configs stay byte-identical; only the standing low/medium/high levels ride, so `none`, a capitalised level or any other value warns un-echoed instead of being normalised or sent; `settings.reasoningSummary` and other model/provider `settings`/`options` keys, `settings.cache.warming` (parked), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; catalog reasoning options still do not apply; hand-edited unusable native values are inspection errors; and Experiential Labs textVerbosity warns and never applies (exact free identity, context 655360, output 128000, low/high/max variants chosen per turn only; headers ride, body never sent). Screenshot `docs/screenshots/text-verbosity-settings.png` is real CLI output against a throwaway fixture (assertions first, inspected) and `docs/screenshots/merged-config.png` plus `docs/screenshots/custom-provider.png` were regenerated for the DEMO labels. Baseline verified first and matched round 320 exactly (Cargo 866: 861 unit, 116 CLI + 745 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1667/1667; DEMO check-ui 3468; parity 16/24/4; 316 screenshots valid). Validation: Cargo 869 passed (864 unit: 116 CLI + 748 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1671/1671, DEMO check-ui 3471 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 317 screenshots valid. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 320

- **Reasoning default applies — provider/model `settings.reasoningEffort`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): variant `settings.reasoningEffort` already applied, but the provider/model spelling warned as not applied, so the documented per-model default (for example a model pinned to medium) silently did nothing and every turn ran at the endpoint default. Verified against OpenCode's public Models documentation (page text read 2026-12-18: a model entry can carry `settings: {reasoningEffort: "medium"}`, a variant's settings overlay provider then model values, and provider values apply first, model second, selected variant last). Now it parses at provider and model level from trusted/user layers only (a project provider entry stays ignored whole; v1 provider `options.reasoningEffort` reads too and a valid V2 settings value wins over it), merging with the model overriding the provider, carried through `boc import` (provider native `reasoning_effort`, model inside native `model_metadata`), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO-labelled staging persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). On the wire, in the shared client so agent steps, subagent children, titles and summaries inherit it: it fills `reasoning_effort` only when the turn set none, so flag/config/agent/command/selected-variant sampling and a configured `body.reasoning_effort` (or nested `reasoning` object) all win — a default, never an override. Honest limits: unset sends nothing and existing configs stay byte-identical; only the standing minimal/low/medium/high/max levels ride, so `none`, a capitalised level or any other value warns un-echoed instead of being normalised or sent; `settings.reasoningSummary` and other model/provider `settings` keys, `settings.cache.warming` (parked), other-API compatibility fields and `cost.multipliers` still warn by name as not applied; catalog reasoning options still do not apply; hand-edited unusable native values are inspection errors; and Experiential Labs reasoningEffort warns and never applies (exact free identity, context 655360, output 128000, low/high/max variants chosen per turn only; headers ride, body never sent). Screenshot `docs/screenshots/reasoning-effort-settings.png` is real CLI output against a throwaway fixture (assertions first, inspected) and `docs/screenshots/merged-config.png` plus `docs/screenshots/custom-provider.png` were regenerated for the DEMO labels. Baseline verified first and matched round 319 exactly (Cargo 863: 858 unit, 116 CLI + 742 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1663/1663; DEMO check-ui 3465; parity 16/24/4; 315 screenshots valid). Validation: Cargo 866 passed (861 unit: 116 CLI + 745 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1667/1667, DEMO check-ui 3468 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 316 screenshots valid. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 319

- **Cache lifetime applies — provider/model/variant `settings.cache.ttl`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): `settings.cache` was warned as not applied at provider level and dropped silently at model level, so a prompt cache that should live an hour (or a day) kept the endpoint's short default and long pauses repaid the full prefix, from the config the user already had. Verified against OpenCode's public Models documentation (page text read 2026-12-18: no cache lifetime is sent by default; `settings.cache.ttl` on a provider or model requests one, a model setting overrides the provider setting, `ttl` is a number plus `ms`/`s`/`m`/`h`/`d` sent as given, and on OpenAI Chat `24h` goes to `prompt_cache_retention` while other values go to `prompt_cache_options.ttl`; variant `settings` overlay provider then model values). Now it parses at provider, model and selected-variant level from trusted/user layers only (a project provider entry stays ignored whole), merging with the model overriding the provider and the selected variant winning over both, carried through `boc import` (provider native `cache_ttl`, model inside native `model_metadata`, variant native `cache_ttl`), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO-labelled staging persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). On the wire, in the shared client so agent steps, subagent children, titles and summaries inherit it: `24h` is sent as `prompt_cache_retention`, any other usable duration as `prompt_cache_options.ttl`, and a configured `body` field under either spelling wins so the ttl adds nothing. Honest limits: unset sends nothing and existing configs stay byte-identical (endpoint default, as OpenCode's default); the duration shape is bounded to a positive whole number plus unit, so a fractional or zero ttl warns un-echoed instead of riding; `settings.cache.warming` (parked), other model `settings` keys, other-API compatibility fields (`mediaInput`, `requireSignature`, `supportsThinkingBlockBinding`, `supportsEffortUpdates`, `supportsSystemUpdates`) and `cost.multipliers` still warn by name as not applied; no ttl is added to `cacheFormat` markers (the OpenAI-Chat mapping above is the verified one for this client); catalog cache lifetimes/variants still do not apply; hand-edited unusable native values are inspection errors; and Experiential Labs cache ttl warns and never applies (exact free identity, context 655360, output 128000, low/high/max only; headers ride, body never sent). Screenshot `docs/screenshots/cache-ttl.png` is real CLI output against a throwaway fixture (assertions first, inspected) and `docs/screenshots/merged-config.png` was regenerated for the DEMO labels. Baseline verified first and matched round 318 exactly (Cargo 859: 854 unit, 116 CLI + 738 core, + 5 E2E, 3 ignored LSP + 1 doc; UI 1659/1659; DEMO check-ui 3462; parity 16/24/4; 314 screenshots valid). Validation: Cargo 863 passed (858 unit: 116 CLI + 742 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1663/1663, DEMO check-ui 3465 checks, docs site 11 pages, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), 315 screenshots valid. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 318

- **Remaining OpenAI-Chat compatibility fields apply — `cacheFormat` / `requireReasoning` / `requireFinishReason` / `requireAssistantAfterTool` / `supportsPromptCacheKey` / `streamUsage`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 317 applied `reasoningField`/`maxTokensField` and warned the rest as not applied, so Claude through an OpenAI-compatible proxy got no prompt-cache breakpoints, a thinking upstream requiring the reasoning field on every prior assistant message could reject tool continuations, and stream shape quirks could not be configured from the config the user already had. Verified against OpenCode's public Models documentation compatibility table (page text read 2026-12-18: `cacheFormat` anthropic/alibaba marks the last tool definition, system prompt and latest message with ephemeral `cache_control`, alibaba skipping tool definitions; `requireReasoning` sends the reasoning field on every prior assistant message, empty when none; `requireFinishReason` treats a stream ending without one as an incomplete response; `requireAssistantAfterTool` inserts an assistant message between a tool result and the next user message; `supportsPromptCacheKey` gates `prompt_cache_key`; `streamUsage` requests usage via `stream_options.include_usage`). Now all six parse at provider and model level from trusted/user layers only (a project provider entry stays ignored whole), merging field-for-field with the model overriding the provider, carried through `boc import` (provider native `compatibility`, model inside native `model_metadata`), and named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO-labelled staging persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). On the wire, in the shared client so agent steps, subagent children, titles and summaries inherit them: cache markers attach to the last content block (a string content becomes one text part carrying the marker; an assistant tool-call turn with no content block carries none), `requireReasoning: true` puts the declared `reasoningField` (or `reasoning_content` when none is declared) on every prior assistant message, `requireAssistantAfterTool: true` inserts the assistant message, `streamUsage` sets or withholds `stream_options.include_usage` on streamed requests, `supportsPromptCacheKey: false` withholds the `prompt_cache_key` even with `setCacheKey`, and `requireFinishReason: true` makes a stream ending without `finish_reason` a named incomplete-response error. Honest limits/deviations: unset fields keep this client's standing wire byte-identical rather than adopting OpenCode's defaults (no automatic cache markers, `requireReasoning` not implied by `reasoningField`, a missing `finish_reason` still accepted, `supportsPromptCacheKey: true` alone does not enable a key — `setCacheKey` stays the opt-in), no cache lifetime is sent (endpoint default, as OpenCode's default), fields read by other APIs (`mediaInput`, `requireSignature`, `supportsThinkingBlockBinding`, …) and `cost.multipliers` still warn by name as not applied, catalog compatibility/variants still do not apply, junk values drop un-echoed, hand-edited unusable native values are inspection errors, and Experiential Labs compatibility warns and never applies (exact free identity, context 655360, output 128000, low/high/max only; headers ride, body never sent). Screenshot `docs/screenshots/model-compatibility.png` is real CLI output against a throwaway fixture (regenerated and inspected) and `docs/screenshots/merged-config.png` was regenerated for the DEMO label. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven — the manual unsigned secret-free `windows-build` workflow is not proven until publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 317

- **Model compatibility applies — provider/model `compatibility.reasoningField` + `compatibility.maxTokensField`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): `compatibility` was warned as not applied at both levels, so a gateway whose reasoning arrives under a provider-specific field lost it, prior reasoning was never restored, and a model requiring `max_completion_tokens` got `max_tokens`. Now the provider value applies to every model and the model's own overrides field-for-field (OpenCode Models docs, read 2026-12-18): streamed and non-streamed reasoning is read from the declared field (standing `reasoning_content`/`reasoning`/`reasoning_text` fallback kept), prior assistant reasoning is restored under exactly that field, and a stated output cap is sent as the declared field — the turn's cap beats a configured body default under the other spelling, and an unstated cap stays unstated. Trusted/user layers only, merging field-for-field, carried through `boc import` (provider native `compatibility`, model inside native `model_metadata`), named in `boc models`/`boc config` text+JSON, import JSON, help, shell DTO and Settings (DEMO-labelled staging persists nothing). Other compatibility fields (`cacheFormat`, `requireReasoning`, `mediaInput`, …) warn by name as not applied — their semantics were not verified, so they are not guessed; `cost.multipliers` likewise still warns. Junk/structural field names drop un-echoed, hand-edited unusable native values are inspection errors, project providers stay ignored whole, and Experiential Labs compatibility warns and never applies (exact free identity, 655360/128000, low/high/max kept). Screenshot `docs/screenshots/model-compatibility.png` is real CLI output against a throwaway fixture. Validation: Cargo 858 passed (116 CLI + 737 core + 5 E2E; 3 ignored LSP + 1 doc), UI 1659/1659, DEMO check-ui 3462 checks, docs site 11 pages, clippy/fmt/shell rustfmt clean, 314 screenshots valid. Shell uncompiled on this VM (webkit/gtk missing); Windows proof stays CI prepared, not proven. Nothing published, sent, signed, applied for, enabled, or run on Nibal's PC.

## Closed in round 316

- **Context-tiered pricing applies — `cost.tiers` / `cost.context_over_200k`** (rows 5/6/7/9/40 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 315 priced only the flat band, so a model that charges more above a context size (the long-context rate many catalog models carry) was under-priced on exactly the expensive requests, and its bands warned as not applied. Verified against OpenCode's public Console providers and model-list docs plus the models.dev cost shape (page text read 2026-12-18: Cost Tiers carry input/output/cache-read/cache-write per 1M tokens, a Context tier applies above a context size such as 200K prompt tokens, `cost.tiers[]` pairs flat rates with `tier: {type: "context", size}`, and the v1 `cost.context_over_200k` object is the band above 200000). Now trusted/user layers only (a project provider entry stays ignored whole, so a checkout cannot invent a price band), bands merge as one field per model (a higher trusted layer's band list replaces the lower list whole, omission keeps it, disabled drops it, `context_over_200k` wins its 200000 threshold over a same-size tier, at most 8 bands sorted by threshold), `boc import` carries them, and native `config.json` stores them inside `model_metadata` (known key, round-trips on re-save; a native `model_pricing` override may carry `cost_tiers` too). Pricing applies end-to-end: when a request's prompt tokens exceed a band threshold, the highest exceeded band prices the whole request in usage accounting (agent steps, subagent children, titles, compaction and summary jobs all record through the same pricing), its declared cache rates replace the base cache rates and an undeclared cache rate keeps the base cache/input rule at the band input rate, at-or-below the threshold the base band prices exactly as before, and a base-$0 model with a priced band is no longer reported free (a total-only usage report for it prices as unknown rather than $0). Surfaces: `boc models` text + `--json` (`cost_tiers` per model, band labels in the metadata line), `boc config`/`import`, merged summary in Settings and the custom-provider status (labels validated before showing), the Models.dev catalog listing in CLI and desktop now parses and shows published bands read-only (a catalog entry still prices nothing until its provider is configured), DEMO stages acme `over 180000 in $4/M, out $20/M, cache-read $0.4/M` and a mock catalog band, labelled and persisting nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`. Honest limits/deviations: a band needs usable input and output rates (the catalog schema requires both) or it warns by field and is ignored, values never echoed; band pricing needs declared base input+output pricing (a band alone does not invent the base band); `cost.multipliers` still warns as not applied — its time semantics were not verified from public docs, so no peak-hour price is guessed; bands are never applied to Experiential Labs whatever the config says (standing free identity, display name, context 655360, output 128000, low/high/max only); shell uncompiled on this VM (webkit2gtk/gtk missing) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 315 exactly (Cargo 853: 116 CLI + 732 core + 5 E2E, 3 ignored LSP + 1 doc; UI 1652/1652; DEMO 3457; parity 16/24/4; 312 screenshots). Tests: Cargo 855 (850 unit: 116 CLI + 734 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1655/1655, DEMO check-ui 3459 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshots `docs/screenshots/model-cost-tiers.png` (real CLI `boc models` against a fixture config — base rates plus both bands listed, junk band and multipliers warned un-echoed, Experiential identity kept — regenerated and inspected) and `docs/screenshots/merged-config.png` regenerated (DEMO merged row with the band label); 313 screenshots valid in both trees. Transients: `ModelPricing` lost `Copy` when it gained the band list, so one CLI loop site now borrows instead of moving it, and the first usage-test insert duplicated its `#[test]` attribute, caught by the compiler warning and removed. Nothing published, sent, signed, applied for, enabled, or run on your PC; the manual unsigned secret-free `windows-build` workflow remains prepared, not proven, until your publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only.

## Closed in round 315

- **Model metadata applies — `models.<id>.name`/`limit`/`cost`/`capabilities`** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): those definition fields were silently not read, so a custom/gateway/local model showed its raw id, compacted against the default window, and priced as unknown (or free) whatever the user's config declared. Verified against OpenCode's public Models and Providers docs (page text read 2026-12-18: `name` is the display name; `limit` carries context/input/output token limits and automatic compaction uses `limit.input` capped at `limit.context`; `cost` is input/output/cache pricing per million tokens; `capabilities` carries tools, temperature and input/output media). Now trusted/user layers only (a project provider entry stays ignored whole, so a checkout cannot rename a model, shrink its window, invent a price or strip its tools), merging field-for-field per model (higher layer replaces named fields, keeps the rest, omission removes nothing, disabled drops), `boc import` carries map/array forms, and native `config.json` stores them as `model_metadata` (known key, round-trips on re-save). Both cost spellings read (v1 flat `cache_read`/`cache_write`, v2 nested `text.input.price`/`text.input.cache.*`/`text.output.price`; flat wins per field) and the v1 `modalities` spelling fills what `capabilities` did not declare. Applied end-to-end: display name and limits land on the catalog entry (picker, `boc models` text/`--json`, live-discovery entries overridden field-for-field, a metadata-only model on a built-in preset becomes selectable, an alias carries exactly its declared values and still inherits nothing from the wire model), compaction measures against `limit.input` capped at `limit.context` in CLI and desktop, pricing uses the declared rates with cache-read/cache-write pricing the reported cache split (no split reported keeps every prompt token at the input rate, the stated upper bound; both rates zero is free, a single rate never invents the other), and the shared client guards the wire keyed by exact model — `capabilities.tools: false` withholds tools/tool_choice/parallel_tool_calls, `temperature: false` withholds the field (including a configured-body default), a stated max_tokens is capped at `limit.output`, and image input is refused before anything is sent when declared input modalities exclude `image`, so agent steps, subagent children, titles and summaries inherit the same guards. Unusable values (out-of-range limits/prices, unknown modalities, unusable names) warn by model + field with values never echoed; `family`/`releaseDate`/`compatibility`/`capabilities.freeform` and non-chat `type` warn as not applied instead of dropping silently. Surfaces: `boc models`/`config`/`import`, merged summary in Settings and the custom-provider status (labels validated before showing), DEMO stages acme `acme-1 (Acme One); context 200000, input 180000, output 32000; cost in $2/M, out $10/M, cache-read $0.2/M, cache-write $2.5/M; tools yes, temperature no, input text+image, output text` and custom `my-model-7b` the same way, labelled and persisting nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`. Honest limits/deviations: no OpenCode fallback assumptions are adopted (an undeclared model keeps unknown context/pricing/capabilities here, not an assumed 200k/32k/tools/image), an unstated max_tokens stays unstated rather than being set to `limit.output`, output modalities are displayed not enforced (this client only asks for text), tiered/context-over pricing and `cost.multipliers` warn as not applied, and metadata is never applied to Experiential Labs whatever the config says (standing free identity, display name, context 655360, output 128000, low/high/max only; `boc models` says so); shell uncompiled on this VM (webkit2gtk/gtk missing) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 314 exactly (Cargo 849: 116 CLI + 728 core + 5 E2E, 3 ignored LSP + 1 doc; UI 1649/1649; DEMO 3454; parity 16/24/4; 311 screenshots). Tests: Cargo 853 (848 unit: 116 CLI + 732 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1652/1652, DEMO check-ui 3457 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshots `docs/screenshots/model-metadata.png` (real CLI `boc models` against a fixture config — name/limits/pricing/capabilities listed, junk and Experiential metadata warned un-echoed, exact free identity kept — regenerated and inspected) and `docs/screenshots/merged-config.png` regenerated (DEMO merged row with the metadata label); 312 screenshots valid in both trees. Transients: the CLI `json!` macro hit its recursion limit twice when the metadata fields were added (models and import payloads), so both entries are now built as maps/extended after the macro; one new config test initially used the wrong inspection entry point and was corrected to the summary helper the existing tests use. Nothing published, sent, signed, applied for, enabled, or run on your PC; the manual unsigned secret-free `windows-build` workflow remains prepared, not proven, until your publish go, Actions enablement and dispatch; SignPath Foundation free route and Microsoft Store second channel remain prepared only.

## Closed in round 314

- **Model ID alias applies — `models.<id>.modelID` sends the wire model** (rows 5/6/7/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against opencode.ai/docs/models, /providers and /config (2026-12-18): the map key is the selectable reference and `modelID` is the ID sent to the provider. The alias stays selectable everywhere (sessions, defaults, variants, usage, pricing key on it); only the request `model` becomes the wire id, exact match, one step, never chained. Trusted/user layers only, higher layer replaces, omission keeps, disabled drops, built-in-preset aliases become selectable with unknown context/pricing, Experiential Labs never remapped, unusable ids warn un-echoed. Limits: no context/pricing inherited from the wire id, no `{env:…}`/`{file:…}` substitution, inner `id` is not a wire spelling, catalog variants still do not apply, package `settings` beyond the sampling allowlist still warn.

## Closed in round 313

- **Per-variant `body`/`headers` apply — `models.<id>.variants[].*` overrides after model values** (rows 5/6/8/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 312 left per-variant overrides not applied because variant identity was not threaded to the per-provider client, so a variant needing its own gateway routing fields or headers could not be configured from the config the user already had. Verified against OpenCode's public Models documentation (page text read 2026-12-18: each variant can contain `settings`, `headers`, and `body`, its values are applied after provider and model values, nested `body` objects are merged, later arrays and scalars replace earlier values, and header names are matched case-insensitively). Now declared variants carry `headers`/`body` from trusted/user layers only (the v2 `variants[]` array and v1 `headers`/`body` sub-objects; a project provider entry stays ignored whole, so a checkout cannot add fields or headers to requests), merging field-for-field across trusted layers like provider/model values (a higher trusted layer replaces the fields it names, keeps the rest, and cannot remove a lower layer's field; a disable on either side replaces the variant whole), `boc import` carries them, and native `config.json` stores them inside `model_variants` (round-trips on re-save; a disabled variant or disabled model drops its overrides). Variant identity is threaded only for the turn or child that selected it: a primary agent's declared variant and a slash command's declared variant select it in CLI and desktop (a declared enabled command variant replaces the agent variant's request overrides while sampling fields still layer), a named subagent child's own declared variant replaces or clears the parent turn's so it cannot leak, and a project agent choosing a variant for a delegated child still tightens only — its body/headers are named not applied and the identity is withheld. The shared client applies the overrides on chat/streaming only, keyed by the exact model and selected variant the request names (the identity itself is never sent): variant `body` deep-merges over provider then model `body` (nested objects merge, scalars/arrays replace, combined map sanitized to the standing 32-field/8-deep/16 KiB bounds) under the turn's own fields, so agent steps and turn-provider compaction summaries for that model and variant carry them and other models or variants do not; variant headers replace same-name provider/model headers case-insensitively and ride chat/stream only (`GET /models` names no model or variant and carries provider headers alone). Body fields naming a sampling control keep the existing variant-overlay route under explicit/agent fields and are not also stored raw, so their precedence does not change. Safety bounds match rounds 311/312: reserved body keys and reserved headers (`Authorization`/`Content-Type`/`Host`/`Content-Length`) are refused at parse, import, inspection and again at send, warned by model, variant and field name with values never echoed; `{env:NAME}` values resolve when a client is built and an unset reference drops the field or header whole. Surfaces: `boc models` text and `--json` (`variant_request` labels and declared-variant labels with request names), `boc config` provider line, `boc import --json`, merged summary in Settings and the custom-provider status (labels validated before showing, values never shown; variant, preset, config and client `Debug` show names only), dry-run and child reports name `body`/`headers` among applied variant fields, DEMO stages acme `acme-1#deep body metadata; headers X-Team` and custom `my-model-7b#deep` the same way, labelled and persisting nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`. CI-readiness: parsing, merging, deep-merge, header replacement and identity threading are pure or OS-independent and are exercised by the prepared Windows CI. Honest limits and deviations: per-variant `settings` beyond the allowlisted sampling overlay still warn as package-specific and are not applied, catalog variants still do not apply, fields merge under the turn rather than replacing same-named turn fields, a generic child inherits the turn provider and therefore its selected variant just as it inherits the turn model and sampling, title and small-model job providers carry no variant identity, variant `body` is never sent to Experiential Labs whatever the config says (the free-route guard; `boc models` says so) while variant headers ride like provider and model headers, the shell is uncompiled on this VM (webkit2gtk/gtk missing) and is DEMO/UI-tested, and **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo, enabling Actions and dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 312 exactly (Cargo 845: 840 unit, 116 CLI and 724 core, plus 5 E2E; UI 1643/1643; DEMO check-ui 3448 executed checks; docs-site clean at 11 pages; parity 16/24/4). Tests: Cargo 847 (842 unit: 116 CLI and 726 core, plus 5 E2E; 3 ignored LSP and 1 doc), UI 1646/1646, DEMO check-ui 3451 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages), all 310 screenshots validated as non-empty PNGs with every referenced screenshot present. Screenshots `docs/screenshots/variant-body-headers.png` (real CLI `boc models` against a fixture config, with per-variant fields listed by name and reserved model/Authorization fields warned un-echoed, regenerated and inspected) and `docs/screenshots/merged-config.png` regenerated (DEMO merged row with per-variant labels). Transient: one new DEMO check needle initially failed because it contained a literal angle-bracket placeholder that the DOM parsed as a tag; the needle was corrected and the full DEMO run then passed clean. Nothing was published, sent, signed or applied for.

## Closed in round 312

- **Per-model `body`/`headers` apply — `models.<id>.*` overrides after provider values** (rows 5/6/8/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 311 left per-model overrides not applied, so a model needing its own gateway routing fields or headers (one model on a provider needing a different `provider` order, a per-model team header) could not be configured from the config the user already had. Verified against OpenCode's public Models/Providers docs (page text read 2026-12-18: provider and model entries can customize requests with `headers` and `body`, provider values first, model second, selected variant last; nested `body` objects are merged, later arrays/scalars replace, header names matched case-insensitively). Now `models.<id>.headers`/`body` merge live from trusted/user layers only (a project provider entry stays ignored whole, so a checkout cannot add fields or headers to requests), field-for-field per model like provider headers/body (a higher trusted layer replaces the fields it names, keeps the rest, and cannot remove a lower layer's field), `boc import` carries them, and native `config.json` stores them as `model_request` (known key, round-trips on re-save; a disabled model drops its overrides). The shared client applies them on chat/streaming only, keyed by the exact model the request names: model `body` deep-merges over provider `body` (nested objects merge, scalars/arrays replace, combined map sanitized to the standing 32-field/8-deep/16 KiB bounds) under the turn's own fields, so agent steps, subagent children, titles and compaction summaries for that model carry them and other models do not; model headers replace same-name provider headers case-insensitively and ride chat/stream only (`GET /models` names no model and carries provider headers alone). Safety bounds match round 311: reserved body keys and reserved headers (`Authorization`/`Content-Type`/`Host`/`Content-Length`) refused at parse, import, inspection and again at send, warned by model + field name with values never echoed; `{env:NAME}` values resolve when a client is built and an unset reference drops the field/header whole. Surfaces: `boc models` text + `--json` (`model_request` labels), `boc config` provider line, `boc import --json`, merged summary in Settings and the custom-provider status (labels validated before showing, values never shown; preset/config/client `Debug` shows names only), DEMO stages acme `acme-1 body metadata; headers X-Team` and custom `my-model-7b` the same way, labelled and persisting nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`. CI-readiness: parsing/merging/deep-merge/header replacement are pure and OS-independent, exercised by the prepared Windows CI. Honest limits/deviations: per-variant `body`/`headers` stay not applied (variant passthrough still refused by name — the client is built per provider and variant identity is not threaded to it, so applying variant fields would need that plumbing, not a guess); per-model `settings` still warn/are not applied as package-specific; fields merge under the turn rather than replacing same-named turn fields; model `body` is never sent to Experiential Labs whatever the config says (free-route guard, `boc models` says so), while model headers ride like provider headers; shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 311 exactly (Cargo 843: 838 unit, 116 CLI + 722 core, + 5 E2E; UI 1640/1640; parity 16/24/4). Tests: Cargo 845 (840 unit: 116 CLI + 724 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1643/1643, DEMO check-ui 3448 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshots `docs/screenshots/model-body-headers.png` (real CLI `boc models` against a fixture config — per-model fields listed by name, reserved model/Authorization warned un-echoed, values absent — regenerated and inspected) and `docs/screenshots/merged-config.png` regenerated (DEMO merged row with per-model labels). Nothing published, sent, signed or applied for.

## Closed in round 310

- **Provider `setCacheKey` applies — a stable `prompt_cache_key` on request** (rows 5/6/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's provider `options.setCacheKey` (native V2 `settings.setCacheKey`) was not applied here — v1 silently, V2 with a not-applied warning — so a provider whose prompt cache needs an explicit key to route same-prefix requests to the same backend never got one from the config the user already had. Verified against OpenCode's public config docs (page text read 2026-12-18: `setCacheKey` — "Ensure a cache key is always set for designated provider", beside the timeout options) and OpenAI's API reference (`prompt_cache_key`, an optional string on chat completions, combined with the prefix hash to improve cache hit rates). Now it merges live from trusted/user layers only (a project provider entry stays ignored whole, so a checkout can neither add nor strip a cache key), a valid V2 `settings` boolean wins over v1 `options` in the same entry, a higher trusted layer replaces it either way, a non-boolean warns by field name with the value never echoed and overrides nothing, `boc import` carries it, and native `config.json` stores it as `set_cache_key` (known key, round-trips on re-save). With `true`, the shared client adds `prompt_cache_key` to chat and streaming bodies — so agent steps, subagent children, titles and compaction summaries all carry it; `GET /models` has no body and never does. The key is derived, never configured or shown: a truncated SHA-256 (`boc-` plus 32 hex chars, under OpenAI's 64-character cap) of the provider id, model, and conversation head (system message + first user message), so turns of one session share a key while different sessions, projects and models do not, and the value reveals nothing the provider does not already receive in the request. Surfaces: `boc models` text + `--json` (`set_cache_key`), `boc config` provider line, `boc import --json`, merged summary in Settings and the custom-provider status (boolean validated before showing), DEMO stages acme/custom `setCacheKey on` labelled and persisting nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`. CI-readiness: parsing/merging/derivation are pure and OS-independent, exercised by the prepared Windows CI. Honest limits/deviations: `false`/absent send no field at all, exactly as before — OpenCode sets a key for designated providers unless disabled, and that default is deliberately not adopted, so existing configs send byte-identical requests and strict endpoints never see an unasked field; OpenCode keys by session id, this client is built per turn and carries none, so the key is conversation-head-derived instead (editing the first prompt changes it, as a new session would); it is never sent to Experiential Labs, whatever the config says, under the same free-route guard as `parallel_tool_calls`, and `boc models` says so on that preset's line; other package-specific `settings` keys still warn as not applied; shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 309 exactly (Cargo 839: 834 unit + 5 E2E; UI 1634/1634; DEMO check-ui 3439 executed checks; parity 16/24/4). Tests: Cargo 841 (836 unit: 116 CLI + 720 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1637/1637, DEMO check-ui 3442 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshot `docs/screenshots/provider-set-cache-key.png` (real CLI `boc models` against a fixture config — settings.setCacheKey winning, invalid beta value warned un-echoed, derived key absent — regenerated and inspected). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 309

- **Provider timeouts apply — `timeout` / `headerTimeout` / `chunkTimeout`** (rows 5/6/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's provider `options.timeout`/`headerTimeout`/`chunkTimeout` (native V2 `settings.*`) were warned as not applied, so a slow local model or a long-thinking provider could not be given more room — or a hung one cut off sooner — from the config the user already had. Verified against OpenCode's public config/provider docs (page text read 2026-12-18: whole-request `timeout`, header wait `headerTimeout`, streamed-chunk gap `chunkTimeout`, milliseconds or `false` to disable, provider-wide not per-model). Now all three merge live from trusted/user layers only (a project provider entry stays ignored whole, so a checkout cannot stall or starve requests), a valid V2 `settings` value wins field-for-field over v1 `options` in the same entry, a higher trusted layer replaces only the fields it sets, an invalid value warns by field name with the value never echoed and overrides nothing, `boc import` carries them, and native `config.json` stores them as `timeouts: {timeout, headerTimeout, chunkTimeout}` (known key, round-trips on re-save; an out-of-range hand-edited value is an inspection error naming the field and is ignored, never honoured). Enforcement is in the shared client, so chat, streaming, `GET /models`, titles and compaction summaries all honour them: `timeout` bounds one whole attempt from send to completed body (retry backoff sits outside it), `headerTimeout` bounds the wait for response headers, `chunkTimeout` bounds the gap between body/stream chunks, `false` disables that limit, and expiry is a named top-level error (`provider request timed out: chunkTimeout 100ms exceeded between response chunks`), never a silent end of stream. A header/total timeout before headers retries under the existing opt-in retry policy (no output exists yet); a body/chunk timeout never retries, because partial output may already have reached the user. Surfaces: `boc models` text + `--json`, `boc config` provider line, `boc import --json`, merged summary in Settings and the custom-provider status (validated before showing), DEMO stages acme timeouts labelled and persisting nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`. CI-readiness: parsing/merging are pure and the enforcement tests use a loopback fake provider with 1.5s delays against 100–200ms limits, OS-independent and exercised by the prepared Windows CI. Honest limits/deviations: absent fields keep this client's standing limits (15s connect, 300s read silence, no total/header deadline) rather than OpenCode's defaults, so existing configs change nothing; the 15s connect limit always stands even with `headerTimeout: false`; values must be whole milliseconds 100–86400000 (OpenCode states no bound; `false` is the explicit disable); `setCacheKey` and other package-specific settings still warn as not applied; the `air` probe still runs per `.R` format attempt (no detection cache), catalog variants still do not apply, children inspect/fork only, summary explicit-only, shell uncompiled on this VM (webkit2gtk/gtk missing) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 308 exactly (Cargo 835: 830 unit, 116 CLI + 714 core, + 5 E2E; UI 1631/1631; DEMO check-ui 3436 executed checks, all pass; docs-site clean 11 pages; parity 16/24/4). Tests: Cargo 839 (834 unit: 116 CLI + 718 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1634/1634, DEMO check-ui 3439 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshot `docs/screenshots/provider-timeouts.png` (real CLI output against a fixture, asserted before rendering, inspected; settings.timeout winning, chunkTimeout off, invalid beta field warned un-echoed); design-after desktop/chat/settings/commands screenshots already current for the approved near-black design, not regenerated. Transient: one service restart interrupted the screenshot build and the stale binary correctly refused to render; rebuilt and reran clean. Nothing published, sent, signed or applied for.

## Closed in round 308

- **Four more built-in LSP servers — `csharp`, `fsharp`, `julials`, `oxlint` (32 of 34)** (row 16 improves; counts unchanged **16 present / 24 partial / 4 missing**): since round 283 six of OpenCode's catalog servers were custom-only, so a C#/F#/Julia project needed a hand-written server entry before diagnostics or any `lsp` operation could run. Verified against OpenCode's LSP documentation (page text read 2026-12-18: `csharp` .cs/.csx, `fsharp` .fs/.fsi/.fsx/.fsscript, `julials` .jl, `oxlint` .ts/.tsx/.js/.jsx/.mjs/.cjs/.mts/.cts/.vue/.astro/.svelte) and each server's own launch documentation: `csharp` runs `csharp-ls server --stdio` (the current upstream editor invocation; bare `csharp-ls` is deprecated there), `fsharp` runs `fsautocomplete` with `AutomaticWorkspaceInit: true` as the built-in initialization default (trusted config can turn it off) so it loads the workspace without an editor asking, `julials` runs `julia --startup-file=no --history-file=no -e "using LanguageServer; runserver()"` against the default Julia environment (no `--project` is invented — a trusted config `command` can name another environment, and if LanguageServer.jl is absent julia exits and the tool errors honestly, never as no problems), and `oxlint` runs `oxlint --lsp`, registered last because every extension overlaps the TypeScript/Vue/Astro/Svelte servers, which keep a file and a scan unless disabled/remapped — forcing `oxlint` by name runs it, as with `deno`. Each carries aliases (`csharp-ls`/`fsautocomplete`/`julia`), a `BOC_*` env override (`BOC_CSHARP_LS`/`BOC_FSAUTOCOMPLETE`/`BOC_JULIA`/`BOC_OXLINT`), languageId mapping, and an install hint naming the real route (`dotnet tool install --global …`, `Pkg.add("LanguageServer")`, project `oxlint` dependency). Trust is unchanged: definitions only, a server spawns only when its command is already installed and is never downloaded, scans skip and name uninstalled catalog servers, project config may only disable by name, trusted/user config may override command/env/initialization/extensions, and OpenCode's project-dependency requirement for `oxlint` is not gated (as with `typescript` before it — this tool is on-demand and permission-gated). Surfaces: `boc lsp` help/listing/`--json` and doctor carry all 32 automatically, DEMO stages project-disabled `csharp` in the merged row, labelled and persisting nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`. CI-readiness: definitions, detection and initialization defaults are pure/OS-independent and exercised by the prepared Windows CI (no `cfg(unix)` test this round; no real csharp-ls/fsautocomplete/julia/oxlint was run here — the fake-server pool tests cover the shared spawn path). Honest limits: `eslint` (no standalone stdio command — OpenCode runs the VS Code ESLint extension's server script) and `razor` (needs the VS Code C# extension) stay custom-only via a trusted config `command`; the `air` probe still runs per `.R` format attempt (no detection cache), catalog variants still do not apply, children inspect/fork only, summary explicit-only, shell uncompiled on this VM (webkit2gtk/gtk missing) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 307 exactly (Cargo 834: 829 unit, 116 CLI + 713 core, + 5 E2E; UI 1630/1630; DEMO check-ui 3435 executed checks, all pass; docs-site clean 11 pages; parity 16/24/4). Tests: Cargo 835 (830 unit: 116 CLI + 714 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1631/1631, DEMO check-ui 3436 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshots `docs/screenshots/lsp-catalog.png` regenerated (real CLI `boc lsp` against a throwaway fixture, assertions first — scan skips/names csharp/fsharp/julials, file-target csharp refusal carries the dotnet-tool install hint, JSON catalog is 32 with eslint/razor absent — inspected in the approved near-black theme) and `docs/screenshots/merged-config.png` regenerated (DEMO merged row with project-disabled csharp). Nothing published, sent, signed or applied for.

## Closed in round 307

- **`air` self-identifies as the R formatter before it may run** (row 17 improves; counts unchanged **16 present / 24 partial / 4 missing**): the last stated formatter-detection gap — since round 222 the built-in `air` ran whenever an `air` command was on PATH, but Go's unrelated live-reload tool shares that name, and OpenCode's docs require an "`air` command that identifies itself as the R formatter". Verified against OpenCode's formatter documentation and the Posit Air CLI (page text read 2026-12-18): the first line of `air --help` must contain both `R language` and `formatter`. Now `Requirement::AirRFormatter` (`crates/core/src/formatters.rs`) probes the resolved command with `--help` before a matched `.R` file may format — bounded (5s, 64 KiB capture per stream, stdin closed, killed on timeout), output inspected for the two phrases only and never echoed, exit status not part of identity; a non-identifying, hanging or unstartable `air` is skipped like an absent requirement (not failed) and the next matching formatter is tried. Trust is unchanged: only user/global/`OPENCODE_CONFIG` config may enable formatters, project/ancestor config stays tighten-only (`false` / `disabled: true`); a trusted command override replaces the detection as with every built-in, while an extensions/environment-only override keeps it (the probe runs with the configured environment, in the project root). Surfaces: the summary requirement reads "air command identifying as the R formatter" in `boc formatters --json` and Settings → Project context, `boc formatters` help states it, DEMO stages the air row with the note, labelled and persisting nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`. CI-readiness: the identity check is a pure first-line function the prepared Windows CI exercises; the fake-binary probe run test is `cfg(unix)` (shell scripts), so Windows CI will not exercise the live probe — stated, not hidden. Honest limits: the probe runs per `.R` format attempt (no detection cache as OpenCode keeps), the app's own config re-save still rewrites the user `config.json` with sorted keys, catalog variants still do not apply, children inspect/fork only, summary explicit-only, shell uncompiled on this VM (webkit2gtk/gtk missing) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 306 exactly (Cargo 831: 826 unit, 116 CLI + 710 core, + 5 E2E; UI 1627/1627; DEMO check-ui passed; parity 16/24/4). Tests: Cargo 834 (829 unit: 116 CLI + 713 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1630/1630, DEMO check-ui 3435 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), rustdoc builds with only the 3 pre-existing private-link warnings, docs-site check clean (11 pages). Screenshots `docs/screenshots/air-formatter.png` (real CLI `boc formatters list --json` excerpt against a throwaway fixture, assertions first — air's requirement is self-identification, listing runs no probe — inspected in the approved near-black theme) and `docs/screenshots/formatters.png` regenerated (DEMO Settings row: air needs the self-identifying command). Nothing published, sent, signed or applied for.

## Closed in round 306

- **Custom formatters match in config-object order** (row 17 improves; counts unchanged **16 present / 24 partial / 4 missing**): since round 222 custom formatter entries matched in name order because this app's JSON maps are sorted, so a config listing `zeta-fmt` before `alpha-fmt` for the same extension silently tried alpha first — the opposite of what the file says and of OpenCode. Now the entry order is read from the config text itself (`formatter_object_order` in `crates/core/src/formatters.rs`, a small scanner over the already-validated, JSONC-stripped text): custom entries append in the order their names appear in each trusted layer's `"formatter"` object (global, then `OPENCODE_CONFIG`, then user), a later layer's new customs append after earlier layers', redefining an existing entry (custom or built-in) keeps its place as a JS object spread would, a duplicated name keeps its first position and last value, an escaped key (`zet\u0061-fmt`) is its decoded name, and a `"formatter"` nested in another object or inside a string is never mistaken for the config key. Deliberately not done by enabling serde_json's global `preserve_order`: that would change every JSON map the app writes (config re-saves are documented sorted-key) for a formatter-only need, and no new dependency is added. Trust is unchanged: only user/global/`OPENCODE_CONFIG` config may enable or define formatters, project/ancestor config stays tighten-only (`false` / `disabled: true`, applied in listed order, in place). Surfaces: `boc formatters` help states matching order and the listing already prints it, DEMO stages customs zeta-notes before deno-markdown with the order note, labelled and persisting nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`. CI-readiness: the scanner is pure text handling, OS-independent and deterministic, so the prepared Windows CI exercises it fully (no `cfg(unix)` test this round). Honest limits: the app's own config re-save (`boc config set`, a Settings save, `boc import`) rewrites the user `config.json` with sorted keys, so a hand-ordered `"formatter"` object there can be normalized to alphabetical — global/`OPENCODE_CONFIG`/project files are never rewritten by the app and keep their order; `air` self-identification still not replicated, catalog variants still do not apply, children inspect/fork only, summary explicit-only, shell uncompiled on this VM (webkit2gtk/gtk missing) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 305 exactly (Cargo 828: 823 unit, 116 CLI + 707 core, + 5 E2E; UI 1624/1624; DEMO check-ui passed; parity 16/24/4). Tests: Cargo 831 (826 unit: 116 CLI + 710 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1627/1627, DEMO check-ui 3433 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), rustdoc builds with only the 3 pre-existing private-link warnings, docs-site check clean (11 pages). Screenshots `docs/screenshots/formatter-order.png` (real CLI `boc formatters list` against a throwaway fixture, assertions first — zeta-fmt before alpha-fmt from global, mid-fmt appended from user, alpha-fmt disabled in place by the project — inspected in the approved near-black theme) and `docs/screenshots/formatters.png` regenerated (DEMO Settings row, customs in object order). Nothing published, sent, signed or applied for.

## Closed in round 305

- **htmlbeautifier — the 26th built-in formatter, stdin/stdout with validated write-back** (row 17 improves; counts unchanged **16 present / 24 partial / 4 missing**): since round 222 this carried 25 of OpenCode's 26 built-ins, skipping `htmlbeautifier` because it has no in-place mode — it is a stdin/stdout filter for ERB templates. Now it is carried in registered order (between `standardrb` and `dart`), matching `.erb` (so `.html.erb` too, final-extension matching), command `htmlbeautifier` with no file argument: the file's bytes are fed on stdin and stdout is captured bounded (8 MiB in/out cap, stderr drained capped, 30s timeout as every formatter) and written back only after a successful exit with non-empty (for non-empty input), valid UTF-8, in-cap output and the file unchanged since it was read — an empty/invalid/oversize output or a file changed mid-run refuses by reason only (output never echoed), leaves the file exactly as written, and the next match is tried; identical output writes nothing, and write-back truncates through the existing path so permissions and an in-project symlink behave as the triggering write/edit did. Trust is unchanged: off unless user/global/`OPENCODE_CONFIG` config enables formatters, project/ancestor config can only disable it (tighten-only), and a trusted command override without `$FILE` keeps stdin/stdout (options like `--tab-stops` stay usable) while one with `$FILE` switches the entry in-place. Summaries carry the mode (`mode: stdin_stdout`, the only one; `boc formatters` flags `[stdin/stdout]`, Settings shows it, DEMO stages the row labelled and persists nothing; no restyle, approved near-black `#0a0a0b`, sidebar `#050506`). CI-readiness: output validation is a pure OS-independent function the prepared Windows CI exercises; the fake-binary run test is `cfg(unix)` (shell script), so Windows CI will not exercise the live stdin/stdout run — stated, not hidden. Honest limits: `air` self-identification still not replicated, custom entries still match in name order not object order, catalog variants still do not apply, children inspect/fork only, summary explicit-only, shell uncompiled on this VM (webkit2gtk/gtk missing) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 304 exactly (Cargo 825: 820 unit, 116 CLI + 704 core, + 5 E2E; UI 1621/1621; DEMO check-ui 3429; parity 16/24/4; one local-server web test flaked once and passed on rerun and in the full rerun). Tests: Cargo 828 (823 unit: 116 CLI + 707 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1624/1624, DEMO check-ui 3431 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), rustdoc builds with only the 3 pre-existing private-link warnings, docs-site check clean (11 pages). Screenshots `docs/screenshots/htmlbeautifier.png` (real CLI `boc formatters list` against a throwaway fixture, assertions first — 26 built-ins, htmlbeautifier `.erb` `[stdin/stdout]` between standardrb and dart — inspected in the approved near-black theme) and `docs/screenshots/formatters.png` regenerated (DEMO Settings row). Nothing published, sent, signed or applied for.

## Closed in round 304

- **Variant `stop` persists — a declared variant's stop sequences survive import and config re-save** (rows 5/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): the long-stated limit since round 278 — a config-declared variant's `stop` applied live and on import, but the first later config re-save (any `boc config set`, a Settings save) silently dropped the sequences, because `AgentModelOptions`' serialization omits them so agent listings never echo user text, and the variant shared that serialization. Now `ModelVariant` has its own persistence serialization (`crates/core/src/variants.rs`): the only place it is serialized is the native config file (`providers[].model_variants` in `config.json`), so it writes `options.stop_sequences` back — field order and omission (`disabled` only when true, `options` only when non-empty) unchanged — while every listing surface keeps the old shape: agent options still serialize without the sequences (names/count only), `boc config get providers` and Settings carry the `model#variant` label only, `boc models` shows no stop text. A hand-edited native config bypasses the declaration parser, so inspection now names an unusable persisted variant stop list as an error by provider/model/variant/field only (sequences never echoed) and application (primary, child and command variant) validates again, so an invalid list never reaches the wire. DEMO stages the persistence line in Settings warnings, labelled, persists nothing; no restyle (approved near-black `#0a0a0b`, sidebar `#050506`). CI-readiness: pure serialization, no OS paths, no network, deterministic on the prepared Windows CI. Honest limits: catalog-declared variants still do not apply (no catalog fetch at turn time, no billing/discovery change), children inspect/fork only, summary explicit-only, shell uncompiled on this VM (webkit2gtk/gtk missing) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 303 exactly (Cargo 822: 817 unit, 116 CLI + 701 core, + 5 E2E; UI 1619/1619; DEMO check-ui 3428; parity 16/24/4). Tests: Cargo 825 (820 unit: 116 CLI + 704 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1621/1621, DEMO check-ui 3429 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked via its manifest), rustdoc builds with only the 3 pre-existing private-link warnings, docs-site check clean (11 pages). Screenshot `docs/screenshots/variant-stop.png` (real CLI `boc import` + unrelated `boc config set` re-save against a throwaway fixture, assertions first — stop sequences in the saved `model_variants`, absent from `boc config get providers` and `boc models` — inspected in the approved near-black theme). Nothing published, sent, signed or applied for.

## Closed in round 303

- **Ancestor import — `boc import --ancestors` merges the repo chain, only when you ask** (rows 5/6 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 302 left this as the stated limit — `boc import` read only the named file, so importing a monorepo package's `opencode.json` missed the repo root's providers/MCP/permission entirely. The safe close is an explicit opt-in, not a silent widening: importing is the trust act, and pulling providers/MCP/shell from a root the user never named would break it, so plain `boc import` is byte-for-byte unchanged (only the named file, loose non-object behaviour included) and `--ancestors` is the user saying "the whole chain". With it, the git-bounded chain (named file's project directory — a named file inside `.opencode/` starts at its parent — then each ancestor up to and including the first `.git`, at most 16; no boundary, no inheritance) contributes its `opencode.json(c)` and `.opencode/opencode.json(c)` files (`.jsonc` wins a slot, as in live merged config), farthest-first, `.opencode` before direct in each directory, deep-merged OpenCode-style (objects merge key by key so a nearer provider entry inherits ancestor fields it does not restate; scalars/arrays/null replace whole, so a nearer `disabled_providers` replaces rather than unions — import is explicit trust, not the live layers' tighten-only rules), and the named file applies last so the file actually pointed at always wins, even over its own directory's other slot. Ancestor layers are strict where live discovery is lenient: a symlinked ancestor file, one resolving outside the checkout, an oversized (>1 MiB) file, or an invalid/non-object ancestor refuses the whole import by distance-named source (`ancestor project (../../.opencode/opencode.jsonc)`; forward slashes on every OS, no absolute path, values never echoed) and nothing is written — a silent skip would import a config the user did not ask for. Sources are reported in apply order (`import_sources` + `ancestors: true` in `--json`, a `sources (farthest first):` line in text; plain-import JSON is unchanged), shell completions offer the flag, and DEMO stages the opt-in line in Settings warnings, labelled, persists nothing; no restyle (approved near-black `#0a0a0b`, sidebar `#050506`). CI-readiness: labels are OS-independent, the symlinked-ancestor test is `cfg(unix)` so the prepared Windows CI will not exercise it — stated, not hidden. Honest limits: no inheritance without a `.git` boundary or beyond 16 ancestors (OpenCode walks to the filesystem root; stopping at the checkout is the stated deviation), ancestor `instructions`/`skills` entries import as written and resolve from user config afterwards (their project-relative confinement was a live-discovery rule, not an import one), shell uncompiled on this VM (webkit2gtk/gtk missing) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 302 exactly (Cargo 818: 813 unit, 116 CLI + 697 core, + 5 E2E; UI 1616/1616; DEMO check-ui 3427; parity 16/24/4). Tests: Cargo 822 (817 unit: 116 CLI + 701 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1619/1619, DEMO check-ui 3428 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked via its manifest), rustdoc builds with only the 3 pre-existing private-link warnings, docs-site check clean (11 pages). Screenshot `docs/screenshots/ancestor-import.png` (real CLI `boc import --ancestors --json` on `repo/packages/web/opencode.json`, throwaway fixture, assertions first — including plain import of the same file reading only it — inspected in the approved near-black theme; sources farthest-first, named model/provider win, ancestor small_model/base_url inherited). Nothing published, sent, signed or applied for.

## Closed in round 302

- **Ancestor merged-config keys — the repo root's `opencode.json` now applies from a package** (rows 5/6/17 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 301 left this as the stated limit — ancestor files contributed only their agent/command maps, so `permission`/`default_agent`/`disabled_providers`/`tool_output`/`formatter` in a monorepo root's `opencode.json` silently did not apply when `packages/web` was opened, while OpenCode merges config from the working directory upward, farthest to closest. Now the project layers of merged config (`crates/core/src/merged_config.rs`) and formatters (`formatters.rs`) walk the same git-bounded chain as agents/commands/skills (`project_chain_dirs`: root, then each ancestor up to and including the first `.git`, at most 16; no boundary, no inheritance), farthest-first within the chain, `.opencode` file before the direct file in each directory as at the root. Trust does not change with distance: every ancestor file is a project layer — tighten-only keys apply (provider lists union/intersect, `permission` layers, `tools` disables, `watcher.ignore` union, policies, `tool_output`/`subagent_depth`/`attachment` lowering only, `lsp` tightening, confined `instructions`/`skills`, formatter disables), trusted-only keys (providers/MCP/model, `compaction`, `snapshots`, `shell`, `worktree`, `update`, MCP timeouts, formatter enable/define) warn and are ignored exactly as at the root, values never echoed, and a `default_agent` candidate still loses to any trusted/user value and stays flagged project-layer. Nearest wins where one value is chosen (`default_agent`: nearest directory first, `.opencode` before direct in that directory; a nearer `tool_output` raise over an ancestor cap warns and loses); accumulating keys layer nearer over farther and a restriction in any layer still sticks. Sources are named by distance (`ancestor project (../../opencode.json)`; root labels unchanged, forward slashes on every OS, no absolute path in labels), an ancestor file reached through a symlink pointing outside the checkout is named and skipped (a symlinked config file itself is still refused, as at the root), a trusted global/custom file inside the chain is exempt as before, and ancestor `instructions`/`skills` entries resolve against — and stay confined to — the ancestor directory that named them (`base_dir`, never serialized), not a same-named package path. DEMO stages ancestor permission/instructions/skills layers plus the ancestor shell warning in Settings, labelled, persists nothing; no restyle (approved near-black `#0a0a0b`, sidebar `#050506`). CI-readiness: labels are OS-independent, the symlink-escape test is `cfg(unix)` so the prepared Windows CI will not exercise it — stated, not hidden. Honest limits: no inheritance without a `.git` boundary or beyond 16 ancestors (OpenCode walks to the filesystem root; stopping at the checkout is the stated deviation), `boc import` still reads only the given root's config (the explicit trust act is unchanged), shell uncompiled on this VM (webkit2gtk/gtk missing) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 301 exactly (Cargo 813: 808 unit, 116 CLI + 692 core, + 5 E2E; UI 1613/1613; DEMO check-ui 3423; parity 16/24/4). Tests: Cargo 818 (813 unit: 116 CLI + 697 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1616/1616, DEMO check-ui 3427 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean (shell rustfmt-checked, edition 2021), rustdoc builds with only the 3 pre-existing private-link warnings, docs-site check clean (11 pages). Screenshot `docs/screenshots/ancestor-config.png` (real CLI `boc doctor` from `repo/packages/web`, throwaway fixture, assertions first, inspected in the approved near-black theme; ancestor permission/default_agent/tool_output/disabled_providers applied with sources named, model/shell ignored). Nothing published, sent, signed or applied for.

## Closed in round 301

- **Ancestor `.opencode` discovery — monorepo packages find the repo root's agents, commands and skills** (rows 2/3/4/6/20 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official Config documentation (page text, crawled 2026-12-18) — "OpenCode searches from the current directory to the filesystem root" merging farthest to closest, every discovered `.opencode` config overriding every direct config — but here only the given root's own `.opencode` directories loaded (the stated round-300 limit), so opening `packages/web` in a monorepo silently missed the repo root's agents, commands and skills. Now agents, commands and skills (Markdown, JSON `agent(s)`/`command(s)` maps, and `.boc` plugins) are discovered from the root and then each ancestor up to and including the first directory containing `.git`, nearest definition wins, Markdown still beats JSON and `.opencode` JSON still beats direct `opencode.json(c)` across the whole chain (`crates/core/src/paths.rs` `project_chain_dirs`, shared by `agents.rs`/`commands.rs`/`skills.rs`; the desktop shell and CLI both call the same discovery, shell uncompiled on this VM). Trust-safe by construction: the walk stops at the checkout boundary (at most 16 ancestors, the AGENTS.md chain's bound; no `.git`, no inheritance — OpenCode walks to the filesystem root, stopping at the repo is this app's stated deviation), every ancestor definition stays project-layer (agents tighten-only, cannot auto-redirect the turn model, a project `default_agent` may name one exactly as a root project agent), an ancestor source reached through a symlink pointing outside the checkout is named in the catalog errors and skipped (an in-repo symlink loads), and listings show the real ancestor `source_path`. DEMO stages `repo-helper` from the git root's `.opencode/agents` above the parser project root, labelled, persists nothing. CI-readiness: the chain is component-based (no separator assumptions; `.git` file or directory both bound it, as linked worktrees carry), and the symlink-escape tests are `cfg(unix)` so the prepared Windows CI will not exercise them — stated, not hidden. Honest limits: merged-config keys from ancestor files are not merged yet (only their agent/command maps load — `default_agent`/`permission`/etc. in an ancestor `opencode.json` still do not apply; that is the next config candidate), no inheritance without a `.git` boundary or beyond 16 ancestors, shell uncompiled on this VM (webkit2gtk/gtk missing). Baseline verified first and matched round 300 exactly (Cargo 805: 800 unit, 116 CLI + 684 core, + 5 E2E; UI 1610/1610; DEMO check-ui 3420; parity 16/24/4). Tests: Cargo 813 (808 unit: 116 CLI + 692 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1613/1613, DEMO check-ui 3423 executed checks, clippy `--workspace --all-targets -D warnings` clean, `cargo fmt --check` clean, rustdoc builds with only the 3 pre-existing private-link warnings (none from this round). Screenshot `docs/screenshots/agent-ancestor.png` (real CLI `boc agents list`/`commands list` from `repo/packages/web`, throwaway fixture, assertions first, inspected in the approved near-black theme; no restyle). CI Windows proof unchanged: `windows-build.yml` prepared, not proven, blocked on Nibal's publish go + enabling Actions + dispatch; nothing published, applied or signed.

## Closed in round 300

- **Nested agent directories load — the path becomes a slash ID** (rows 2/3/4 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official Agents documentation (page text, crawled 2026-12-18) — "A nested path becomes part of the agent ID: `.opencode/agents/team/reviewer.md` → `team/reviewer`" — but here only top-level `*.md` files loaded, a slash `name:` warned as invalid (the stated round-298 limit), and a JSON `agents."team/reviewer"` key was skipped as an invalid name, so an existing OpenCode setup's nested agents were silently undiscovered. Now every existing Markdown source is scanned recursively (project `.boc/agents`, `.opencode/agent(s)`, user config `agents/`, global `agent(s)`), the ID is built from path components joined with `/` on every OS (never the platform separator, so a Windows checkout resolves the same IDs) and case-normalized per segment, candidates load in sorted path order so first-definition-wins stays deterministic, Markdown same-ID still beats a JSON `agents."team/reviewer"` entry while `agents."team/explainer"` is its own nested agent, and a frontmatter `name:` may carry a slash ID and still rescues a file whose path makes no valid ID. The slash ID resolves everywhere a flat one does: desktop picker, `@team/reviewer` mention (quoted `@\"team/reviewer\"` stays the file escape), the `task` tool's `agent` argument, `boc chat --agent team/reviewer`, `boc agents show team/reviewer`, command `agent: team/reviewer`, and `default_agent` (including `boc config set default_agent team/reviewer`). Trust follows the source directory, never the nesting: a project nested agent tightens only, a user/global one may loosen, a project `default_agent` still cannot name a user/global nested agent, and no nested ID can spell a built-in or system agent. Bounds are named in the catalog errors, never silent: at most 6 nested directories below an agents root (seven ID segments, each at most 40 chars, 120 total), at most 2048 directories and 2048 Markdown files scanned per source root, hidden entries skipped, symlinked files/directories named and never followed, an invalid path segment named (or rescued by a valid `name:`). Strict refusals never echo the refused value: invalid `name:`, command `agent:` and `--agent` values warn/refuse by field only (the last two previously echoed). DEMO stages `team/reviewer` from `agents/team/reviewer.md`, labelled, persists nothing; the DEMO mention mirror parses slash IDs. CI-readiness: the ID separator is OS-independent, the nested source-path test assertion is component-based (no separator assumption), and the symlink test is `cfg(unix)` so the prepared Windows CI will not exercise it — stated, not hidden. Honest limits: ancestor `.opencode` directories above the project root are still not walked (only the given root's own agent directories load), the depth/scan caps are this app's bounds, shell uncompiled on this VM (webkit2gtk/gtk missing; parse/rustfmt only) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 299 exactly (Cargo 802: 797 unit + 5 E2E; UI 1607/1607; DEMO 3417; parity 16/24/4). Tests: Cargo 805 (800 unit: 116 CLI + 684 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1610/1610, DEMO check-ui 3420 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshot `docs/screenshots/agent-nested.png` (real CLI `boc agents list` + `boc agents show team/reviewer` against a throwaway fixture, regenerated and inspected; nested Markdown beats the JSON same-ID entry, JSON/user nested agents listed beside their real source paths). Nothing published, sent, signed or applied for.

## Closed in round 299

- **Provider `env` fallback chain applies** (rows 5/6/7/8 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official Providers documentation (page text, crawled 2026-12-18) — `env` is the "ordered environment variable names that can provide the credential" — but here (round 295) only the first set valid name was carried per provider and the rest warned as not applied, picked at parse time, and `boc import` kept only the first valid name, so a setup relying on a fallback variable (primary unset on this machine, fallback set) silently lost it. Now the whole chain is carried in declared order (`api_key_env` primary + `api_key_env_fallbacks`, native config round-trips it, known-key inspection knows it) through live trusted-layer merge (a higher layer's chain replaces a lower layer's as a unit, never inherits its fallbacks; project providers still ignored + warned — a checkout must not redirect conversation content or name credential variables), `boc import`, provider resolution (built-in override included; fallbacks without a primary promote in order), and the desktop custom-provider DTO. Resolution walks the chain at use time — first set non-empty wins, a blank primary falls through, a variable set after config load counts, explicit/keyring/literal precedence is unchanged (CLI env chain > OS keyring > literal; desktop explicit key > chain), and the key-source label names the variable that actually supplied the key. Strict refusals by name only: unusable/duplicate entries are never looked up or echoed (warned by field name in merged config and config inspection, dropped on import), the chain caps at 16 names, a valid `settings.apiKey` still wins over the list and clears it, and redefining the custom provider's primary in Settings clears a stale imported chain. Surfaces show names only: `boc models` text/JSON (`api_key_env_fallbacks`, `_set` = any chain variable set), `boc config show/get`, `boc import --json`, merged-config summary + Settings merged row, custom-provider status, doctor provider-keys (a set fallback counts ready), missing-key messages name the whole chain; DEMO stages `ACME_API_KEY → ACME_FALLBACK_KEY` on the merged acme provider and the simulated custom provider, labelled, persists nothing. CI-readiness: the preset growth tripped clippy `large_enum_variant`, so `ChildModelPlan::Apply` now boxes its `ResolvedProvider` — clippy `-D warnings` clean for the prepared Windows CI. Honest limits: catalog-declared `env` lists still do not auto-create providers or supply keys (no catalog billing/discovery change), no per-model env override, shell uncompiled on this VM (webkit2gtk/gtk missing; parse/rustfmt only) — DEMO/UI-tested; **CI Windows proof remains prepared, not proven** — no Windows CI has run, and publishing the repo + enabling Actions + dispatching `windows-build.yml` still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 298 exactly (Cargo 800: 795 unit + 5 E2E; UI 1604/1604; DEMO 3413; parity 16/24/4). Tests: Cargo 802 (797 unit: 116 CLI + 681 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1607/1607, DEMO check-ui 3417 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshot `docs/screenshots/env-fallback.png` (real CLI `boc models acme` + `boc chat --dry-run` against a fixture with only the fallback variable set, regenerated and inspected; chain listed set/first-set-wins, dry-run key source names the fallback, dummy value absent). Nothing published, sent, signed or applied for.

## Closed in round 298

- **Agent `name:` frontmatter ID override applies** (row 2 improves; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official Agents documentation (page text, crawled 2026-12-18) — "To set the agent ID explicitly instead of deriving it from the file path, add a string `name` field to the Markdown frontmatter", and any `agents.<id>` entry must match that same ID to be the same agent — but here `name:` warned as ignored and the file stem was always the ID, so an existing OpenCode setup's renamed agent answered to the wrong name (picker, `--agent`, `@mention`, command `agent:` and `default_agent` all missed it). Now a valid `name:` (the existing agent-name charset: lowercase letters/digits, `-`, `_`, starting alphanumeric, at most 40 chars; case normalized as file stems are, quotes honoured) is the ID everywhere, discovery keys on the effective ID so first-definition-wins and Markdown-beats-JSON hold across renames (`explainer.md` with `name: reviewer` beats a JSON `agents.reviewer` entry, a JSON `agents.explainer` stays a separate agent, and a JSON entry's own `name` field still renames nothing — the map key is its ID), listings and picker titles keep showing the real `source_path` beside the ID, and a valid override rescues a file whose stem makes no valid ID. Invalid values (slash IDs like `team/reviewer` included — nested agent directories are not discovered here), empty values and a repeated invalid key warn by key only, the value never echoed, and override nothing: the file-name ID applies and a repeated key keeps the last valid value; a broken or oversize shadowed file now reports instead of skipping unread. Trust follows the source, never the chosen ID: a project file renamed onto `build`/`plan` is still a tighten-only project override with the forced built-in role and the automatic-override model guard, a file renamed away from a built-in is a plain custom agent, a system-agent ID (`title`/`compaction`/`summary`) is hidden and refused as primary/subagent/command/default exactly as when the file name carries it, and the automatic jobs still resolve from trusted layers only. DEMO `docs-writer` is now staged as `explainer.md`'s `name:` ID, labelled, persists nothing. Honest limits: no slash/nested agent IDs and no nested-directory discovery; **CI Windows proof remains prepared, not proven** — the shell has never compiled on this VM (webkit2gtk/gtk missing; parse/rustfmt only), no Windows CI has run, and publishing the repo + enabling Actions + dispatching the workflow still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 297 exactly (Cargo 798: 793 unit + 5 E2E; UI 1601/1601; DEMO 3411; parity 16/24/4). Tests: Cargo 800 (795 unit: 115 CLI + 680 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1604/1604, DEMO check-ui 3413 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshot `docs/screenshots/agent-name-override.png` (real CLI `boc agents list`/`show reviewer` output against a fixture, regenerated and inspected; renamed reviewer with explainer.md path, separate JSON explainer, invalid-name fallback warning and rescued helper visible). Nothing published, sent, signed or applied for.

## Closed in round 297

- **Command variants apply — `model#variant` (V2) and separate `variant:` (V1)** (rows 4/5 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official Commands + V1-migration documentation (page text, crawled 2026-12-18) — V2 joins the variant to the command model (`model: provider/model#high`), V1 carried a separate `variant` field — but here a command `model#variant` suffix rode into the model id itself and a separate `variant:` was an unknown key, so neither ever applied. Now both parse in Markdown frontmatter and JSON entries, a valid `model#variant` wins over a separate `variant` in either order (round 296 precedence; junk warns by key/field name only, never echoed), and model resolution sees only the split model. Application is one shared core rule (`variants::apply_command_variant`) wired into CLI + desktop: explicit flag / Reasoning picker > command variant > agent fields/variant > standing config, applied fields report sampling source `command`; a declared variant resolves only from trusted/user config against the model the turn actually runs (allowlisted overlay, declared-disabled applies nothing), a reasoning-level name applies as `reasoning_effort`, and any other name is named not applied (catalog reasoning options are never invented). A variant tied to a command model that does not apply (explicit preset/model in the CLI, unknown provider in the shell) is named not applied and never retargeted at a different model; a separate `variant:` with no `model:` applies to the turn model. Surfaces: `boc commands list --json`/`expand` carry `variant`, `boc chat --dry-run` reports `command_variant` (JSON + text) beside the agent `variant`, Settings lists model + variant, the turn toast names variant applied/not applied, DEMO stages `model: inferway/qwen-x` + `variant: high` labelled and persists nothing. The Experiential guard re-runs after application, so a minimal/medium command variant refuses by name naming the command as the fix site and `parallel_tool_calls` strips as for every source. Honest limits: a subtask child's own sampling still plans from its agent (the command variant lands on the primary turn sampling the child inherits from, no separate child variant resolution); catalog-declared variants still do not apply; **CI Windows proof remains prepared, not proven** — the shell has never compiled on this VM (webkit2gtk/gtk missing; parse/rustfmt only), no Windows CI has run, and publishing the repo + enabling Actions + dispatching the workflow still need the owner's explicit go (redesign approved 2026-12-18 11:17 Beirut, CI-only proof, he will not run it on his PC; SignPath stays a no-op). Baseline verified first and matched round 296 exactly (Cargo 796: 791 unit + 5 E2E; UI 1597/1597; DEMO 3409; parity 16/24/4). Tests: Cargo 798 (793 unit: 115 CLI + 678 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1601/1601, DEMO check-ui 3411 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshots `docs/screenshots/command-variant.png` (real CLI dry-run output against a fixture, regenerated and inspected; V2-wins, declared-variant and explicit-model-not-applied lines visible) and `docs/screenshots/commands-json.png` (DEMO Settings list regenerated for the staged model/variant, inspected; its screenshot script's stale round-231 assertions fixed). Nothing published, sent, signed or applied for.

## Closed in round 296

- **Native V2 precedence for agents/commands + CI Windows build preparation** (rows 2/4/5/6/24/35 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official V1-migration documentation (page text, crawled 2026-12-18) — "when both forms set the same canonical value, a valid native V2 value takes precedence regardless of JSON key order" — but here several V1 spellings still won or V2 spellings were ignored: `"agent"` beat `"agents"`, `"command"` beat `"commands"`, JSON agent `prompt` beat `system`, `disable: true` could not be undone by `disabled: false`, a separate `variant` beat `model#variant`, frontmatter `disabled:`/`maxSteps:` were unknown keys (a V2-disabled agent still ran), the deprecated `"mode"` agent map was silently dropped, and v1 `snapshot` beat `snapshots`. Now a valid V2 entry/value wins in every one of those pairs (either key/frontmatter order), an invalid V2 entry/value overrides nothing and the valid v1 form applies with a warning naming the maps/keys only (prompts, templates, patterns and junk values never echoed), `"mode"` entries load as primary agents (built-in overrides keep their forced role) and lose to both other maps, and `mode` is carried raw through import/save with names-only inspection/`config get` and wholesale set/unset refused as structured config. Project trust shape unchanged: project agents/commands still tighten only, Markdown same-name still wins, nothing here loosens a permission or answers a prompt. **Redesign approved + CI proof route (owner steer 2026-12-18 11:17 Beirut):** the near-black redesign is approved; the Windows build proof is CI only and he will not run it on his PC. `.github/workflows/windows-build.yml` is prepared locally as that proof — manual `workflow_dispatch` only, read-only token, no secrets, tests first (cargo test + clippy `-D warnings` + fmt incl. shell rustfmt + UI tests), then `cargo tauri build` with allowlisted `nsis,msi` targets, SHA256SUMS over installers + bare exe, 14-day artifact upload, no release/signing/publishing; `ci.yml` keeps its existing push/PR/manual triggers and `release.yml` keeps the SignPath step as an `if: false` no-op. Tauri config verified locally: productName "Better OpenCode" (working title), version 0.1.0, placeholder identifier `app.betteropencode.desktop` (final name/identifier still parked), `frontendDist: ../ui`, restrictive CSP (no remote images), all bundle icons present with PNG dimensions matching filenames, workflow YAML parses. DEMO mock agent now shows the V2-disabled-wins warning, labelled, persists nothing. Honest limits: **prepared, not proven** — the Tauri shell has never compiled on this VM (webkit2gtk/gtk missing; parse/rustfmt only), no Windows CI has run, and nothing can run until he gives the explicit publish go + Actions is enabled + the workflow is dispatched; command `variant`/`model#variant` application, agent `name:` frontmatter ID override, env fallback chain, children continue-in-place and summary auto-generation remain open. Baseline verified first and matched round 295 exactly (Cargo 794: 789 unit + 5 E2E; UI 1588/1588; DEMO 3409; parity 16/24/4). Tests: Cargo 796 (791 unit: 115 CLI + 676 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1597/1597, DEMO check-ui 3409 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean (11 pages). Screenshot `docs/screenshots/v2-precedence.png` (real CLI output against a fixture, regenerated and inspected; V2 reviewer/fallback/legacy-primary/off-disabled and commands V2 template visible); design-after desktop/chat/settings/commands screenshots already current for the approved near-black design, not regenerated. Tauri shell uncompiled on this VM (webkit2gtk/gtk). Nothing published, sent, signed or applied for.

## Closed in round 295

- **Native V2 provider entry — `package` / `settings` / `env` / model `disabled` merge live** (rows 5/6/7/8 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official providers + V1-migration documentation (page text, crawled 2026-12-18) — a native V2 custom provider is written `providers.<id>.{package, env, settings:{baseURL, apiKey}, models}` (v1 `npm`→`package` with an `aisdk:` prefix, `api`/`options.baseURL`→`settings.baseURL`, `options.apiKey`→`settings.apiKey`, model `status:"deprecated"`→`disabled:true`), but here only the v1 spellings were read, so a V2 setup's provider merged as an endpoint-less shell with its disabled models still listed. Now the V2 entry parses in trusted layers (global / `OPENCODE_CONFIG`, user config overlaying field-for-field; project providers still ignored + warned — a checkout must not redirect conversation content) and on `boc import` (the explicit trust act): a valid `settings.baseURL`/`settings.apiKey` wins over the v1 `options`/direct spelling in the same entry and an invalid one overrides nothing, `apiKey: "{env:NAME}"` stays an env reference never a literal, the v1 `api` endpoint alias reads, `env`'s ordered credential names apply the first set valid one (the rest warn as not applied fallbacks — one env name is carried per provider), and `models.<id>.disabled:true` / `status:"deprecated"` removes the model from selection for config-only and built-in providers alike (a disable in any trusted layer sticks, variants of a disabled model drop, `disabled_models` names only in merged summary/Settings/`boc config` inspection). Strict and named, never silent: other `settings` keys, provider `body`/`canonical`/`compatibility`/`discovery`, and a `modelID` differing from its map key warn by name as not applied (no request-body passthrough, catalog inheritance, gateway discovery, or wire-id aliasing here; values never echoed), and a `package`/`npm` that is not OpenAI chat-compatible (a Responses package included) with no endpoint of its own is skipped with a warning instead of failing at request time, while one with an endpoint is kept as a proxy override with the dialect deviation named. DEMO Settings row is mock (acme disabled model named), labelled, reads/contacts/persists nothing. Honest limits: only the first set `env` name applies (no fallback chain), `modelID` aliasing and provider/model `headers`/`body` beyond the existing header map are not applied, no catalog auto-creation or live model discovery, a variant's `stop` still does not round-trip on config re-save, children inspect/fork only, summary explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 294 exactly (Cargo 791: 786 unit + 5 E2E; UI 1585; DEMO 3407; parity 16/24/4). Tests: Cargo 794 (789 unit: 115 CLI + 674 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1588/1588, DEMO check-ui 3409 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/provider-v2.png` (real CLI output against a fixture, regenerated and inspected; V2 acme listed at its settings endpoint with the disabled model absent, settings/gamma/project warnings visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 294

- **Native V2 permissions array — `permissions` merges live** (rows 2/5/6/13 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official permissions documentation (page text, crawled 2026-12-18) — V2 replaced the V1 `permission` object with an ordered top-level `permissions` array of `{action, resource, effect}` rules (last matching rule wins; `shell`/`subagent`/`edit`/`glob`/`grep` actions, narrower rules under `agents.<id>.permissions`, a shell pattern ending in ` *` also matching the bare command), but here only the singular map was read, so a native V2 setup's deny rules — `git push` blocked, `.env` reads blocked, an agent's edit deny — were silently ignored and the calls ran under the persisted defaults alone. Now the array parses in every layer (trusted global / `OPENCODE_CONFIG`, user config, project) and per agent (JSON `agents.<id>.permissions` and the Markdown frontmatter block list), ordered with last-match winning inside a layer (a repeated rule keeps its later position, never deduped in place), actions mapped to this app's gates (`shell`→bash, `subagent`→task, `edit`→edit+write, `glob`/`grep`→search, `skill`→load_skill, `webfetch`/`websearch`, `question`, `read`, `*`, and the flattened MCP form `<server>_<tool>` matched exactly against `mcp__<server>__<tool>` with no guessed split), `~/`/`$HOME/` expanded on path actions, and `boc permissions check shell|subagent …` naming the same gates. Within a layer the V1 `permission` map applies first and the V2 array after it, so a V2 rule wins over a V1 rule for the same call while a V1 restriction the array never mentions still sticks; layer sources name the spelling (`global (opencode), permissions`, `permission+permissions`) in the merged summary, Settings row, `boc doctor`, `boc permissions` list/check and the chat dry-run preview, `boc config get permissions` shows `action:effect` only (resources stay in the file), wholesale `set|unset permissions` refuses as structured config, and `boc import` carries the array raw as the explicit trust act. Safety shape unchanged and stated: trusted/user layers and user/global agents may loosen, a project array or project agent tightens only (its `allow` never erases another layer's ask/deny, a restriction in any layer sticks, deny refuses even under `--yes`, and nothing here answers a permission or question prompt), strict validation (exactly the three string fields, effect exactly allow/ask/deny, bounded resources with `{env:…}`/`{file:…}` refused never substituted, resources never echoed in warnings/summaries), and stated deviations — OpenCode V2's allow-all base policy (with `.env` ask) is not adopted, this app's persisted defaults stand; actions with no gate here (`external_directory`, `execute`, `generate_image`, the MCP resource actions) and the V1-only `doom_loop`/`lsp` actions warn by name as not applied instead of being silently dropped, so an `external_directory` allow can never loosen anything here; the frontmatter flow-list form warns to use the block list. DEMO Settings row is mock (global layer labelled with the `permissions` spelling), labelled, gates/persists nothing. Honest limits: no `external_directory` gate, no Code Mode `execute`/image-generation/MCP-resource actions, plugin actions of underscore shape are treated as the flattened MCP form and only match an MCP tool of that name, no shell-scanner subcommand splitting (the whole command is the resource, as before), no resize codec, a variant's `stop` still does not round-trip on config re-save, children inspect/fork only, summary explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 293 exactly (Cargo 788: 783 unit + 5 E2E; UI 1584; DEMO 3407; parity 16/24/4; the first run failed 56 tests on a full /tmp, cleared of stale `boc-*` dirs only, then matched). Tests: Cargo 791 (786 unit: 115 CLI + 671 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1585/1585, DEMO check-ui 3407 executed checks (strings updated, none added), clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean. Screenshot `docs/screenshots/permissions-v2.png` (real CLI against a fixture — global ordered shell ask/git-status allow/git-push deny, user subagent deny, project shell allow unable to erase the global ask, `external_directory` warned not applied, `config get permissions` action:effect only — regenerated and inspected). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 293

- **Native V2 subagent depth — `experimental.subagent_depth` merges live** (rows 3/5/6 improve; counts unchanged **16 present / 24 partial / 4 missing**): audited the V2 renames against OpenCode's official config + V1-migration documentation (page text, crawled 2026-12-18) — V2 moved the depth cap from top-level `subagent_depth` to `experimental.subagent_depth` (the top-level spelling is accepted-but-unsupported there, ignored with a warning; V2's default is now 2), but here only the top-level spelling (round 290) was read, so a native V2 setup that set `experimental.subagent_depth: 0` to stop delegation spend was silently ignored and child calls still billed. Now `experimental.subagent_depth` parses through the same strict validator in every layer (trusted global / `OPENCODE_CONFIG`, user config, project): within a layer a valid `experimental` value wins over the top-level spelling regardless of JSON key order, an invalid one warns by its own spelling and overrides nothing, sources name the key (`user, experimental.subagent_depth`), and the merged summary, Settings row, `boc doctor`, chat dry-run preview and refusal messages state `subagent_depth/experimental.subagent_depth` with the winning source; `boc config get experimental` shows the usable depth (or `invalid`, un-echoed) instead of listing it as an other key, wholesale `set|unset experimental` still refuses as structured config, and `boc import` carries the object raw as the explicit trust act. Safety shape unchanged and stated: project `experimental` tightens only (lower the depth; raising it back over a user/global `0` or deepening nesting warns by the `experimental.subagent_depth` spelling and is ignored, so a checkout cannot re-enable billed delegation), strict validation (whole number 0–10 only, values never echoed), and two stated deviations from V2 — the top-level V1 spelling stays honoured here (V2 ignores it) and the unconfigured default stays 1 with depths above 1 warning and capping at 1 (V2 defaults to 2; nested children are not built here and delegation spend must not grow by default). DEMO Settings row is mock (configured 2 from global `experimental.subagent_depth`, effective 1), labelled, persists nothing. Honest limits: no nested subagents (depth above 1 caps), no resize codec, existing worktrees never move, a variant's `stop` still does not round-trip on config re-save, children inspect/fork only, summary explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 292 exactly (Cargo 787: 782 unit + 5 E2E; UI 1583; DEMO 3407; parity 16/24/4). Tests: Cargo 788 (783 unit: 115 CLI + 668 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1584/1584, DEMO check-ui 3407 executed checks (strings updated, none added), clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean. Screenshot `docs/screenshots/subagent-depth.png` (real CLI against a fixture — global experimental 2 warned/capped, user experimental 0 winning over top-level 1, project experimental raise warned by its own spelling, dry-run merged line and real `@scout` refusal asserted with no session store created — regenerated and inspected). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 292

- **Native V2 image limits — `media.image` merges live** (rows 5/6/31 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official config + V1-migration documentation (page text, crawled 2026-12-18) — V2 renamed the singular `attachment` object to `media` with the nested image settings (`auto_resize` / `max_width` / `max_height` / `max_base64_bytes`) keeping their names, both forms may coexist, and a valid native V2 value takes precedence over the V1 form for the same canonical value regardless of JSON key order — but here only `attachment.image` (round 291) was read, so a native V2 setup's image limits were silently ignored and oversized images went to the provider under the built-in caps alone. Now `media.image` parses through the same strict validator in every layer (trusted global / `OPENCODE_CONFIG`, user config, project): within a layer a valid `media` field wins over `attachment` field-for-field, an invalid `media` field warns by its own spelling and overrides nothing, field sources name the key (`user, media.image`), and the merged summary, Settings row, `boc doctor`, chat dry-run preview and refusal messages state `attachment.image/media.image` with per-field sources; `boc config get media` shows the redacted usable fields, wholesale `set|unset media` refuses as structured config, and `boc import` carries the object raw as the explicit trust act. Safety shape unchanged and stated: project `media` tightens only (lower a limit or `auto_resize: false`; raising a limit or re-enabling resize warns by the `media.image` spelling and is ignored, so a checkout cannot enlarge the image payload leaving the machine), strict validation with values never echoed, and the round-291 deviation stands — no resize codec, so a configured limit refuses instead of resizing; unconfigured keeps the built-in caps. DEMO Settings row is mock (max_width 800 from user `media.image`, auto_resize false from project), labelled, attaches/persists nothing. Honest limits: no resizing/re-encoding, no nested subagents (depth above 1 caps), existing worktrees never move, a variant's `stop` still does not round-trip on config re-save, children inspect/fork only, summary explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 291 exactly (Cargo 785: 780 unit + 5 E2E; UI 1580; parity 16/24/4). Tests: Cargo 787 (782 unit: 115 CLI + 667 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1583/1583, DEMO check-ui 3407 executed checks (strings updated, none added), clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean. Screenshot `docs/screenshots/media-image.png` (real CLI against a fixture — global both spellings with media winning, user/project media merged, project raise warned by its own spelling, dry-run merged line and real 3000x100 `--image` refusal asserted with no session store created — regenerated and inspected). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 291

- **Image attachment limits — `attachment.image` merges live** (rows 5/6/31 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official config documentation (page text, crawled 2026-12-18) — OpenCode normalizes image attachments before provider requests, resizing past 2000x2000 or 5,242,880 base64 bytes by default, with `attachment.image` (`auto_resize` / `max_width` / `max_height` / `max_base64_bytes`) configuring the limits and `auto_resize: false` rejecting oversized images instead — but here the key was ignored, so an existing setup's limits did nothing and any-dimension images up to the built-in 5 MiB cap went to the provider. Now trusted layers (global / `OPENCODE_CONFIG`) merge field-for-field under user config (later wins, per-field sources), unspecified fields take the OpenCode defaults once anything is configured, dimensions are read from the PNG/GIF/JPEG/WebP header without decoding, and CLI `--image` plus desktop send/edit/regenerate refuse an oversized (or dimension-unreadable) image by field, limit and source before session storage or provider contact; the merged summary, Settings row, `boc doctor` and the chat dry-run preview name every field and source, `boc config get attachment` shows the redacted usable fields, wholesale `set|unset` refuses as structured config, and `boc import` carries the object raw as the explicit trust act. Safety shape, stated: project config may only tighten (lower a limit, or set `auto_resize: false` — raising a limit or re-enabling resize warns and is ignored, so a checkout cannot enlarge the image payload leaving the machine), validation is strict (boolean + bounded whole numbers only; strings/`{env:…}`/fractions/unknown keys refused by name with values never echoed), and the honest deviation: this build has no image resize codec, so a configured limit refuses instead of resizing even when `auto_resize` is on — the refusal says so; with nothing configured the built-in caps (5 MiB/image, 10 MiB/message, no dimension cap) stand alone exactly as before. DEMO Settings row is mock (max_width 800 from user, auto_resize false from project), labelled, and attaches/persists nothing. Honest limits: no resizing/re-encoding, no nested subagents (depth above 1 caps), existing worktrees never move, a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 290 exactly (Cargo 781: 776 unit + 5 E2E; UI 1575/1575 per round 290 with DEMO check-ui re-run clean; parity 16/24/4). Tests: Cargo 785 (780 unit: 115 CLI + 665 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1580/1580, DEMO check-ui 3407 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean. Screenshot `docs/screenshots/attachment-image.png` (real CLI against a fixture config — global/user/project layers merged, project raise warned/ignored, dry-run merged line and real 3000x100 `--image` refusal asserted with no session store created — regenerated and inspected). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 290

- **Subagent depth — `subagent_depth` merges live** (rows 3/5/6 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official config documentation (page text, crawled 2026-12-18) — `subagent_depth` controls how deeply subagents may nest, default `1` (primary agents launch subagents, subagents do not launch their own), `2` allows one more level, `0` prevents all subagent launches — but here the key was ignored, so a user who set `0` to stop delegation spend still got billed child calls from the `task` tool, `@agent` mentions and command subtasks. Now trusted layers (global / `OPENCODE_CONFIG`) merge under user config, later wins, and at effective `0` the `task` tool is not offered to the model in CLI + desktop (system prompt corrected too), a mentioned/command-subtask child refuses by name before @file expansion, MCP resource fetches, session storage or any provider contact (dry-run previews the refusal), and the core task tool itself refuses every launch before argument handling as a backstop; the merged summary, Settings row, `boc doctor` and the chat dry-run preview name configured/effective depth and its source, `boc config set|get|unset subagent_depth` works as a scalar key, and `boc import` carries it raw as the explicit trust act. Safety shape, stated: project config may only lower the depth (a checkout may switch delegation off for its own tree, never raise it back over a user/global `0` or deepen nesting — a raise warns and is ignored), validation is strict (whole number 0–10 only; strings/`{env:…}`/booleans/fractions/negatives refused by key with the value never echoed), and a configured depth above `1` warns by name and caps at effective `1` — nested children are not built here, so honouring the number silently would promise them. DEMO Settings row is mock (configured 2 from global, effective 1), labelled, and persists nothing. Also fixed the docs-site builder's 3 pre-existing broken internal references (old changelog code-span examples like `[text](url)` rendered as links): code spans are now held aside during inline rendering and the link checker ignores example markup inside code/pre — `build-docs-site.py --check` is clean (11 pages). Honest limits: no nested subagents (depth above 1 caps), existing worktrees never move, no plugin worktree strategy, arbitrary stats years stay CLI, a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first: Cargo 778 (773 unit + 5 E2E) and UI 1570/1570 matched round 289 exactly, DEMO 3398 per round 289, parity 16/24/4. Tests: Cargo 781 (776 unit: 115 CLI + 661 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1575/1575, DEMO check-ui 3402 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021), docs-site check clean. Screenshot `docs/screenshots/subagent-depth.png` (real CLI against a fixture config — global `2` warned/capped, user `0` set, project `1` ignored with a warning, dry-run preview and real `@scout` refusal asserted with no session store created — regenerated and inspected). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 289

- **Worktree parent directory — `worktree.directory` merges live** (rows 5/6/43 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official config documentation (page text, crawled 2026-12-18) — `worktree.directory` sets the parent directory new local worktrees are created under, the requested/generated name appended, relative paths resolving against the project's canonical checkout, absolute paths as-is and `~/` against home — but here creation always used the sibling `<repo>.boc-worktrees/`, so an existing OpenCode setup's worktree location was silently ignored. Now trusted layers (global / `OPENCODE_CONFIG`) merge under user config, later wins, and `boc worktrees create|list`, `boc chat --worktree` and desktop worktree-session creation create under the configured parent (lexically normalized so `../trees` reports as the sibling it means, collisions uniquify as before, a parent that exists as a file refuses by name before git runs); list/create text+JSON, `boc doctor`, the chat dry-run preview and the Settings merged-config row name the directory and its source, and the sibling default stands when unconfigured. Safety deviation, stated: a project value is ignored with a warning (OpenCode honours project values) — a checkout must not choose where on disk another checkout is written, into another repo or a config directory; `boc import` carries the `{directory}` object raw as the explicit trust act, wholesale `boc config set|unset worktree` refuses as structured config, and validation is strict (empty/overlong/control-character/`{env:…}`/`{file:…}`/`~user` values refused by key with the value never echoed, other sub-keys named as not applied — plugin strategy options have no counterpart here). DEMO Settings row is mock, labelled, and creates/persists nothing. Honest limits: existing worktrees never move when the setting changes, no plugin worktree strategy, arbitrary stats years stay CLI, no cache-price repricing, a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 288 exactly (Cargo 774: 769 unit + 5 E2E; UI 1565/1565; DEMO check-ui 3395 executed checks; parity 16/24/4). Tests: Cargo 778 (773 unit: 115 CLI + 658 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1570/1570, DEMO check-ui 3398 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/worktree-directory.png` (real CLI `boc worktrees list|create|list --json` against a fixture repo — global `../trees` applied, project `/tmp/evil-trees` ignored with a warning, checkout asserted under the configured parent — regenerated and inspected). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 288

- **Calendar-year stats — `boc stats --year <YYYY>` + This year preset** (row 40 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's `stats --year <YYYY>` slices one specific calendar year, mutually exclusive with `--days`/`--all` (public docs/search results, crawled 2026-12-18; the official CLI page lists `stats` with `--days`/`--models`/`--cost`/`--json`/`--project`, and v2-aligned references document `--year`), but here recorded usage could only be sliced by a trailing day window or all time, so "what did 2026 cost?" had no exact answer once January passed. Now core `stats_year_window_ms` (exact civil-date math in `time::year_start_ms_utc`, leap years included) slices the whole UTC calendar year — 1 Jan 00:00 to 31 Dec 23:59:59.999 UTC, stated on every surface because this app carries no timezone database, the same stated deviation as `--days`; a future-dated record inside the year counts in its year (the current year is so-far only as far as records exist), and `--cost` averages over active days, not the full calendar span, so a year-to-date is not understated. CLI: `--year <YYYY>`/`--year=<YYYY>` composes with `--models`/`--tools`/`--cost`/`--project`/`--json` (JSON `window.year` + `end_date`, `all_time: false`), strict parsing refuses by name before the database opens (non-four-digit, outside 1970–9999, duplicate, and `--days`/`--year`/`--all` conflicts), help/completions updated. Desktop: the usage panel gains a This year (UTC) preset beside All time/Today/7/30 days through `get_usage_stats`' new core-validated `year` argument (report echoes `year`; an older shell that ignores the argument answers with no year field and reads unavailable, never as the year asked for; `/usage status` labels a loaded year slice loaded-only). DEMO year slices are mock, labelled, persist nothing, nest between the 30-day and all-time slices, and by-model/by-kind/tool rows sum to their totals. Honest limits: UTC year, not local (stated); the panel preset is this year only — arbitrary years stay CLI; no cache-price repricing (cost still at the input rate, an upper bound on a cache hit), a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 287 exactly (Cargo 773: 768 unit + 5 E2E; UI 1561/1561; DEMO 3393; parity 16/24/4). Tests: Cargo 774 (769 unit: 115 CLI + 654 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1565/1565, DEMO check-ui 3395 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshots `docs/screenshots/stats-year.png` (real CLI `boc stats --year 2026 --cost --models`/JSON/2025/conflict refusal against a fixture with boundary records in neighbouring years, regenerated and inspected) and `docs/screenshots/usage.png` (DEMO panel regenerated and inspected; This year (UTC) preset beside the day windows, DEMO-labelled). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 287

- **Cache/reasoning token split recorded — `boc stats --cost` cache lines + panel split** (row 40 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's `stats --cost` shows reasoning, cache read/write and cached-input share (public docs/search results, crawled 2026-12-18), but here the provider's split was dropped at parse time, so "how much of my prompt is cache hits / how much completion is reasoning?" had no answer. Now `provider::Usage` keeps `cached_tokens`/`cache_write_tokens` (inside `prompt_tokens`) and `reasoning_tokens` (inside `completion_tokens`) only as reported — nested `prompt_tokens_details`/`completion_tokens_details` (OpenAI/OpenRouter), DeepSeek `prompt_cache_hit_tokens`, Anthropic-shaped `cache_read_input_tokens`/`cache_creation_input_tokens`, nested spelling wins — with a split over its parent total dropped as an inconsistent report rather than recorded over 100%, junk types ignored, a reported 0 kept distinct from not-reported `None`. Records persist in new nullable `usage_events` columns (pre-287 rows migrate to NULL = not reported, none reconstructed); totals sum only reporting calls and name the reporting counts, and the cached-input share's denominator is reporting calls' prompt tokens only, so non-reporting calls never dilute it. Surfaces: `boc stats --cost` cache read/write/reasoning/cached-input lines (a scope with no reporting call says not reported instead of printing measured-looking zeroes), `boc usage` split lines + recent-row split, `boc sessions show` split, JSON split fields + `cached_input_share` (null when unreported) in usage/stats/session-detail, desktop usage cards/slice/recent rows (missing fields from an older shell read unavailable, never zero), help updated. Pricing honesty: cost is unchanged — no cache price is known here and the fetched catalog is never billed from, so the estimate still prices every prompt token at the input rate (an upper bound on a cache hit, stated on every surface); reasoning needs no second price inside completion. DEMO split is mock, labelled, persists nothing, by-model/by-kind sums match totals and slices nest. Honest limits: split before this round was not recorded and is not reconstructed, endpoints that never report it stay not-reported, no cache-price repricing, no `--year`, desktop windows stay the four presets, a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 286 exactly (Cargo 770: 765 unit + 5 E2E; UI 1558/1558; DEMO 3387; parity 16/24/4). Tests: Cargo 773 (768 unit: 115 CLI + 653 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1561/1561, DEMO check-ui 3393 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshots `docs/screenshots/stats-cost.png` (real CLI `boc stats --cost`/`boc usage` against a fixture, regenerated and inspected; empty-scope not-reported line, 53.3% cached input, JSON share and per-call split visible) and `docs/screenshots/usage.png` (DEMO panel regenerated and inspected; split lines on cards and the 7-day project slice, DEMO-labelled). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 286

- **Tool outcomes recorded locally — `boc stats --tools` + slice tool table** (row 40 improves; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official CLI documentation (search results, crawled 2026-12-18 — `stats --tools` is "number of tools to show", a per-tool usage breakdown) — here tool outcomes were not recorded at all, so "which tools fail most this week / in this project?" had no answer, and deriving it from transcripts would be fiction (compaction drops calls, forks duplicate them, rewrites reset timestamps, and no error flag is stored). Privacy assessed first and kept minimal: a new local `tool_events` table records only the tool name and ok/error per call — never arguments, outputs, file paths or error text — owned by the session it ran in, a subagent child's tools owned by the parent and attributed to the stored child exactly like usage (validated attribution, refused attribution still lands on the parent unattributed and says so), deleting the owner cascades the rows away (dedupe's delete-archived-copies step guards tool-carrying copies like usage carriers, with keeper ranking/warnings/JSON naming the count), and a model-invented name outside the built-in/MCP label shape (`[A-Za-z0-9_-]{1,128}`) counts under `(unusable tool name)`, never stored verbatim, so arbitrary model text cannot land in the table. CLI and desktop collect primary + child `ToolResult` outcomes and record them after the turn whatever its outcome, like usage; errors include permission denials and plan-mode refusals, stated on every surface. Surfaces: `boc stats --tools [<n>]` (bare = all rows, `<n>` caps 1–1000, `--limit` now caps the one table asked for and refuses as ambiguous with both `--models` and `--tools`; each table also caps independently) with calls/ok/errors/error-% sorted by calls then errors then name, `--json` `tools` (null unless asked, `[]` when asked and empty) + `tools_total`/`tools_shown` + per-row `error_rate`, help/completions updated; the desktop stats slice gains a Tools table in the same window/project scope (shown even when no provider usage was recorded, since outcomes record either way; a report without `by_tool` reads unavailable, not zero; `/usage status` counts a loaded slice's tool calls loaded-only). DEMO tool rows are mock, labelled, persist nothing, nest across windows/project, and ok + errors = calls. Honest limits: outcomes before this round were not recorded and are not reconstructed, so the table starts empty and says so; no duration/timing, no per-session tool scope in `boc usage`, desktop windows stay the four presets and arbitrary `--days`/caps/cost averages stay CLI, no `--year`, no cache/reasoning token split (not recorded), a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 285 exactly (Cargo 768: 763 unit + 5 E2E; UI 1555/1555; DEMO 3381; parity 16/24/4). Tests: Cargo 770 (765 unit: 115 CLI + 650 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1558/1558, DEMO check-ui 3387 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshots `docs/screenshots/stats-tools.png` (real CLI `boc stats --tools` output against a fixture, regenerated and inspected; window/project tables, sentinel row, JSON `tools_total`/`error_rate` and the ambiguous-`--limit` refusal visible) and `docs/screenshots/usage.png` (DEMO panel regenerated and inspected; Tools table in the last-7-days this-project slice, DEMO-labelled; help/completions regenerated for the new flag). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 285

- **Desktop stats slicing — the usage panel mirrors `boc stats`** (row 40 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 284 sliced recorded usage by UTC day window and project in the CLI, but the desktop panel stayed all-time/session, so "what did this week / this project cost, by model?" still needed a terminal. Now the panel has a Stats slice (All time / Today (UTC) / 7 days / 30 days, plus a This-project-only toggle) loaded from a new shell command `get_usage_stats` over core `usage_stats`: the request is validated in core before any read (`validate_usage_stats_request` — days 0–3650 mirroring the CLI, project non-blank without control characters, refusals name the field and never echo the value), the window is the same inclusive UTC calendar-day slice (today plus the previous days, future-dated records outside it, all time stated not year-to-date), project matching is the main repo so its worktree sessions count too (one worktree checkout alone stays `boc stats --project <worktree>`), child steps count once under their parent, and the DTO (`UsageStatsReport`) carries window metadata plus `project_scoped`, never the path back. The slice shows its label, sessions/active days (UTC), calls/tokens, estimated cost with unknown-pricing calls counted, the by-kind split and a per-model table, beside the existing session/all cards and the now-labelled all-time by-model table; `/usage status` reports a loaded slice loaded-only and never loads one. Honest states: an older shell without `get_usage_stats` reads unavailable, not an empty slice; a slice not yet loaded is never dressed as zero; an empty slice says so with its label; a project toggle with no folder bound refuses to widen silently. Read-only — slicing records and contacts nothing; DEMO slices are mock, labelled, persist nothing, and their per-model/per-kind rows sum to their totals. Honest limits: desktop windows are the four presets (arbitrary `--days <n>`, `--models <n>` caps and the `--cost` averages stay CLI), no `--tools` reliability table, no `--year`, no cache/reasoning token split (not recorded), a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 284 exactly (Cargo 767: 762 unit + 5 E2E; UI 1551/1551; DEMO 3372; parity 16/24/4). Tests: Cargo 768 (763 unit: 115 CLI + 648 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1555/1555, DEMO check-ui 3381 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/usage.png` (DEMO panel regenerated and inspected; last-7-days this-project slice with controls, 104,500 mock tokens, DEMO-labelled; usage-status regenerated too). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 284

- **`boc stats` — OpenCode stats slicing lands** (row 40 improves; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official CLI documentation (page text, crawled 2026-12-18 — `stats`, `--days 7`, `--models`, `--cost`, `--json`, `--project .`) — here recorded usage was all-time or one session only, so "what did this week / this project cost, by model?" had no answer. Now core `summarize_stats` + `SessionStore::usage_stats` slice the recorded calls by an inclusive UTC calendar-day window (`--days 0`/`1` = today UTC, `--days 7` = today plus the previous six UTC days, future-dated records fall outside a days window; bare/`--all` = all time here, stated in the header and JSON — a stated deviation from newer OpenCode's year-to-date default, and UTC is named because this app carries no timezone database) and/or project binding (`--project <path>` matches a session's `project_path` or its worktree's main repo, so a main repo includes its worktree sessions, `--project <worktree>` keeps just that checkout, unbound sessions never match, child steps count once under the parent owner). Text shows sessions/active days/calls/tokens, the by-kind split when a non-turn kind recorded anything, a `--cost` block (estimated cost only where pricing was known with unknown-pricing calls counted, prompt/completion split, avg cost per window/active day, avg tokens/session) and a `--models` table sorted by tokens (`--models <n>` v1 spelling or `--limit <n>` caps rows 1–1000, truncation named with the hidden count); `--json` emits `{window, project, sessions, active_days, totals, by_kind, models, models_total, models_shown}` with `models: null` when the table was not asked for, so "not requested" never reads as "no usage". Strict parsing refuses by name before the database opens (unknown/duplicate/positional arguments, `--days` with `--all`, `--limit` without `--models`, out-of-range counts); read-only, contacts and records nothing; help/completions know the command. Honest limits: CLI-only (the desktop usage panel is still all-time/session), no `--tools` reliability table (tool outcomes are not recorded as usage), no `--year`, no cache/reasoning token split (not recorded, so not shown), a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 283 exactly (Cargo 764: 759 unit + 5 E2E; UI 1551/1551; DEMO 3372; parity 16/24/4). Tests: Cargo 767 (762 unit: 115 CLI + 647 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1551/1551, DEMO check-ui 3372 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/usage-stats.png` (real CLI `boc stats` output against a fixture, regenerated and inspected; 7-day cost/models table, project slice with capped table, JSON `models: null`, all-time header and refusals visible; help/completions screenshots regenerated for the new command). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 283

- **Built-in LSP catalog definitions land, installed-only** (row 16 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's public LSP docs (crawled 2026-12-18) list 34 built-in servers, several auto-installing — here only rust/typescript were defined, so a Python/Go/Java project needed a hand-written custom server entry before diagnostics or any `lsp` operation could run. Now core `BUILTIN_DEFS` defines 28 of the 34 (rust, typescript, astro, bash, clangd, clojure-lsp, dart, deno, elixir-ls, gleam, gopls, haskell-language-server, jdtls, kotlin-ls, lua-ls, nixd, ocaml-lsp, intelephense, prisma, pyright, ruby-lsp, sourcekit-lsp, svelte, terraform, tinymist, vue, yaml-ls, zls) with OpenCode's ids/extensions and each server's well-known stdio command/args, aliases (php/python/go/java/…), a `BOC_*` env override per server, and languageId mapping; they run diagnostics, all nine operations and project scans on the same pool/gate/config as before. Definitions only — a server spawns only when its command is already installed (PATH, env override, or trusted config `command`), never downloaded/auto-installed: a project scan skips uninstalled catalog servers and names them in every report (`unavailable_servers` in JSON, NOTE line in text) instead of failing the servers that can run or silently covering their files, while a forced/file-target run errors with the install hint, never as 'no problems'. Safety shape unchanged: not read-only/default-ask (plan/read-only children excluded, General inherits under the parent gate), project config may only disable a catalog server by name (its command/env/initialization/extensions warn by server/field and drop, values never echoed), trusted/user config may override command/env/initialization/extensions, summaries/JSON carry ids/extensions/presence only. Deno overlaps TypeScript's extensions: TypeScript wins a file/scan unless disabled/remapped (deno.json(c) marker detected), forcing `deno` by name runs it. Surfaces: `boc lsp` listing groups the not-installed catalog into one honest line, `--json` servers[] carries all 28, doctor groups uninstalled catalog servers into one info check, tool descriptions/help name the catalog, DEMO merged row shows catalog pyright + project-disabled gopls (labelled, persists nothing). Honest limits: csharp/fsharp/razor (.NET/VS Code launch), julials (Julia package launch) and eslint/oxlint (project-dependency servers, no standalone stdio command) are not defined — they still work as trusted-config custom servers; no server download; a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 282 exactly (Cargo 762: 757 unit + 5 E2E; UI 1548/1548; DEMO 3371; parity 16/24/4). Tests: Cargo 764 (759 unit: 114 CLI + 645 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1551/1551, DEMO check-ui 3372 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/lsp-catalog.png` (real CLI `boc lsp` output against a fixture, regenerated and inspected; not-installed catalog line, skipped gleam/pyright named in the report, file-target refusal and JSON pyright entry visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 282

- **LSP goToImplementation + call hierarchy land, protocol two-step** (row 16 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's `lsp` tool lists nine operations — the five from round 280 plus `goToImplementation`, `prepareCallHierarchy`, `incomingCalls` and `outgoingCalls` (verified against public OpenCode LSP docs/search results, crawled 2026-12-18) — but here the last four refused as unknown, so trait/interface implementations and caller/callee tracing were unavailable to the model. Now all nine run on the same pooled, config-governed servers (built-in rust/typescript plus round-281 custom servers) and permission gate: initialize advertises `implementation` linkSupport + `callHierarchy`, `goToImplementation` parses Location/LocationLink like definition, and call hierarchy returns confined `calls` entries (name/kind/detail/path/line/column + deduped call sites, capped 200 entries / 50 sites) in text and `boc lsp query --json`. Protocol-safe deviation, stated plainly: `incomingCalls`/`outgoingCalls` first run `prepareCallHierarchy` internally and send the first prepared item back verbatim (opaque `data` included, size-capped, never displayed) — OpenCode sends the file position instead, which servers may reject because the protocol expects the prepared item; when prepare reports no usable item the operation refuses honestly ("was not run, do not treat this as 'no calls'") instead of reading as no callers, while `prepareCallHierarchy` itself reports an empty result plainly. Safety shape unchanged: not read-only/default-ask (plan/read-only children excluded, General inherits under the parent gate, config `lsp` permission/tools still expand to both tools), strict arguments refuse by name with values never echoed (position required for the new operations, `--query` still workspaceSymbol-only), file/position validated inside the project, outside-root entries (incl. symlink) counted and omitted, outgoing call sites labelled with the prepared document's path (counted omitted when that document is outside the root), server name/detail text control-stripped and capped, `data`/`tags` never surface. Surfaces: agent tool description/schema, `boc lsp query <operation> …` + help/usage, DEMO attachments incomingCalls card (labelled, persists nothing). Honest limits: no broad built-in server catalog and no server download (custom command must already be installed), incoming/outgoing use the first prepared item only, a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 281 exactly (Cargo 760: 755 unit + 5 E2E; UI 1545/1545; DEMO 3368; parity 16/24/4). Tests: Cargo 762 (757 unit: 114 CLI + 643 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1548/1548, DEMO check-ui 3371 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/lsp-calls.png` (real CLI `boc lsp query` output against a fixture, regenerated and inspected; implementation with outside-root omission, prepared item, incomingCalls JSON `calls`, outgoing call site and the missing-position refusal visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 281

- **Trusted-config custom LSP servers run** (rows 5/6/16 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official LSP documentation (page text, crawled 2026-12-18) — a custom server entry needs `command` and `extensions` (plus optional `env`/`initialization`/`disabled`), and an object config keeps built-ins enabled while configuring overrides or custom servers — but here an unknown server entry warned as not applied, so a Python/Go/etc. project got no language server at all. Now core `LspServerDef` generalizes the pool/reports: trusted/user layers (global `OPENCODE_CONFIG`/custom under user config, field-for-field, completeness judged after merging so one layer may supply the command and another the extensions) define custom servers that run for `lsp_diagnostics`, the `lsp` operations and project scans (marker-less: a custom server joins a scan when files it handles exist; built-ins win a shared extension unless disabled/remapped), and trusted `extensions` remaps a built-in's file types; `languageId` comes from a small known-extension table, else the server id. Safety shape: a server command is code execution, so only trusted/user config may define, remap or re-enable one — project config may only disable, including a custom server by name (`disabled: true` sticks; a project `command`/`env`/`initialization`/`extensions`/`disabled: false` warns by server/field and drops, values never echoed); an incomplete custom entry (missing command or extensions) is named not applied in describe/summary/Settings/CLI listing and refuses by name for a file it claims or a forced `--language`, never guessed or spawned; both tools stay not-read-only/default-ask (plan/read-only children excluded, General inherits under the parent gate), summaries/JSON carry id/extensions/env names/presence only (command arguments, env values, initialization never shown), caps on server entries/extensions, strict extension validation. Surfaces: `boc lsp [--language <server-id>]` listing + `--json` custom entries (`custom`/`usable`/`extensions`), `boc lsp query` on custom files, tool descriptions/`language` arg, Settings merged row + DEMO custom pyright (labelled, persists nothing), doctor/config inspection via the same summary. Honest limits: no broad built-in server catalog and no server download (a custom command must already be installed), no goToImplementation/call hierarchy yet, a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline: Cargo matched round 280 exactly (758: 753 unit + 5 E2E; parity 16/24/4); UI recount discrepancy — the stated 1545 baseline recounts as 1540 test cases in `tests/ui` before this round's +5 (1545 after), DEMO 3365 + 3 = 3368. Tests: Cargo 760 (755 unit: 114 CLI + 641 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1545/1545, DEMO check-ui 3368 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/lsp-custom.png` (real CLI `boc lsp` output against a fixture, regenerated and inspected; custom pyright diagnostics + hover + JSON custom entry, project disable-by-name refusal and project-define warnings visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 280

- **OpenCode `lsp` tool operations land** (row 16 improves; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's `lsp` tool takes an operation, a `filePath` and a 1-based `line`/`character` (goToDefinition, findReferences, hover, documentSymbol, workspaceSymbol, plus implementation/call-hierarchy) — here only diagnostics existed, so the model could see errors but not navigate by symbol. Now a gated `lsp` tool runs the five core operations on the same pooled rust/typescript servers and round-279 merged config as `lsp_diagnostics` (initialize capabilities advertise definition linkSupport/references/hover/documentSymbol hierarchical/workspace symbol; documents sync before the request; a dead server evicts and respawns once; a timeout or server error refuses honestly, never as "nothing found"). Safety shape: not read-only — plan mode and read-only subagents never see it, the default rule asks (spawning can execute project code), the full-access General child inherits it under the parent gate, and config/agent `permission: { lsp: … }` and `tools: { lsp: … }` expand to both LSP tools so older configs that aliased diagnostics do not loosen; strict arguments refuse by name with values never echoed, the file must exist inside the project root, the position is validated against the file on disk, results outside the root (including via symlink) are counted and omitted rather than shown as absolute paths, and server text (hover labelled server-supplied, symbol names/details, error messages) is control-stripped and capped at 200 results / 4,000 hover chars. Surfaces: `boc lsp query <operation> <file> [line character] [--query <text>] [--timeout <secs>] [--json]` (strict args, merged config governs, completions + help), desktop system prompt and permission note name it, DEMO attachments scene carries a labelled `lsp` goToDefinition card. Honest limits: only the two built-in languages run (no broad server catalog, no custom servers, no goToImplementation/call hierarchy yet), character is UTF-16 units like LSP itself, a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 279 exactly (Cargo 755: 750 unit + 5 E2E; UI 1540/1540; DEMO check-ui 3360 executed checks; parity 16/24/4; README header still said round 278, fixed here). Tests: Cargo 758 (753 unit: 114 CLI + 639 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1545/1545, DEMO check-ui 3365 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/lsp-tool.png` (real CLI `boc lsp query` output against a fixture, regenerated and inspected; definition with outside-root omission, labelled hover, documentSymbol JSON and the `--query` refusal visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 279

- **OpenCode `lsp` config merges live** (rows 5/6/16 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official LSP documentation (page text, crawled 2026-12-18) — `lsp: true` enables the built-ins, `false` disables all, an object configures per-server `disabled`/`command`/`env`/`initialization`/`extensions`, and omitting it disables OpenCode's auto-started servers — but here the key was ignored entirely, so a user who switched LSP off (or pointed it at their own server build) got the built-in behaviour anyway. Now core `lsp::parse_lsp_value` merges it live like the other config keys: trusted layers (global `OPENCODE_CONFIG`/custom) under user config, later wins field-for-field; `false` disables every server, a per-server `disabled: true` switches one off, and a trusted `command` argv / `env` (`{env:NAME}` substituted) / `initialization` (merged over the built-in defaults) overrides the built-in launch for the rust/typescript servers — pool key includes the launch fingerprint, so a config change respawns instead of reusing a server launched the old way. Safety shape: project config may only tighten (`false` / `disabled: true` stick over trusted enables; a project `true`, `disabled: false`, `command`, `env` or `initialization` warns by name and drops — a server command is code execution and a checkout must not choose it); warnings/summaries carry server/field names, sources, env names and presence only, never command arguments, env values or initialization options. Two honest deviations, stated on every surface: omitting `lsp` does not disable here (the tool is on-demand and permission-gated, unlike OpenCode's auto-started servers, so it stays available until config says no), and custom servers for other languages are not supported yet — an unknown server entry (or a built-in `extensions` override) warns by name as not applied instead of being silently dropped. Surfaces: the tool is dropped from the turn registry when every server is disabled (General children inherit the same settings), a disabled server refuses by name before spawning in tool/`boc lsp` alike, `boc lsp --json` gains the config summary + per-server `enabled`/`configured_command`, `boc chat --dry-run` merged line and Settings merged-config row state it, `boc config get lsp`/inspection show the redacted summary, `boc import` carries boolean/object raw (the explicit trust act), DEMO merged row labelled. Honest limits: only the two built-in languages run (no broad server catalog, no custom servers, no definition/references tool), a variant's `stop` still does not round-trip on config re-save, children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 278 exactly (Cargo 750: 745 unit + 5 E2E; UI 1535/1535; DEMO check-ui 3355 executed checks; parity 16/24/4). Tests: Cargo 755 (750 unit: 114 CLI + 636 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1540/1540, DEMO check-ui 3360 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/lsp-config.png` (real CLI `boc lsp` output against a fixture, regenerated and inspected; configured rust command ran, project-disabled typescript refused by name, dry-run merged line visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 278

- **Config-declared model variants resolve; catalog reasoning options stay read-only** (rows 2/3/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official Models documentation (page text, crawled 2026-12-18) — variants are named per-model option sets selectable as `model#variant`, declared in v1 as `provider.<id>.models.<model>.variants` (object keyed by name, `{disabled: true}` removes one) and in v2 as `providers.<id>.models.<model>.variants` (array of `{id, settings, headers, body}`), with `capabilities.reasoning.effort` building same-named variants that explicit declarations override — but here a non-reasoning agent `variant:` was only named not applied. Now core `variants` parses both declared shapes plus `capabilities.reasoning.effort` (explicit wins, `default` adds none) from trusted/user config only (global `OPENCODE_CONFIG`/custom layers and the user's own config; project provider definitions stay ignored + warned, so a checkout cannot declare a spend-raising variant), and an agent's variant resolves against the exact provider/model it actually runs on — primary turn and subagent child alike — under explicit flag/UI picker and the agent's own fields, over standing config; a declared (or disabled) variant replaces the reasoning-level reading of its name, and unknown/disabled names are named not applied. Safety shape: declared overlays pass the round-230 allowlist only — arbitrary provider-body/header passthrough is refused by name with values never echoed, so a variant cannot override model/messages/tools/endpoint/headers/keys; a project agent choosing a trusted variant still tightens only on spend/behaviour fields for its child; Experiential Labs guards unchanged (low/high/max only, `parallel_tool_calls` stripped whoever set it, never sent). Models.dev `reasoning_options` (effort/toggle/budget_tokens) now parse defensively and display in explicit catalog browsing (`boc models --catalog` text/JSON, desktop catalog card) labelled read-only, not applied — fetched catalog data never changes a turn or its billing, and toggle/budget have no verified wire mapping in this OpenAI-dialect client, so declared `capabilities.reasoning.toggle`/`budget` warn by name as not applied too. Surfaces: `[agent variant …]` stderr/warning line, `boc chat --dry-run` text + JSON `variant` report, child sampling field names like `top_p (variant "deep")`, `boc models --json` `declared_variants` labels, Settings merged-config variant labels, DEMO catalog/merged rows labelled; field/variant names only, values never echoed. Honest limits: no fetched-catalog variant application (deliberate — no silent billing change), no reasoning toggle/budget wire fields, a variant's `stop` sequences apply live from declared config but do not round-trip if the app re-saves user config (stop text is never serialized), children are still inspect/fork only, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 277 exactly (Cargo 743: 738 unit + 5 E2E; UI 1530/1530; DEMO check-ui 3353 executed checks; parity 16/24/4). Tests: Cargo 750 (745 unit: 114 CLI + 631 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1535/1535, DEMO check-ui 3355 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/model-variants.png` (real CLI dry-run + models output against a fixture, regenerated and inspected; primary `fast` and child `deep` declared variants applied, declared labels listed). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 277

- **Named agent sampling applied to its subagent child** (rows 2/3/9 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official agents guide (page text, crawled 2026-12-18) — `temperature`/`top_p` are per-agent model configuration and extra agent options pass through as model options — but here a named agent's temperature/top_p/variant/options were reported not applied to its child and turn sampling rode along. Now core `plan_child_sampling` resolves the child's sampling field-by-field: an explicit turn choice (CLI flag / desktop Reasoning picker) always wins, the child agent beats standing config and the primary agent's fields (top-level temperature/top_p over `options:`, `options.reasoningEffort` over a reasoning-level `variant`), and the child provider — inherited turn provider or an applied agent model (round 276) — is resampled with the result (`ChatProvider::with_sampling_params`; `OpenAiProvider` clones the same endpoint/model/key/headers/retries, Experiential wire-safety net re-applied; a provider that cannot be resampled, or no turn sampling attached, runs on turn sampling and the header says so). Safety shape: a project agent tightens only on spend/behaviour fields — `max_output_tokens`, reasoning level and verbosity apply only at or below the turn's, `parallel_tool_calls` only `false`, `tool_choice` only `none` — so a checkout cannot make a delegated child bill more or force tool calls, while temperature/top_p/top_k/min_p/penalties/seed/stop/response-format apply as written; a user/global agent's fields apply whole, like its `model:`. Experiential Labs guards unchanged and now field-scoped: an agent `minimal`/`medium` level (or variant) is not applied and the turn value stands, `parallel_tool_calls` is stripped whoever set it, low/high/max only, never mapped; a valid agent level overriding a turn-config `minimal` lets an applied Experiential model run instead of falling back, while turn-set sampling the preset refuses still falls back to the turn model named. Surfaces: `[child sampling: …]` header line in success and failure reports (task delegation, `@mention` and command subtask alike, built-in overrides included), mention/command warnings, `boc chat --dry-run` text + JSON `sampling_applied`/`sampling_kept_turn`/`sampling_not_applied`/`sampling_stripped`/`sampling_note` (preview reads no key, contacts nothing), and the DEMO tasks card labelled; field names only — stop-sequence text and other values are never echoed. Honest limits: children are still inspect/fork only, summary generation remains explicit-only, no catalog variant resolution (a non-reasoning variant is named not applied), shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 276 exactly (Cargo 741: 736 unit + 5 E2E; UI 1525/1525; DEMO check-ui 3352 executed checks; parity 16/24/4). Tests: Cargo 743 (738 unit: 113 CLI + 625 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1530/1530, DEMO check-ui 3353 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/child-sampling.png` (real CLI dry-run output against a fixture, regenerated and inspected; explicit flag kept, user agent fields applied, project tighten-only refusals and JSON plan fields visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 276

- **Named agent `model:` applied to its subagent child** (rows 2/3/40 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official agents guide (page text, crawled 2026-12-18) — a subagent uses its configured model, or inherits the parent session's model when none is configured — but here a named agent's `model:` was reported not applied and every child ran on the turn model. Now core `plan_child_model` resolves it against the merged config (trusted providers only): a user/global agent's model applies to its child (task delegation, `@mention` and command subtask alike, built-in overrides included), while a project agent's model never redirects the child — project definitions tighten only, so a checkout cannot move a child's prompt/project context or billing to another provider whether the parent model delegated or the user mentioned it by name; it inherits the turn model and the report header names why. Malformed references (value never echoed), unknown providers, disabled/allowlist/`provider.use`-denied providers and unsafe/missing endpoints likewise inherit with the reason named — no provider is ever guessed, and a disabled agent still refuses before any of this. CLI and desktop build the applied child provider with the user's own key (env → keyring → literal config in the CLI; Settings/keyring/env/config in the shell; value never shown), turn sampling guarded for the applied preset (Experiential Labs: minimal/medium turn sampling falls back to the turn model with the reason named, `parallel_tool_calls` stripped and named, low/high/max only — guards unchanged); a missing key for a keyed provider also falls back, named. The delegating model sees the applied `provider/model` (or inherits) in the task tool description, the child report header states which model ran in success and failure alike, the desktop child card names it live, mention/command warnings and `boc chat --dry-run` (text + JSON `model_applied`/`model_provider`/`model_id`/`model_note`, preview reads no key and contacts nothing) state the plan, and `SubagentEvent` carries the actual provider/model so usage records against the model that really ran, priced from that preset's known models (parent stays accounting owner, child attribution unchanged). Honest limits: children are still inspect/fork only, the agent's temperature/top_p/variant/options still do not apply to the child (turn sampling rides along, named in the header when set), no catalog variant resolution, summary generation remains explicit-only, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 275 exactly (Cargo 738: 733 unit + 5 E2E; UI 1521/1521; DEMO check-ui 3349 executed checks; parity 16/24/4; no recurrence of round 275's transient core-test failure). Tests: Cargo 741 (736 unit: 113 CLI + 623 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1525/1525, DEMO check-ui 3352 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/child-model.png` (real CLI dry-run output against a fixture, regenerated and inspected; user agent model applied, project agent model inheriting with reason, JSON plan fields visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 275

- **Child-session usage attribution without double-counting** (rows 3/40 improve; counts unchanged **16 present / 24 partial / 4 missing**): rounds 273/274 left child spend visible only on the parent — `boc usage <child>` showed none of it, so what one delegation cost meant opening the parent and guessing its share. The accounting rule is now explicit: the parent session stays the accounting owner (`session_id`, kind `subagent`, so a turn's cost still includes its delegations) and each record additionally names the stored child session that ran the step (`child_session_id`, migrated in place; pre-275 rows and runs whose child was not stored stay unattributed — which child ran them is not guessed). Library/all, by-model, by-kind and recent totals count every record exactly once; the parent scope is unchanged; the child scope shows the attributed subset, so parent and child scopes overlap by design and must never be added together (every surface that shows a child scope says so). Attribution is validated in core (`record_usage_attributed`: subagent kind only, child must exist as a child of the owner, refusals store nothing) and threaded from the task tool (`SubagentEvent.child_session_id`, so parallel children attribute to themselves) through the CLI and desktop sinks; if attribution is refused at record time (child deleted mid-turn) the billed spend still lands on the parent unattributed with a note, never dropped. Deleting a child alone clears the attribution and keeps the parent's record; deleting the parent cascades both; session detail agrees with the usage scopes. Surfaces: `boc usage <child>` text labels the subset rule, `--json` recent rows carry `child_session_id` (null when unattributed), recent text names the child, `sessions show`/`delete` state the parent-owned rule, help states it; desktop usage panel notes the subset rule on a child session and labels attributed recent rows, DEMO mirrors the child scope over the mock children (labelled, persists nothing). Honest limits: children are still inspect/fork only (no continue-in-place or background runs), pre-275 child steps cannot be retro-attributed, a named agent's `model:` still does not apply to its child, summary generation remains explicit-only, no catalog variant resolution, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 274 exactly (Cargo 735: 730 unit + 5 E2E; UI 1518/1518; DEMO check-ui 3348 executed checks; parity 16/24/4). Tests: Cargo 738 (733 unit: 113 CLI + 620 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1521/1521, DEMO check-ui 3349 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/usage-json.png` (real CLI output against a fixture DB, regenerated and inspected; child-scope subset line, recent-row child attribution and `child_session_id` in JSON visible, library still 7 calls). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 274

- **Child-session content in cross-session search** (rows 3/14 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 246 stored every subagent run as a child session but left its content unsearchable — finding what a child actually said meant opening the parent and each child by hand. Now core `SessionStore::search` scans children beside top-level sessions (`list_all`, same title/project/message/tool-call text, stored system messages still excluded in children exactly as at top level) and every child hit carries `parent_session_id`/`parent_title`/`agent_name` (`SessionSearchHit::is_child`; older payloads without the fields read as top-level), so a child hit is never mistaken for a top-level session. The boundaries are stated and tested: children still stay out of the top-level list/stats/bulk surfaces, terms are ANDed within one session only (a parent term plus a child term matches neither), the parent's title is not part of the child's searchable title text (the agent name is), and an archived child is found flagged both ways. Surfaces: `boc sessions search` text labels `[subagent child · @<agent> · parent: <title>]` (pinned/archived combine, never hide it), `--json` adds the linkage fields (null at top level) with `state: "child"`, help states it; desktop search hits show `subagent child · @<agent> · parent “<title>”` in the meta line, `/search` status/toast and Settings help state the scope, and opening a child hit seeds `knownChildSessions` from the hit first — without that, a child whose parent was never opened would resolve as no session, hiding the child bar and the inspect-only send guard; the shell's real sibling list then replaces the seed. DEMO search mirrors core over the mock children (labelled, persists nothing). Honest limits: children are still inspect/fork only (no continue-in-place or background runs), child usage still records on the parent session as kind `subagent` (round 273; child-session `boc usage <child>` shows none of it), a named agent's `model:` still does not apply to its child, summary generation remains explicit-only, no catalog variant resolution, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 273 exactly (Cargo 733: 728 unit + 5 E2E; UI 1514/1514; DEMO check-ui 3346 executed checks; parity 16/24/4). Tests: Cargo 735 (730 unit: 113 CLI + 617 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1518/1518, DEMO check-ui 3348 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/list-search-json.png` (real CLI output against a fixture DB, regenerated and inspected; child text label, `state: "child"` and parent linkage in JSON visible, top-level list omitting the child). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 273

- **Subagent-child usage recorded by kind** (rows 3/40 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 272 left one stated limit — delegated child steps recorded as plain `turn`, indistinguishable from primary steps, so delegation spend could not be separated from the parent's own. Children run on the turn provider/model (a named agent's `model:` is not applied to its child, round 220), so attribution to that provider/model was already exact; what was missing was the label. Now `subagent` is a fifth usage kind (`USAGE_KINDS`, unknown kinds still refused by name at record time): the CLI and desktop task-tool event sinks collect child `Usage` events separately from primary steps — model delegation, `@mention` and command-subtask children all ride the same sink — and record them against the parent session with kind `subagent`, same provider/model and same known-pricing-only cost resolution as the turn (config override > provider-reported > free flag/`:free`; otherwise unknown and counted, never invented). Recording against the parent (not the round-246 child session) keeps a turn's cost including its delegations; the by-kind split shows the child share. Surfaces: `boc usage` per-kind lines and `[subagent]` recent-row labels (not `[subagent job]` — a child step is not a system-agent job), `--json` `by_kind`/recent `kind`; desktop usage panel whitelist + `subagent ·` recent label, DEMO mock splits its turn total into 10 primary + 2 child calls with totals unchanged. Honest limits: child usage still records on the parent session, not the child session (child-session `boc usage <child>` shows none of it), a named agent's `model:` still does not apply to its child, summary generation remains explicit-only, no catalog variant resolution, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 272 exactly (Cargo 733: 728 unit + 5 E2E; UI 1514/1514; DEMO check-ui 3344 executed checks; parity 16/24/4). Tests: Cargo 733 (728 unit: 112 CLI + 616 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1514/1514, DEMO check-ui 3346 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/usage-json.png` (real CLI output against a fixture DB, regenerated and inspected; `kind: subagent` line, `[subagent]` recent label and by-kind JSON visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 272

- **System-agent job usage recorded by kind** (rows 2/9/25/40 improve; counts unchanged **16 present / 24 partial / 4 missing**): rounds 269–271 stated the limit plainly — title, compaction and summary job calls billed tokens nobody recorded, because non-streaming replies dropped their `usage` object (only streamed turn steps recorded). Now plain calls keep provider-reported usage end to end (`parse_chat_response_with_usage`, `OpenAiClient::chat_with_usage`, `ChatProvider::chat_plain_with_usage` defaulting to no usage for providers that cannot surface it) and every job records against the session it served with a `kind` (`turn`/`title`/`compaction`/`summary`; new `usage_events.kind` column migrated in place, legacy NULL rows and older payloads read as `turn`, unknown kinds refused at record time). Attribution is to the provider/model that actually ran the job — compaction inside a run emits a distinct `AgentEvent::JobUsage` (labelled small provider, or unlabelled = the turn-provider fallback) so it is never misattributed to the turn model, and a failed/empty small-model attempt plus its fallback both record, since both billed; title/summary usage records even when the reply is unusable, and `boc sessions summarize` reports it in text + JSON (`usage.recorded`) while the desktop outcome carries `usage_*` fields the `/summarize` toast names only when the shell reports them. Pricing follows the existing honesty rules exactly (config override > provider-reported > free flag/`:free`; otherwise unknown and counted, never invented), and a provider reporting no usage still records nothing. Surfaces: `boc usage` text gains per-kind lines when a job has recorded anything (turn-only libraries read as before) and `[<kind> job]` labels on recent rows, `--json` gains `by_kind` + recent `kind`; the desktop usage panel shows the by-kind split and kind labels (whitelisted, DEMO mock carries title/summary jobs), Settings' small-model row states the recording. Honest limits: summary generation remains explicit-only (no automatic/background billed calls), subagent-child usage still attributes to the turn provider/model as before, no catalog variant resolution, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 271 exactly (Cargo 728: 723 unit + 5 E2E; UI 1509/1509; DEMO check-ui 3341 executed checks; parity 16/24/4). Tests: Cargo 733 (728 unit: 112 CLI + 616 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1514/1514, DEMO check-ui 3344 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/usage-json.png` (real CLI output against a fixture DB, regenerated and inspected; by-kind lines, `[summary job]` recent label and legacy-row-as-turn visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 271

- **Summaries in export/backup/fork** (rows 2/9/14 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 270 stored an explicit session summary but it stayed behind on export, backup and fork — exactly the copies meant to preserve a session. Now the stored summary travels everywhere the transcript does: a `## Session summary` Markdown section and a JSON `summary` object (text/model/covered-message count/timestamp/stale flag, stale named never hidden) in session export, restored on import and whole-library backup/restore with its original provenance (manifest + verify report `summary`/`has_summary`/`summaries`, restore reports `summaries_restored`), and copied by a **full** fork only — a truncated fork gets none, because the summary would describe messages past the branch point (CLI fork text/JSON says `summary_copied` and names the truncated case). Import treats the summary as untrusted text like everything else in the file: over the 4,000-char stored cap, empty, or missing/negative provenance refuses by name, controls are sanitized, the model label is cleaned, and it is display-only — never fed to a model as instructions; older exports without the field import exactly as before. Duplicate safety follows: exact-duplicate matching now includes the summary (text/model/count; timestamp is bookkeeping), so `--skip-duplicates` can never skip away a summary the stored copy lacks, dedupe prefers a summary-carrying keeper, warns when a copy carries one the keeper does not duplicate, and never delete-archives such a copy. Desktop: native export reports `has_summary` in the toast, the DEMO/older-shell fallback fetches the stored summary show-only and carries the same object/section (an older shell without `summarize_session` is named in the toast instead of dropping it silently), `/export status` and Settings/help state the rule. Honest limits: summary generation is still explicit-only (no automatic/background billed calls), usage for the summary call is still not recorded, no catalog variant resolution, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 270 exactly (Cargo 725: 720 unit + 5 E2E; UI 1508/1508; DEMO check-ui 3338 executed checks; parity 16/24/4). Tests: Cargo 728 (723 unit: 112 CLI + 611 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1509/1509, DEMO check-ui 3341 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/export-import.png` (real CLI output against a fixture DB, regenerated and inspected; summary included/restored lines visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 270

- **Session summary job — `agents.summary`** (rows 2/9/14 improve; counts unchanged **16 present / 24 partial / 4 missing**): round 269 made `title`/`compaction`/`summary` hidden built-ins but `agents.summary` still warned as not applied — there was no session-summary job. OpenCode defines the summary agent as a hidden primary system agent that creates session summaries (official agents guide, page text crawled 2026-12-18); here it now runs **explicitly only**, never automatically per turn, because a background billed call after every turn is exactly the surprise spend this app avoids — the user asking is the consent. A trusted layer's (user > `OPENCODE_CONFIG` > global; `agents` beats `agent`) `summary` entry governs it ahead of `small_model` with the same shape as the other jobs (`model` string or v2 object, literal/confined `{file:...}` `prompt`/`system` 8k cap never serialized, `disable`/`disabled` refuses, variant/temperature/options/permission/tools warn by name as not applied — plain provider call, no tools, no sampling, Experiential guards intact); project entries are ignored with a warning, and with neither `agents.summary.model` nor `small_model` configured the command refuses instead of silently billing the turn model. Surfaces: `boc sessions summarize <id> [--show] [--json]` (bare generates + stores + prints; `--show` prints the stored summary and contacts nothing; id may be a unique prefix; completions/help know it), desktop `/summarize [show]` (slash/palette, waits mid-turn, renders the summary with model + covered-message count + stale flag), `sessions show` (text + JSON summary/stale), dry-run `summary_agent` (names/source/disabled/prompt-configured/explicit-only, a turn never runs it), Settings small-model row. The transcript excerpt is bounded (24k chars head+tail with omission marker, per-message cap, system messages and reasoning excluded, tool calls named without arguments, images counted not sent) and the stored summary is capped/sanitized (4k chars) in a `session_summaries` table beside the session (point-in-time message count, cascade on delete, summarizing does not bump activity; stale when the session changed since). Honest limits: not automatic (deliberate deviation from an auto-running summary agent, stated in help/UI), summaries are not in session export/backup/fork yet, usage for the summary call is not recorded (same as title calls), no catalog variant resolution or Models.dev cheaper-model default, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 269 exactly (Cargo 720: 715 unit + 5 E2E; UI 1502/1502; DEMO check-ui 3332 executed checks; parity 16/24/4). Tests: Cargo 725 (720 unit: 112 CLI + 608 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1508/1508, DEMO check-ui 3338 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/session-summary.png` (DEMO, regenerated and inspected; simulated summary rendered in near-black). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 269

- **Hidden system agents — `title` / `compaction` / `summary`** (rows 2/9/25 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official agents + config + V1-migration guides (page text, crawled 2026-12-18) — OpenCode has three hidden system agents (compaction, title, summary; primary mode, not selectable), and v2 migrates `small_model` to `agents.title.model`, but here a migrated config's `agents.title.model` was just a selectable custom agent and both jobs always shared `small_model`. Now all three are built-ins (9 total, forced hidden, description inherited on override, v2 `system`/`disabled` spellings accepted) and refuse by name as primary/subagent/command/`default_agent`/`@mention`. A trusted layer's (user > `OPENCODE_CONFIG` > global; `agents` beats `agent`) `title`/`compaction` entry governs its own job ahead of `small_model`: `model` as `provider/model[#variant]` or the v2 `{providerID, model, variant}` object, a literal or config-tree-confined `{file:...}` `prompt`/`system` (8k cap, never serialized into listings), and `disable`/`disabled` (disabled title = no title call, derived title stands; disabled compaction = no summary call at all, extractive summary — not a silent turn-model call). An unresolvable agent model warns and falls back to `small_model`, then the turn model/derived title; project entries are ignored with a warning (a checkout must not redirect titles/summaries or poison the compaction prompt stored in history); variant/temperature/options/permission/tools warn by name as not applied (plain provider calls, no sampling — Experiential guards intact); `agents.summary` warns as not applied (no session-summary job here yet). Surfaces: CLI + desktop turns, dry-run `title_agent`/`compaction_agent` (names/source/disabled/prompt-configured only), Settings small-model row, `boc agents` (builtin_count 9, hidden flags). Honest limits: no Models.dev cheaper-model default when nothing is configured (OpenCode tries a cheaper provider model — choosing one here would invent pricing/heuristic data and could silently bill a different model, so the turn model/derived title still covers), no catalog variant resolution, Markdown `title.md` overrides list as hidden but only trusted JSON entries govern the jobs, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 268 exactly (Cargo 717: 712 unit + 5 E2E; UI 1501/1501; DEMO check-ui 3330 executed checks; parity 16/24/4). Tests: Cargo 720 (715 unit: 112 CLI + 603 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1502/1502, DEMO check-ui 3332 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/small-model.png` (DEMO, regenerated and inspected; title/compaction agent jobs visible in the small-model row). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 266

- **Nested skill grouping directories** (rows 5/6/20 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official skills guide (page text, crawled 2026-12-18) — `SKILL.md` may be nested in grouping directories (`teams/release/SKILL.md` is the `release` skill), Markdown files must sit at the source root, a directory containing `SKILL.md` is one skill and is not searched for more, hidden files/directories and `node_modules` are skipped, and the search stops six directories below the source root. The one-level loader here silently missed every grouped skill. Now one recursive loader serves all sources — discovered (project `.boc`/`.opencode`/`.claude`/`.agents`, user + compat), round-265 configured directories, and plugin skills — walking sorted depth-first so same-name resolution stays deterministic and existing source precedence is unchanged; `base_dir`/resources come from the actual skill folder, symlinked grouping directories and skill files are never followed (named in the catalog errors), and a per-source cap of 2048 scanned directories stops a huge configured tree walk, named rather than silent. CLI help and the `boc skills` empty hint name the nested form; the DEMO configured skill now sits at `teams/team-review/SKILL.md`. Honest limits: HTTP skill catalogs are still **not fetched** (round 265), frontmatter `name` still wins over the folder name with a mismatch warning (OpenCode's path-ID/display-name split is not adopted; existing behaviour preserved), the lowercase `skill.md` fallback is retained, skill bodies remain guidance rather than permissions, and the shell is uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 265 exactly (Cargo 705: 700 unit + 5 E2E; UI 1489/1489; DEMO check-ui 3320 executed checks; parity 16/24/4). Tests: Cargo 710 (705 unit: 111 CLI + 594 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1493/1493, DEMO check-ui 3321 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/merged-config.png` (DEMO, regenerated and inspected; skills segment visible in the merged row). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 265

- **Configured `skills` directories** (rows 5/6/20 improve; counts unchanged **16 present / 24 partial / 4 missing**): `skills` entries (v2 array / v1 `{paths, urls}`) combine live across layers, explicit entries outrank discovered sources with a later entry winning, project entries confined canonically inside the project, missing/not-a-directory named, HTTP catalogs named not fetched. (Closed-section restored in round 266; the row-20 update and full text landed in round 265 — see CHANGELOG.)

## Closed in round 264

- **Compaction `tail_turns`** (rows 5/6/25 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official compaction + V1-migration guides (page text, crawled 2026-12-18) — v1's `compaction.tail_turns` (maximum recent user turns kept verbatim beside the summary, following assistant/tool messages included) was warned as not applied here, so a migrated config's turn cap was silently dropped. OpenCode v2 dropped the field (warns and ignores it, as with `prune`); like `prune` (round 233) the v1 spelling is honoured here so migrated configs keep the retention they asked for. Now `tail_turns` (integer 0–10,000; wrong-typed/out-of-range warns by name, value never echoed) caps the kept tail at the start of the Nth-from-last user turn, on top of the `keep.tokens`/message-count tail — both caps apply, whichever keeps less, in the summary plan and in prune's protected tail; the cap alone can make older turns summarizable even when the count tail covers everything, `0` keeps no turn verbatim, a cap at/above the turn count is no cap, a prior compaction summary is not a user turn and never consumes the budget, and the orphan-tool extension still pulls an issuing assistant in. Merged field-for-field across the same trusted layers as round 233 (global / `OPENCODE_CONFIG` under user config, per-field source; project `compaction` still ignored + warned). Surfaces: merged summary + Settings row (`tail_turns 3 (from …)`), doctor, CLI turn note (threshold + keep tail + turn cap), config inspection/`config get` (shown as stored when usable, dropped with a warning otherwise); `boc import` already carried the object raw. Honest limits: `compaction.background` (summary written ahead of time, on by default in OpenCode v2) still warns as not applied — it would spend billed summary calls before compaction is due, so it is not adopted silently; manual `/compact` keeps its explicit recent-message count and does not consult `tail_turns`; shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 263 exactly (Cargo 699: 694 unit + 5 E2E; UI 1484/1484; DEMO check-ui 3313 executed checks; parity 16/24/4). Tests: Cargo 700 (695 unit: 111 CLI + 584 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1484/1484, DEMO check-ui 3314 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/compaction-config.png` (DEMO, regenerated and inspected; tail_turns segment visible in the merged row). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 263

- **Compaction `keep.tokens` + `buffer`** (rows 5/6/25 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official config + compaction guides (page text, crawled 2026-12-18) — the v2 compaction spellings were warned as not applied here, so a migrated config's recent-tail size and free-window share were silently dropped. Now `compaction.keep.tokens` (non-negative integer, capped 2,000,000; v1 `preserve_recent_tokens` is its alias, `keep.tokens` wins within a layer with a disagreement warning) keeps roughly that many estimated tokens of recent non-system conversation beside the summary instead of the fixed 12-message tail — in the summary plan and in prune's protected tail, still extended backwards so the tail never starts with an orphan tool result, `0` keeps none, and a tail covering everything summarizes nothing. `compaction.buffer` (percentage string `"1%"`–`"99%"`, decimals to two places stored exactly as basis points, or an integer token count) sets the window share kept free: `20%` of a 128k window compacts at ~102k (OpenCode's own example), a token buffer at/over the window is ignored for the default rule as OpenCode documents, and an unknown window applies either form to the 100k default base so the setting still bites. `buffer`/`reserved` merge as one setting in two spellings — a layer setting either replaces the other, `buffer` wins within a layer — across the same trusted layers as round 233 (global / `OPENCODE_CONFIG` under user config, field-for-field with per-field sources; project `compaction` still ignored + warned, a checkout does not decide when history is summarized). Surfaces: merged summary + Settings row (`buffer 12.5% (from …), keep.tokens 15000 (from …)`), doctor, CLI turn note (threshold + keep tail), config inspection/`config get` (both spellings shown as stored, precedence named, unknown sub-keys by name only, values of unknown keys never shown); `boc import` already carried the object raw. Honest limits: token counts are the existing ~4-chars/token estimate, not a tokenizer, so the kept tail is approximate; OpenCode's default buffer (15%, at least 16k) is deliberately not adopted — unset still means the pre-233 rule (80% of a known window, else 100k); `compaction.background` (summary written ahead of time) and v1 `tail_turns` still warn as not applied; manual `/compact` keeps its explicit recent-message count and does not consult `keep.tokens`; shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 262 exactly (Cargo 694: 689 unit + 5 E2E; UI 1484/1484; DEMO check-ui 3312 executed checks; parity 16/24/4). Tests: Cargo 699 (694 unit: 111 CLI + 583 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1484/1484, DEMO check-ui 3313 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/compaction-config.png` (DEMO, regenerated and inspected; buffer/keep.tokens segment visible in the merged row). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 262

- **MCP OAuth extra fields — `callback_port` / `redirect_uri` / `auth_server_metadata_url` / `client_secret`** (rows 5/6/10 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official MCP-servers docs (page text, crawled 2026-12-18) — the four v2 pre-registered-client fields were silently dropped here, so a confidential client, a fixed callback port/redirect, or a server with no protected-resource metadata could not sign in as configured. Now all four apply in desktop sign-in (catalog + installed/custom, one flow): `callback_port` (1–65535) binds that exact loopback port and a taken/privileged port fails by name with no silent ephemeral fallback; `redirect_uri` must be plain http on a loopback host (127.0.0.1/localhost/[::1]) with a non-root path and no credentials/query/fragment, its port and `callback_port` must agree, and a portless URI takes `callback_port` (inserted into the URI sent) or refuses; `auth_server_metadata_url` (https, http only on loopback, no credentials/query/fragment) is fetched directly instead of protected-resource discovery and validated like a discovered document (https endpoints, PKCE S256); `client_secret`/`clientSecret` is sent only in the token request body at sign-in/refresh. Secret handling: a configured secret is carried **in memory only** — `skip_serializing`, redacted in Debug, presence-only on every listing, never written to any file by this app; durable spellings are `client_secret_env` (our stored env-var name) or `client_secret: "{env:NAME}"` in the declaring layer (trusted layers substitute it in memory; a missing variable refuses by name instead of falling back to a public client), a literal secret in `config.json` warns in inspection and is dropped by any save (including sign-in's own registration save — use the env spelling), `boc import` carries the three non-secret fields plus an `{env:NAME}` secret as `client_secret_env` and never copies a literal, and a secret without a `client_id` refuses. Fields parse from trusted OpenCode layers (project MCP still never contributes), `mcp.json`, and user `config.json`, merge field-for-field (the secret pair moves as a unit), validate in `problem()`/inspection/desktop sign-in before anything is contacted, and list by port/presence only (`boc mcp installed|check` text+JSON notes, config inspection summary, merged summary + Settings row, desktop card notes). Honest limits: headless CLI still never signs in or refreshes (fields are listing/validation only there), no CIMD (a configured `redirect_uri` disabling it is moot — dynamic registration registers the configured redirect instead), no paste-the-callback-URL prompt for SSH/container sign-in, a metadata document's own issuer is trusted as-is (no cross-check against a previously saved issuer — the URL must come from trusted/user config), catalog entries get these fields only if the user's own config stub declares them, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 261 exactly (Cargo 685: 680 unit + 5 E2E; UI 1480/1480; DEMO check-ui 3308 executed checks; parity 16/24/4; one flaky local-server web test failed once and passed on rerun). Tests: Cargo 694 (689 unit: 111 CLI + 578 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1484/1484, DEMO check-ui 3312 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/mcp-installed.png` (DEMO, regenerated and inspected; OAuth sign-in field notes visible on the acme-docs card). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 261

- **OpenCode v2 MCP server fields — `disabled` / `oauth: false` / `cwd` / `protocol` / `codemode` / `pool`** (rows 5/6/10 improve; counts unchanged **16 present / 24 partial / 4 missing**): verified against OpenCode's official MCP-servers docs (page text, crawled 2026-12-18) — several v2 per-server fields were silently wrong here: `disabled: true` (the v2 do-not-connect switch) was ignored, so a server disabled in OpenCode connected here; `oauth: false` (header/API-key servers) was a load problem in trusted/mcp.json layers, marked the entry OAuth, and failed the whole user `config.json` load; local `cwd` and `environment` were dropped on import/config; `protocol`/`codemode`/`pool` vanished. Now `disabled` applies everywhere (either disable spelling sticks, wrong-typed disables + load problem, desktop catalog Connect refuses a configured disable/problem before installing/spawning/contacting), `oauth: false` means header/API-key credential with no browser sign-in and no stored-token read (twin-file stick, overlay precedence, explicit `auth: oauth` + `oauth: false` in one entry is a named contradiction), local `cwd` resolves relative to the workspace / `~/` from home / absolute as written at CLI + desktop installed/catalog spawns (missing directory refuses by name before spawning; trusted-layer `{env:…}` substitution; remote `cwd` noted as ignored), and `environment`/`env` + command-array load in user config (manual serde, round-trips `oauth: false`/`disabled: true`). `protocol: legacy` is exactly what this client speaks, `protocol: auto` gets the legacy fallback with a named note (no `server/discover` probe), and a required `protocol: 2026-07-28` refuses by name instead of silently downgrading; `codemode: false`/`pool: false` are this app's behaviour, explicit `codemode: true`/`pool: true` are named as not applied in `InstalledMcpServer::notes()` on every listing (`boc mcp installed|check` text+JSON, config inspection summary, merged summary + Settings row, desktop card notes + `OAuth off · header/API key` label) instead of silently ignored. `boc import` carries all of them (usable shapes only). Safety: project config still cannot add MCP servers at all, values never echoed beyond the user's own cwd/command on CLI listings (desktop DTO carries presence + notes only), env/header values names/counts only. Honest limits: no Code Mode `execute` tool, no cross-directory connection pooling, no 2026-07-28 revision/probe, OpenCode's defaults (`codemode: true`, remote `pool: true`, `protocol: auto`) are stated in docs rather than noted on every server that never wrote them, extra OAuth fields (`callback_port`/`redirect_uri`/`auth_server_metadata_url`/`client_secret`) still not applied, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 260 exactly (Cargo 682: 677 unit + 5 E2E; UI 1476/1476; DEMO check-ui 3303 executed checks; parity 16/24/4). Tests: Cargo 685 (680 unit: 111 CLI + 569 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1480/1480, DEMO check-ui 3308 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/mcp-installed.png` (DEMO, regenerated and inspected; disabled/oauth-off card + codemode/pool notes visible). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 260

- **Global MCP timeouts** (rows 5/6/10 improve; counts unchanged **16 present / 24 partial / 4 missing**): OpenCode's global MCP timeout defaults were ignored here — only a per-server scalar `timeout` (round 227) bounded requests, a per-server `timeout` object was a load problem in trusted layers and failed the whole user config load through the scalar alias, and `mcp.timeout` in a v1-shaped file parsed as a server named "timeout". Now the v2 `mcp.timeout` object (`startup`/`catalog`/`execution`, ms) and the v1 `experimental.mcp_timeout` integer (catalog + execution, OpenCode's migration; native object wins per field within a layer), plus our user-config top-level `mcp_timeout`, merge live field-for-field from trusted layers (global / `OPENCODE_CONFIG`) under user config, re-read per listing/turn, never persisted (`crates/core/src/mcp.rs` `McpTimeoutSettings`/`parse_mcp_timeouts_root`, `merged_config.rs`); a project value is ignored with a warning (a checkout must not stall or starve the user's MCP servers; project MCP servers were already ignored). Precedence per purpose: explicit CLI `--timeout` (uniform) > scalar per-server `timeout` (wins every purpose) > per-server `timeout` object field > global default > caller default (120s CLI, shell default desktop). The transport picks the purpose from the JSON-RPC method (`initialize` → startup; `tools/list`/`resources/list`/`resources/templates/list`/`prompts/list`/`completion/complete` → catalog; tool calls, prompt retrieval, resource reads, subscribe → execution; HTTP idle-stream header wait stays `min(startup, 5s)`), in CLI chat/check/complete/subscribe/prompt/resource paths and desktop catalog/installed/OAuth connects (the installed entry carries the stamped global defaults). Surfaces: Settings → Project context merged row, `boc chat --dry-run`, `boc mcp installed|check` (text + JSON `timeouts`), doctor, `boc config get|show|validate mcp_timeout` (usable fields only), `boc import` carries `mcp.timeout` + per-server objects (usable fields only); wholesale set/unset refuses (structured key). Safety: bounds stay 100–600000ms per purpose (OpenCode's 12-hour execution default is deliberately not honoured — a hung server must not stall a turn past ten minutes; out-of-range warns/refuses by field name, values never echoed beyond counts), bad per-server object fields list as a problem and never connect half-configured, `mcp.timeout` is no longer a phantom server (unless it carries type/command/url). Honest limits: no OpenCode 2-second startup wait/skip or cached-tools background connect (connect still waits for initialize + catalog within the startup/catalog timeouts), no `pool`/`protocol`/`codemode` MCP keys, catalog servers get global defaults only through their installed entry (Connect installs first), shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 259 exactly (Cargo 679: 674 unit + 5 E2E; UI 1471/1471; DEMO check-ui 3299 executed checks; parity 16/24/4). Tests: Cargo 682 (677 unit: 111 CLI + 566 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1476/1476, DEMO check-ui 3303 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/merged-config.png` (DEMO, regenerated and inspected; timeout prose visible, values asserted in scene DOM). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 259

- **MCP watched-update OS notification** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 258 made notification polling background, but a watched-resource update while the window was away only toasted in-app — no OS notification, stated everywhere. Now a **separate opt-in** (`boc.notifyMcpUpdates`, off by default; consent to turn-complete alerts is not consent to server-driven ones) posts one fixed generic OS notification when a subscribed resource updates while the window is hidden or unfocused (`ui/app.js` `maybeNotifyMcpUpdate`/`mcpUpdateNotificationDue`/`setNotifyMcpUpdates`/`mcpNotifyStatusText`): Settings → Desktop checkbox + status line, `/notify mcp [status|on|off]` in the composer (explicit, never a toggle, works mid-turn; `/notify mcp test`/extra words refuse unrepeated), and palette toggle/status. Safety: only the kind (`"mcp-update"`) crosses the bridge — the server name and resource URI are server-supplied and never leave the app; the shell owns the fixed wording ("Watched resource updated" / "An MCP resource you are watching changed.", `notification_copy` in `src-tauri/src/main.rs`, whose unknown-kind error no longer echoes its input); a whole poll batch coalesces to one notification and the gate enforces at most one per 30 seconds, so a spammy server cannot flood the OS; `list_changed` catalog refreshes do not notify; failures warn once; DEMO simulates and persists nothing; notifications are still shown to the user only — never injected into a session. Honest limits: off unless opted in, nothing fires while the window is focused (the in-app toast is the signal then), polling still starts only once a server is connected in the desktop (no auto-connect on app start), an `http-reply-only` server still only queues notifications on a reply, no push into a session, and the shell is uncompiled on this VM (webkit2gtk/gtk), DEMO/UI-tested. Baseline verified first and matched round 258 exactly (Cargo 679: 674 unit + 5 E2E; UI 1465/1465; DEMO check-ui 3296 executed checks; parity 16/24/4). Tests: Cargo 679 (674 unit: 111 CLI + 563 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1471/1471, DEMO check-ui 3299 executed checks, clippy/fmt clean (shell rustfmt-checked, edition 2021). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO, regenerated and inspected). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 258

- **MCP background notification polling** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 257 made a `list_changed` notification auto-refresh its catalog, but desktop polling still stopped when the catalog modal closed — a watched-resource update or a `list_changed` arriving while the user was back in the chat waited queued for the next open, stated everywhere. Now, while any MCP server stays connected, the UI keeps draining the notification queue in the background (`ui/app.js` `ensureMcpNotificationPolling`/`mcpNotificationPollDue`): 2s cadence with the catalog open, 10s with it closed, an in-flight poll is never overlapped, and polling stops at the last disconnect. A watched update toasts as before; a refreshed/failed auto-refresh toasts when the modal is closed and lands on the card either way; a background refresh updates the catalog state the slash/`@` menus read without rendering a hidden modal, and refreshed tools apply from the next turn (every call still permission-gated). The shell is unchanged apart from its doc comment: the same zero-wait drain, an `mcp.use` policy deny still refuses the poll before any request, notification params are never forwarded, notifications are shown to the user only — never injected into a session — and only a `list_changed` triggers list calls (coalesced and capability-gated as in round 257; nothing is called, read or executed). Honest limits: polling starts once the catalog has been listed with a connected server (connect/subscribe/OAuth completion all list it; there is still no auto-connect on app start, so nothing polls before the first connect), there is no OS notification and no push into a session (in-app toast + card lines only), an `http-reply-only` server still only queues notifications on a reply — background polling cannot invent delivery the transport does not have — and the shell is uncompiled on this VM (webkit2gtk/gtk), DEMO/UI-tested. Baseline verified first and matched round 257 exactly (Cargo 679: 674 unit + 5 E2E; UI 1462/1462; DEMO check-ui 3294 executed checks; parity 16/24/4). Tests: Cargo 679 (674 unit: 111 CLI + 563 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1465/1465, DEMO check-ui 3296 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO, regenerated). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 257

- **MCP `listChanged` auto-refresh** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): rounds 251–256 delivered server notifications (stdio idle, HTTP idle stream, bounded reconnect) but a `notifications/{tools,resources,prompts}/list_changed` note only landed on the card — the connect-time tools/prompts/resources snapshots stayed stale until a manual reconnect, stated everywhere. Now the named catalog re-lists itself (`crates/core/src/mcp_client.rs` `McpListChangedPlan`/`refresh_catalogs`/`refresh_for_notifications`/`apply_catalog_refresh`): exact-method classification, duplicates in one drained batch coalesce to one re-list per catalog (a spammy server costs at most one list per catalog per batch, bounded by the caller's poll cadence), resources/prompts only refresh when that capability was advertised, and only list calls run (`tools/list`, `resources/list` + templates, `prompts/list` — nothing is called, read or executed). A failed re-list keeps the old snapshot and reports a label only, never server error text. Desktop: polling widened from subscribed-only to every connected server while the catalog modal is open, the shell fetches without its connection lock and applies under it only if that exact connection is still live (a disconnect/reconnect mid-fetch inherits nothing), refreshed tools register on the next turn (an in-flight turn keeps its registry; every refreshed tool still passes the permission gate and an `mcp.use` policy deny still refuses the poll before any request), prompts join the slash menu and resources/templates the `@` menu and subscribe buttons, and the card states the auto-refresh plus its boundary with refreshed/failed lines. CLI: `boc mcp subscribe` refreshes during the watch and reports `refreshed_catalogs`/`refresh_failed_catalogs` in JSON (text lines too; the one-shot watch proves/reports the refresh rather than feeding a later turn — CLI chat already connects fresh per invocation). Honest limits: polling still only while the desktop catalog modal is open (a `list_changed` arriving while it is closed waits queued for the next open; no background push into a session or OS notification), shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 256 exactly (Cargo 676: 671 unit + 5 E2E; UI 1459/1459; DEMO check-ui 3292 executed checks; parity 16/24/4). Tests: Cargo 679 (674 unit: 111 CLI + 563 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1462/1462, DEMO check-ui 3294 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO, regenerated). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 256

- **MCP idle-stream reconnect / `Last-Event-ID` resumability** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 254 opened the streamable-HTTP idle GET stream, but a server that later closed it (restart, proxy timeout, its own idle policy) left the connection reply-piggyback-only until a manual reconnect, stated everywhere. Now an accepted stream that ends is reopened automatically and boundedly (`crates/core/src/mcp_client.rs` `run_idle_stream`/`sse_event_meta`/`idle_reconnect_delay`): the last SSE `id:` is carried back as `Last-Event-ID` (only a header-safe token is kept — 1–256 visible ASCII, no spaces/control; an unsafe id is ignored, never echoed, an empty `id:` clears it; replay/resumability is the server's to honour, we never claim it), the server's `retry:` hint is clamped (100ms–60s) and used as a floor on a 1s-doubling backoff capped at 30s, and 5 consecutive failures (a refused/errored reconnect GET, or an accepted stream ending without queueing a notification) end it honestly reply-only — a queued notification resets the count, so a healthy watch whose server periodically closes the stream keeps resuming. The reconnect GET carries the same session id (shared, so a POST-rotated session is picked up), negotiated protocol version, configured headers and bearer token as POSTs, header wait still `min(timeout, 5s)`. Honest limits: a server that refuses the first GET (405 and friends) is never retried, shutdown/drop never reconnects, an overflowing >1 MiB event ends the stream without reconnect, while reconnecting the delivery label drops to `http-reply-only` (polling still waits up to its timeout, delivery may resume — no push is claimed in between), polling still only while the desktop catalog modal is open, no `listChanged` auto-refresh, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Copy updated where the label is stated: `boc mcp subscribe` text + JSON note, `boc mcp check` notifications line, desktop card delivery sentence, DEMO `?scene=mcp-subscribe` message. Baseline verified first and matched round 255 exactly (Cargo 673: 668 unit + 5 E2E; UI 1457/1457; DEMO check-ui 3290 executed checks; parity 16/24/4). Tests: Cargo 676 (671 unit: 111 CLI + 560 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1459/1459, DEMO check-ui 3292 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO, regenerated). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 255

- **Desktop custom MCP OAuth sign-in** (row 10 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 253 gave installed non-catalog servers desktop cards, but a custom OAuth server could only reuse a stored unexpired token — browser sign-in was catalog-entry based, so a server added with `boc mcp add --oauth`, imported, or named in a trusted OpenCode layer could never be signed into in the app (and the CLI's "sign in in the app" advice was false for it). Now its card offers **Sign in & connect** and runs the same flow as a catalog entry (shell `McpOAuthTarget` — one flow, catalog or installed): stored token reused, expired token refreshed, otherwise protected-resource/authorization-server discovery + dynamic registration or the entry's declared pre-registered client, PKCE with loopback redirect, tokens in the OS keyring, then connect with the configured headers/timeout into the same live map (tools/prompts/resources/subscriptions in desktop turns), completion via `mcp://oauth-complete`, `pending_oauth` shown on the card while the browser step is in flight, and Disconnect now also signs out (tokens deleted; entry and registration identifiers kept, so re-sign-in needs no re-registration). Core contract (`crates/core/src/mcp.rs` `desktop_oauth_resource`/`effective_oauth_registration`): declared registration identifiers (`oauth: {client_id/clientId, scope(s), resource, issuer}`) are carried from the entry/trusted layer identifiers-only (`{env:…}` substituted in trusted layers; a `clientSecret`/token field is dropped at parse, never carried or shown), the registration this app saved in its own config wins field-for-field, a configured Bearer header still wins over sign-in (presence-only `has_bearer` on the card summary, so that card is not labelled not-signed-in), and OAuth on a non-remote transport, an unsafe server URL or declared resource, or an unusable declared client_id/scopes refuse before anything is contacted, without echoing the value — after the round-253 policy/disabled/problem validation, with the id still resolving only against the installed set (project config can never contribute one). Honest limits: no auto-connect on app start (Connect on the card is the act), headless CLI still never signs in or refreshes (it reuses the token the app stored), registration state for a server defined outside `config.json` is recorded as the usual identifiers-only stub there, no idle-stream reconnect/`Last-Event-ID` resumability yet, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 254 exactly (Cargo 670: 665 unit + 5 E2E; UI 1456/1456; DEMO check-ui 3286 executed checks; parity 16/24/4). Tests: Cargo 673 (668 unit: 111 CLI + 557 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1457/1457, DEMO check-ui 3290 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-installed.png` (DEMO, regenerated). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 254

- **HTTP MCP idle GET stream** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): rounds 251–253 made resource subscriptions watchable in CLI + desktop, but streamable HTTP only queued notifications piggybacking on a reply — between requests a remote server could not deliver an update, and every surface said so. Now connect opens the spec's optional idle GET stream after `initialize` + `notifications/initialized` (`crates/core/src/mcp_client.rs` `start_idle_notifications`/`open_idle_stream`): GET on the same endpoint with `Accept: text/event-stream` only, carrying the same session id, negotiated protocol version, configured headers and bearer credential as POSTs, header wait bounded by `min(configured timeout, 5s)` so a hanging GET cannot stall connect. A server that accepts (2xx + SSE) gets a reader task queuing cleaned/capped notifications incrementally (blank-line event framing across chunks, 1 MiB partial-event cap, server-initiated requests never queued or answered, queue cap shared with the reply path); `poll_notifications` waits on it up to its timeout. A server that refuses (405 and friends, non-SSE reply, error, header hang) or later closes the stream leaves the connection honestly reply-piggyback-only — opening the stream never fails a connect, shutdown/drop aborts the reader and ends the claim, and there is no auto-reconnect or `Last-Event-ID` resumability yet (a closed stream stays closed until reconnect, stated). Delivery is now a three-state label everywhere (`stdio-idle` / `http-idle-stream` / `http-reply-only`, core `notification_delivery_label`): `boc mcp subscribe` text + JSON, `boc mcp check` gains a `notifications:` line and `notification_delivery` JSON field (null when not probed), the desktop catalog DTO/subscribe/poll results carry the live label from the connection, and the card sentence names the open idle stream or the refusal plainly. Honest limits: polling still only while the desktop catalog modal is open (no background push into a session, no OS notification), no `listChanged` auto-refresh, desktop browser OAuth sign-in still catalog-entry based, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 253 exactly (Cargo 668: 663 unit + 5 E2E; UI 1453/1453; DEMO check-ui 3285 executed checks; parity 16/24/4). Tests: Cargo 670 (665 unit: 111 CLI + 554 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1456/1456, DEMO check-ui 3286 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO, regenerated). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 253

- **Desktop live MCP for installed servers** (row 10 improves; counts unchanged **16 present / 24 partial / 4 missing**): the desktop could only connect MCP servers from the built-in catalog, so a server added with `boc mcp add`, imported, or named in a trusted OpenCode layer auto-connected in CLI chat but was unreachable in the desktop — no tools, prompts, resources or subscriptions there. Now installed non-catalog servers are cards beside the catalog in the MCP modal (source badge, e.g. `installed · global (opencode)`) and Connect/Disconnect work for them through the same live map every turn/prompt/resource/subscribe path already reads, so their tools register permission-gated in desktop turns. Core contract (`crates/core/src/mcp.rs` `DesktopInstalledMcp`/`desktop_installed_cards`/`validate_desktop_installed_connect`): the summary crossing to the UI carries id/transport/source/enabled/problem/header names/timeout only — URL, command, args, env and header values never leave core; validation refuses an `mcp.use` policy deny, a disabled entry (the standing do-not-connect switch a Connect click must not override — `boc mcp enable <id>` is the switch, and the card offers no Connect), and structural problems (unsafe URL, missing command, legacy SSE, reserved header) before anything spawns or is contacted, and already-connected reports instead of respawning. Shell (`list_mcp_catalog` appends the cards, `connect_installed_mcp_desktop`, disconnect branch): the id must resolve against the installed set (user files + trusted layers; project config can never contribute one, policy-denied already removed by core), stdio spawns with its env in the project root, remote sends configured headers plus a configured Bearer <redacted> or a stored unexpired OAuth token, the configured timeout bounds requests, and disconnect is live-only (entry and stored sign-in kept). Honest limits: desktop browser OAuth sign-in is still catalog-entry based (a custom OAuth server reuses a stored token only and the refusal says so), no auto-connect on app start (Connect on the card is the act, unlike CLI chat), an unreadable installed set adds no cards (Settings' merged summary warns), no HTTP idle stream, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 252 exactly (Cargo 665: 660 unit + 5 E2E; UI 1449/1449; DEMO check-ui 3274 executed checks; parity 16/24/4). Tests: Cargo 668 (663 unit: 111 CLI + 552 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1453/1453, DEMO check-ui 3285 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-installed.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 252

- **Desktop MCP subscribe UI** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 251 made resource subscriptions watchable from the CLI, but the desktop card only named the capability and the CLI verb — a connected server's listed resources could not be watched where the user already was. Now the connected card offers Subscribe/Unsubscribe per listed resource (first 8 shown, the rest named as CLI-watchable) with a watching badge, and polls queued notifications every 2s while the catalog modal is open with an active subscription: a watched `notifications/resources/updated` toasts and lands on the card, `list_changed`/other notes land on the card only (no auto-refresh yet), last 5 lines kept in memory. Core contract (`crates/core/src/mcp.rs` `McpNotificationKind`/`kind`/`is_for_subscription`/`notification_delivery_label`/`validate_desktop_subscription`): classification by exact method, a watched update only when the cleaned URI exactly matches a subscribed one, delivery labelled `stdio-idle` vs `http-reply-only` (streamable HTTP here still has no idle GET stream — piggyback only, stated on the card), and desktop subscribe is snapshot-bound — listed resources only, capability required, an unlisted URI refused without echoing or probing it (a typed URI stays `boc mcp subscribe`). Shell (`mcp_subscribe_resource`/`mcp_unsubscribe_resource`/`mcp_poll_notifications`, catalog DTO gains listed/subscribed URIs + delivery label): connected-in-desktop only, an `mcp.use` policy deny refuses subscribe/poll before any request (unsubscribe stays allowed as cleanup), notification params are never forwarded to the UI (method/uri/kind/watched only), subscribing reads nothing and notifications are shown to the user only — never injected into a session or model turn. Honest limits: polling only while the catalog modal is open (no background push into a session, no OS notification), no HTTP idle stream, no `listChanged` auto-refresh, snapshot resources need a reconnect to refresh, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 251 exactly (Cargo 663: 658 unit + 5 E2E; UI 1447/1447; DEMO check-ui 3271 executed checks; parity 16/24/4). Tests: Cargo 665 (660 unit: 111 CLI + 549 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1449/1449, DEMO check-ui 3274 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 251

- **MCP resource subscriptions** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): rounds 247–250 made MCP prompts invocable, resources/templates attachable and arguments completable, but a resource that changes server-side could not be watched — subscriptions were stated missing because neither transport delivered server notifications to a listener. Now they do, honestly per transport (`crates/core/src/mcp.rs` `McpNotification`/`parse_mcp_notification`/`McpStdioClient::poll_notifications`, `crates/core/src/mcp_client.rs` `subscribe_resource`/`unsubscribe_resource`/`poll_notifications`/`can_deliver_idle_notifications`): a server advertising `resources.subscribe` accepts `resources/subscribe`/`resources/unsubscribe` (capability-gated, refused by name without a request otherwise; deduped per connection, capped at 64, URI validated like `resources/read` and never echoed in errors), and `notifications/resources/updated` are cleaned/capped before any caller sees them (method one word ≤128 chars, usable `uri` extracted, oversized params truncated, queue capped at 256 dropping oldest; responses and server-initiated requests are never mistaken for notifications). Delivery is real where the transport allows it and stated where it does not: the stdio pipe delivers while idle (the reader thread always forwards lines, and notifications arriving mid-request are queued instead of discarded), while streamable HTTP here has no idle stream — notifications piggybacking on a reply's SSE/batch body are queued, nothing arrives between requests, and `can_deliver_idle_notifications`/`delivery` say which shape a connection has instead of faking a push channel. CLI: `boc mcp subscribe [--json] [--timeout <secs>] [--watch <secs>] <id> <uri>` against an installed+enabled server (user files + trusted OpenCode layers only, project config can never add one; an `mcp.use` policy deny and a disabled server refuse before spawning; watch default 30s, 0 = subscribe/unsubscribe only, max 3600; text prints method + uri as notifications arrive, JSON collects them with the delivery shape; unsubscribe + shutdown after; strict parse, help/completions know it), and `boc mcp check` reports `supports_resource_subscriptions` in text + JSON. Desktop: the catalog card names the advertised capability and the CLI watch verb, stating plainly that the desktop has no subscribe button yet (`supports_resource_subscriptions` on the shell DTO, DEMO `?scene=mcp-subscribe`). Safety: notifications are server-supplied untrusted data for the user to see, never a model tool or an injected message, and subscribing reads nothing. Honest limits: no desktop subscribe button or background push into a session yet, no HTTP idle GET stream (reply-piggyback only, stated in output), `listChanged` notifications are collected by the same queue but nothing auto-refreshes catalogs on them, URIs without `://` stay catalog-tool-only for attach, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 250 exactly (Cargo 658: 653 unit + 5 E2E; UI 1443/1443; DEMO check-ui 3260 executed checks; parity 16/24/4), after clearing stale own `boc-*` Chrome profiles that had filled `/tmp` (512M, 100%) and made a repeat check-ui run fail empty — the first run had passed all 3260. Tests: Cargo 663 (658 unit: 111 CLI + 547 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1447/1447, DEMO check-ui 3271 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-subscribe.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 250

- **MCP argument completion** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): rounds 247–249 made MCP prompts invocable as slash commands and resource templates attachable by typing, but the argument values themselves were typed blind — a server that knows the valid paths/ids/focus values could not suggest them. Now `completion/complete` works end-to-end (`crates/core/src/mcp_client.rs` `McpCompletionRef`/`McpCompletion`/`parse_completion_result`/`McpClient::complete`): a server advertising the `completions` capability suggests values for a prompt argument (`ref/prompt`) or a resource-template variable (`ref/resource`), with already-resolved arguments sent as `context.arguments` so later suggestions can depend on earlier ones; a server without the capability is refused by name without a request, inputs are validated/capped (argument one word, partial/context values ≤1000 chars, ≤32 context pairs, no duplicate/self context) and never echoed in errors, and results are cleaned before any UI sees them (strings only, ≤100 values, ≤512 chars each, control characters and duplicates dropped — a suggestion is inserted into a composer, so a newline in one must never forge a second line). CLI: `boc mcp complete [--json] [--timeout <secs>] <id> (--prompt <name> | --resource <uri>) --arg <name> [--value <partial>] [--context <name=value>]...` against an installed+enabled server (user files + trusted OpenCode layers only, project config can never add one; an `mcp.use` policy deny and a disabled server refuse before spawning; connection shut down after; strict parse, help/completions know it), and `boc mcp check` reports `supports_completions` in text + JSON. Desktop: typing an MCP prompt argument (`/filesystem:summarize src/main.rs per`, positional or `name=value`, previous arguments as context) or a simple trailing-`{var}` template variable (`@filesystem:memo://par`) asks the connected server (debounced 250ms, sequence-guarded, snapshot-bound reference — the shell never probes an arbitrary prompt/template, policy deny refuses) and shows suggestions in the existing mention menu as `MCP completion` rows; picking one only fills the composer (a prompt value with spaces is quoted to stay one argument, a resource value must stay inside its URI segment), the catalog card names the capability, and `list_custom_commands` carries `mcp_completion_servers` + each prompt's declared argument names. Safety: suggestions are server-supplied untrusted text, never a model tool, and picking one runs/reads/sends nothing. Honest limits: no subscriptions (neither transport delivers server notifications to a listener, so subscribing without one would be a fake — stated in code), desktop prompt completion is first-line positional/`name=value` and not inside quotes, desktop resource completion covers a simple trailing `{var}` template only (CLI takes any reference the user types), URIs without `://` stay catalog-tool-only, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 249 exactly (Cargo 654: 649 unit + 5 E2E; UI 1439/1439; DEMO check-ui 3248 executed checks; parity 16/24/4). Tests: Cargo 658 (653 unit: 110 CLI + 543 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1443/1443, DEMO check-ui 3260 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-completion.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 249

- **MCP resource-template expansion** (row 11 improves; counts unchanged **16 present / 24 partial / 4 missing**): round 248 attached only URIs listed verbatim in `resources/list`, so a server exposing its resources through templates (`memo://{id}`) could not be attached by typing the expanded URI at all. Now `@<server>:<uri>` also attaches when the typed URI expands a template from the server's live `resources/templates/list`, in CLI chat and the desktop composer (`crates/core/src/mcp_client.rs` `uri_matches_resource_template`/`matching_resource_template`/`resource_template_variables`): an RFC 6570 matcher where literals must match exactly, every variable value is non-empty and confined to its operator's character class (a simple `{id}` cannot smuggle a `/`, `?` or `#` past the declared segment; `{+path}` reserved expansion is the server opting into paths; `{.ext}`/`{/seg}`/`{;v}`/`{?format,limit}`/`{#section}` match only their expansion shape with declared names in order; explode and `:n` prefix modifiers understood; a repeated variable must take the same value), consulted only when the URI is not listed verbatim, with the outcome chip and CLI report naming the template it came via (`via: "template"`). Desktop lists connected servers' templates in the `@` menu as `@<server>:<uriTemplate>` with an MCP-resource-template kind label and its fill-in variables (snapshot from connect time via `list_custom_commands`, refreshed on menu open; attach re-lists live, reconnect refreshes the menu), and picking one inserts the template with its first `{…}` placeholder selected so typing fills in the value. Safety: an arbitrary typed URI still refuses with attachable resources and templates named, never probed; an unexpanded `{placeholder}` token sent as-is refuses by name instead of degrading to a file mention; a templates-listing failure still attaches listed resources and is named in the refusal, server error text never echoed; all round-248 posture unchanged (installed+enabled / desktop connected-first, `mcp.use` policy, `--no-mcp`, `--dry-run` contacts nothing, plan mode may fetch, caps, provenance header, stored as typed). Honest limits: conservative RFC 6570 subset stated in code (variable names `[A-Za-z0-9_]+`, at most 8 expressions/32 variables, no explode inside `;`/`?`/`&`, no multi-variable reserved expressions, empty/undefined-variable expansions do not attach, percent-encoded variable names refused — an unparseable template never authorizes a read), URIs without `://` stay catalog-tool-only, no subscriptions/completion yet, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 248 exactly (Cargo 651: 646 unit + 5 E2E; UI 1435/1435; DEMO check-ui 3240 executed checks; parity 16/24/4). Tests: Cargo 654 (649 unit: 109 CLI + 540 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1439/1439, DEMO check-ui 3248 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-resource-template.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 248

- **MCP resource `@` attach**
  (row 11 improves; counts unchanged
  **16 present / 24 partial / 4 missing**):
  MCP resources were only reachable as a model-called catalog tool here — OpenCode lets the user attach one directly by typing `@<server>:<uri>` in the composer, and typing one here just degraded to a missing `@<server>` file mention. Now `@<server>:<scheme>://…` attaches in CLI chat and the desktop composer (`crates/core/src/mentions.rs` `parse_resource_mentions`, `crates/core/src/mcp_client.rs` `render_resource_attach`): the named server must be installed + enabled (CLI: user files + trusted OpenCode layers only, project config can never add one; desktop: connected in Settings first, installed-but-not-connected refuses naming that step), an `mcp.use` policy deny refuses, and the URI must be in the server's live `resources/list` — an arbitrary typed URI is refused with the attachable tokens named, never probed, so template-expanded URIs are not attachable yet. The fetched `resources/read` content joins that turn (and any `@agent` child prompt) as attached context under a provenance header stating it is server-supplied untrusted data; binary blobs are placeholders, caps are 8 mentions / 32k chars each / 128k total / 64 content items with truncation named, empty contents refuse, the stored message stays exactly as typed, and edit/regenerate re-fetch. Desktop lists connected servers' resources in the `@` menu as `@<server>:<uri>` with an MCP-resource kind label (snapshot from connect time via `list_custom_commands`, refreshed on menu open; attach re-lists live, reconnect refreshes the menu), and outcome chips report each attach. Safety: the user typed the mention, so no permission prompt — but `--no-mcp` refuses by name, `--dry-run` reports `would_fetch_not_contacted` in `mcp_resources` and contacts nothing, plan mode may fetch while MCP tools stay excluded, server error text is scrubbed, one CLI connection per server shuts down after the fetch, and a quoted `@"server:uri"` still attaches a same-named project file. Honest limits: URIs without `://` (e.g. `urn:…`) and resource-template expansion stay catalog-tool-only, no subscriptions/completion yet, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first and matched round 247 exactly (Cargo 648: 643 unit + 5 E2E; UI 1431/1431; DEMO check-ui 3230 executed checks; parity 16/24/4). Tests: Cargo 651 (646 unit: 109 CLI + 537 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1435/1435, DEMO check-ui 3240 executed checks, clippy/fmt clean (shell rustfmt-checked). Screenshot `docs/screenshots/mcp-resource-attach.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 247

- **MCP prompt slash commands**
  (row 11 improves; counts unchanged
  **16 present / 24 partial / 4 missing**):
  MCP prompts were only reachable as a model-called catalog tool here — OpenCode turns each server prompt into a slash command (`/<server>:<prompt>`, arguments filling in declared order), and typing one here just failed as an unknown command. Now `/<server>:<prompt> args…` runs in CLI chat, `boc commands expand` and the desktop composer (`crates/core/src/mcp_client.rs` `McpPromptCommand`/`map_prompt_arguments`/`render_prompt_invocation`): a custom command of the same name wins (checked first, offline); otherwise the named server must be installed + enabled (CLI: user files + trusted OpenCode layers only, project config can never add one; desktop: connected in Settings first, installed-but-not-connected refuses naming that step), arguments map positionally in declared order (quote-aware) or by `name=value`, missing-required/extra/duplicate refusals name the argument only, never a value, and an unknown prompt lists the available slash names. The fetched `prompts/get` text becomes that turn's prompt under a provenance header (server role labels shown as labels — a claimed `system` message does not become one; binary/image placeholders, 64-message/128k-char caps named, empty refuses), the stored message stays exactly as typed, and edit/regenerate re-fetch. Desktop lists connected servers' prompts in the slash menu/palette/Settings with `<required> [optional]` hints (snapshot from connect time; invocation re-lists live, reconnect refreshes the menu). Safety: the user typed the invocation, so no permission prompt — but `--no-mcp` refuses by name, `--dry-run` reports `would_fetch_not_contacted` and contacts nothing, plan mode may fetch while MCP tools stay excluded, server error text is scrubbed, and the CLI fetch connection shuts down after (a build turn reconnects for tools normally). Honest limits: prompts whose server/prompt names cannot be typed as a slash command stay catalog-tool-only, no `@` resource attach, subscriptions, completion or template-expansion UI yet, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested. Baseline verified first with two discrepancies found and fixed: Cargo matched the claimed 645 only after fixing a flaky round-246 child-session ordering test (same-millisecond children tie-broke by random UUID; now insertion/rowid order), and the Tauri shell had a pre-existing syntax error (unescaped quotes in `SYSTEM_PROMPT`, round 245) that would have failed the HP compile too — fixed and rustfmt-cleaned; UI 1427/1427 and DEMO check-ui 3222 matched, parity 16/24/4. Tests: Cargo 648 (643 unit: 108 CLI + 535 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1431/1431, DEMO check-ui 3230 executed checks, clippy/fmt clean. Screenshot `docs/screenshots/mcp-prompt.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 246

- **Child-session storage + navigation for subagents**
  (row 3 improves; counts unchanged
  **16 present / 24 partial / 4 missing**):
  Subagent runs were ephemeral here — the report joined the parent transcript, but the child's own prompt, tool calls and reply were gone once the turn ended, so there was nothing to open, audit or continue (OpenCode stores each subagent run as a child session and navigates parent \u2192 child \u2192 siblings \u2192 parent). Now every validated subagent run in a saved turn — `@agent` mention, `task` delegation, command `subtask:` — stores a real child session under its parent (`crates/core/src/sessions.rs`, `subagent.rs`, `export.rs`): `parent_session_id`/`agent_name` columns (in-place migration), title `@<agent>: <description>` (a mention titles from its task text), the child prompt stored first, then the non-system transcript on success or the failure report on failure/timeout; the system prompt is never stored, and the report header names `[child session: <id>]` (a storage failure never blocks the run and says so). Depth is exactly one — a child cannot have children, mirroring no-nesting — and children stay out of every top-level surface (session list/search, stale/prune candidates, dedupe groups, library session counts/buckets; message/payload/usage totals include them, and a separate child count is reported). Deleting or pruning a parent deletes its children; forking a child makes a top-level continuable session; continuing a child in place is refused in CLI and desktop (inspect, fork, or return to the parent — no grandchildren). Export carries the parent/agent link; whole-library backup includes children and restore relinks them under the restored parent (a lone child import lands top-level with its agent label; skip-duplicates covers children too). `--no-save`/dry-run store nothing. Desktop: a child-session bar above the composer lists the parent's children in run order and, inside a child, offers Back to parent / Previous / Next sibling / Fork to continue with an inspect-only note (send/edit/regenerate refuse); Alt+Shift+Down enters the first child, Alt+Shift+Up returns to the parent, Alt+Shift+Left/Right cycle siblings, with palette entries and a sidebar child-count badge. CLI: `boc sessions children <id> [--json]` (strict parse, completions spec 21 subcommands), `sessions show`/stats name the link and count. Honest limits: children are inspect/fork only (no continue-in-place, no background runs — a command subtask still runs synchronously before the primary, now stored), child usage still records against the parent turn, child content is not in cross-session search, the child's stored prompt is the model-facing one (a mention's attached-file context included), no worktree binding is copied to the child row, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested.
  Baseline verified first and matched round 245 exactly (Cargo 641: 636 unit + 5 E2E; UI 1423/1423; DEMO check-ui 3212 executed checks; parity 16/24/4). Tests: Cargo 645 (640 unit: 107 CLI + 533 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1427/1427, DEMO check-ui 3222 executed checks, clippy/fmt clean. Screenshot `docs/screenshots/child-sessions.png` (DEMO). Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Closed in round 245

- **General full-access subagent**
  (row 3 improves; counts unchanged
  **16 present / 24 partial / 4 missing**):
  OpenCode's full-access General subagent was missing here — every child was read-only (generic/custom) or read-only-plus-web (Explore/Scout), so delegating multi-step work that edits files or runs commands was impossible and `@general` degraded to a file mention. Now `general` is a built-in in CLI + desktop (`crates/core/src/agents.rs`, `subagent.rs`, `tools.rs`): `@general` mentions, `task` delegation by `agent` name (listed by description only when it can run this turn), and command `agent: general` all resolve it; `boc agents` lists six built-ins; a Markdown/JSON `general.md` overrides it with the role forced to subagent (prompt/steps/`permission:`/`tools:`/color/hidden/disable apply, project tighten-only, disabled/hidden refuse `@mention`, an override omitting the prompt keeps the built-in's); primary/`default_agent` selection refuses it as subagent-only. Its child registry is the built-in toolset minus todo/task (read/write/edit/apply_patch/search/git/bash/lsp_diagnostics/web_fetch/web_search, plus load_skill/memory_search when shared; no MCP, no question, no memory write, no nesting) and inherits the parent turn's snapshot store, formatters, configured shell, `tool_output` limits and `watcher.ignore`, so its edits are undoable and formatted like the primary's (mention runs now inherit the turn registry context too). Safety is fail-closed: General runs only when the caller explicitly marks the parent turn Build mode (the TaskTool default is Plan, so a forgotten wiring refuses by name instead of mutating inside a read-only turn) AND a parent approval gate is attached (no gate = refusal, never ungated); every non-read-only call plus the doom-loop guard is decided by that parent gate as final authority after the child overlay/policy check (a child deny never prompts, a persisted parent deny cannot be bypassed by a child overlay allow, `--yes` answers asks, `--deny-asks` refuses, forwarded prompts serialize). Parent tool allowlist/`--exclude-tools`, global/agent `tools:` maps and policies narrow it like every child, and General runs serialize on a lock so parallel `task` calls cannot race two mutating children. Honest limits: no MCP/question/todo/memory-write in the child, no child-session navigation (reports are not stored as child sessions), its model/temperature/top_p are not applied (child runs on the turn model, reported), desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested.
  Baseline verified first and matched round 244 exactly (Cargo 640: 635 unit + 5 E2E; UI 1419/1419; DEMO check-ui 3209 executed checks; parity 16/24/4). Tests: Cargo 641 (636 unit: 106 CLI + 530 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1423/1423, DEMO check-ui 3212 executed checks, clippy/fmt clean. Screenshot `docs/screenshots/general.png` (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 244

- **Explore/Scout built-in subagents**
  (row 3 improves; counts unchanged
  **16 present / 24 partial / 4 missing**):
  OpenCode's read-only Explore (codebase exploration) and Scout (external documentation/dependency research) subagents were missing here — only the generic read-only `task` child existed, and it had no web tools, so `@explore`/`@scout` degraded to file mentions or a custom agent the user had to write. Now both are built-ins in CLI + desktop (`crates/core/src/agents.rs`, `subagent.rs`): `@explore`/`@scout` mentions, `task` delegation by `agent` name (listed by description), and command `agent: explore|scout` all resolve them; `boc agents` lists five built-ins; a Markdown/JSON `explore.md`/`scout.md` overrides the built-in with the role forced to subagent (prompt/steps/`permission:`/`tools:`/color/hidden/disable apply, project tighten-only, disabled/hidden refuse `@mention`, an override omitting the prompt keeps the built-in's); primary/`default_agent` selection refuses them as subagent-only. Their children are the only ones offered `web_fetch`/`web_search`, beside read/search/git (Scout also drops `load_skill`/`memory_search`; generic and custom children stay web-free, no MCP, no nesting, no mutations). Safety: web tools are network egress, not read-only, so they enter only through the child registry's plan-allow list and every call is gated — a child overlay/policy deny refuses without prompting, and otherwise the parent turn's gate is the final authority (the exact URL/query prompts in the desktop modal / CLI stdin, `--yes` answers, `--deny-asks` refuses, a persisted deny cannot be bypassed by a child overlay allow; forwarded prompts serialize so parallel children never stack modals or race stdin; with no parent gate an ask refuses). Parent tool restrictions, global/agent `tools:` maps and policies narrow the web surface like every child tool. Honest limits: no full-access General, no Scout managed repository cache/clone tool (its prompt says so), no child-session navigation, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested.
  Baseline verified first and matched round 243 exactly (Cargo 638: 633 unit + 5 E2E; UI 1415/1415; DEMO check-ui 3207 executed checks; parity 16/24/4). Tests: Cargo 640 (635 unit: 106 CLI + 529 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1419/1419, DEMO check-ui 3209 executed checks, clippy/fmt clean. Screenshot
  `docs/screenshots/explore-scout.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 243

- **`apply_patch` tool**
  (rows 17/27 improve; counts unchanged
  **16 present / 24 partial / 4 missing**):
  OpenCode's `apply_patch({ patchText })` multi-file envelope (`*** Begin Patch` / `*** Add File:` / `*** Update File:` with `@@` hunks and optional `*** Move to:` / `*** Delete File:` / `*** End Patch`) was missing here — models trained on it had to fall back to one `write_file`/`edit_file` call per file. Now it is a built-in tool in CLI + desktop (`crates/core/src/patch.rs`), offered beside `write_file`/`edit_file` rather than swapped in per model family as OpenCode does (stated deviation). The whole patch is parsed and every hunk matched before anything is written: one bad hunk, missing file, duplicate target, Add-over-existing, Move-onto-existing or sandbox escape refuses everything with nothing changed, and a mid-apply write failure rolls the already-written files back (best effort, reported). Matching is exact — context/removed lines verbatim in order after the previous hunk, `@@` locators naming an exact line, `*** End of File` anchoring at EOF, CRLF and final-newline presence preserved — no fuzzy guessing. Each file captures an undo snapshot and runs the configured formatter exactly like `write_file`/`edit_file` (a multi-file patch is several undo steps, newest first; the shell emits a diff per file). Safety: not read-only, so plan mode and subagent children never get it; the permission gate knows it as `edit` with a paths-only detail (never the patch body, and a multi-file detail cannot match a single-directory allow pattern); `tools: {apply_patch: false}` disables it, and the legacy `tools: {patch: false}` now disables both `edit_file` and `apply_patch` so no config silently re-enables editing; `--tools`/`--exclude-tools` name it exactly. Caps: 1 MB / 64 files / 20,000 lines per patch. Honest limits: no fuzzy context matching, no model-family write/edit swapping, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested.
  Baseline verified first and matched round 242 exactly (Cargo 631: 626 unit + 5 E2E; UI 1410/1410; DEMO check-ui 3202 executed checks; parity 16/24/4). Tests: Cargo 638 (633 unit: 106 CLI + 527 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1415/1415, DEMO check-ui 3207 executed checks, clippy/fmt clean. Screenshot
  `docs/screenshots/apply-patch.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 242

- **Command `agent:`/`subtask:` apply**
  (row 4 improves; counts unchanged
  **16 present / 24 partial / 4 missing**):
  OpenCode custom commands can name the agent that executes them (`agent: reviewer`) and force a subagent run (`subtask: true`, V2 `subagent:`); here a custom `agent:` was recorded and warned as not applied and `subtask: true` warned not supported, so every command ran on whatever agent happened to be selected. Now both apply in CLI + desktop with OpenCode's shape: a primary/all agent governs the turn (prompt, steps, sampling/variant/options, `permission:`/`tools:` overlay, model under the command-model > agent-model > selected-model precedence), replacing the picker/default/override selection with sampling, provider, steps and the system-prompt section recomputed so the replaced agent cannot leak; a subagent agent (no `subtask: false`) or `subtask: true` with any agent or none runs the expanded prompt as a deterministic read-only child before the primary turn through the round-220 `@agent` machinery (same task-disable/permission/policy validation, report joins the primary prompt, outcome chips/`agent_mentions` report it); `subtask: false` forces the current session even for a subagent agent; `agent: plan|build` / `mode:` also loads that built-in's override as the primary, so a mode-switching command cannot keep the other mode's agent. An unknown/disabled command agent refuses the turn by name before anything is stored, truncated, spawned or contacted (`boc commands expand` previews the same resolution; `boc commands list --json`, Settings → Custom commands and the turn notes name agent + subtask shape; dry-run JSON gains `command_agent`). Safety: an explicit CLI `--agent` wins over the command's agent (mode/subtask shape still apply, the child then runs as that agent); project agents stay tighten-only, child runs stay read-only whatever the agent asks, a child's `model:` is reported not applied (it runs on the turn model), and shell-injection `` !`…` `` stays literal. Honest limits: the subtask child is not OpenCode's background child session — it runs first, synchronously, and the primary still answers from its report; no full-access General, desktop live MCP still needs a catalog connect, shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested.
  Baseline verified first and matched round 241 exactly (Cargo 630: 625 unit + 5 E2E; UI 1406/1406; DEMO check-ui 3196 executed checks; parity 16/24/4). Tests: Cargo 631 (626 unit: 106 CLI + 520 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1410/1410, DEMO check-ui 3202 executed checks, clippy/fmt clean. Screenshot
  `docs/screenshots/commands-agent.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 241

- **`doom_loop` permission guard**
  (rows 5/6/13 improve; counts unchanged
  **16 present / 24 partial / 4 missing**):
  OpenCode's `permission.doom_loop` guard (default `ask`; triggered when the same tool call repeats 3 times with identical input) was warned as not applied here, so a stuck model could repeat one call until the step budget ran out. Now the agent loop counts consecutive identical calls (same name, same arguments; a different call resets) and gates the third — and every further identical repeat — as a synthetic `doom_loop` permission call through the same approval authority as a real call, in CLI + desktop, primary turns, `@agent` mentions and subagent children (parallel `task` runs count in issued order). It is decided exactly like a tool: persisted rules (new built-in default `doom_loop: ask`, visible in `boc permissions list`, `boc permissions allow|deny|ask doom_loop`, reset restores ask; an older rule file still asks), top-level config `permission` layers and per-agent `permission:` maps (Markdown + JSON; scalar only — non-granular in OpenCode, a `"*"` pattern is the scalar, other patterns warn without echoing), and `tool.use` policies. `allow` permits repeats, `deny` refuses even under `--yes` (the refusal fed to the model names the guard and the repeat count), `ask` prompts with the repeated tool + input shown (`--yes`/`--deny-asks` answer that ask; an always answer persists for the guard, never the repeated tool; inside a subagent child there is nobody to ask, so the repeat is refused unless config allows). Safety: trust shapes are the existing overlay ones — trusted/user/global may loosen, a project agent/config `allow` cannot switch the guard off, a restriction in any layer sticks. Honest limits: `external_directory` still warns as not applied (file tools stay confined to the project root; an `allow` there would need a sandbox change), a `tools: {doom_loop: false}` entry still warns (guard, not a tool), plan-mode refusals never reach the gate and do not count, and identical calls separated by a different call do not accumulate. Settings → Project context names `doom_loop` in the config-permission layer and states the guard + project limit. Shell uncompiled on this VM (webkit2gtk/gtk) — DEMO/UI-tested.
  Baseline verified first and matched round
  240 exactly (Cargo 627: 622 unit + 5 E2E;
  UI 1402/1402; DEMO check-ui 3194 executed
  checks; parity 16/24/4). Tests: Cargo 630
  (625 unit: 106 CLI + 519 core, + 5 E2E; 3
  ignored LSP + 1 doc), UI 1406/1406, DEMO
  check-ui 3196 executed checks, clippy/fmt
  clean. Screenshot
  `docs/screenshots/doom-loop-config.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 240

- **Live merged `policies` config**
  (rows 5/6/13 improve; counts unchanged
  **16 present / 24 partial / 4 missing**):
  OpenCode's ordered binary policy statements
  (`{action, resource, effect}`, allow/deny,
  last match wins, broader configuration
  overrides narrower) were ignored here, so a
  global deny could be undone by a checkout
  and nothing hard-denied after saved
  approvals. Now `policies` plus legacy
  `experimental.policies` (evaluated first
  within a layer) merge live in reverse layer
  order (project `.opencode`, project root,
  global `~/.config/opencode`,
  `OPENCODE_CONFIG`, user `config.json`;
  counts by action/effect/source in Settings
  → Project context, `boc chat --dry-run`,
  `boc permissions list|check` and doctor;
  resource patterns never shown), re-read per
  turn, never persisted. Enforced:
  `provider.use` (refused/marked disabled
  everywhere the provider lists are),
  `tool.use` (hard-deny in the turn gate after
  persisted rules, config/agent overlays and
  `--yes`; OpenCode action names + our gate
  names, `subagent:<name>`/`skill:<name>`
  resources, mentions and subagent children
  included), `mcp.use` (server removed from
  the merged installed list, catalog
  install/connect refused, live desktop tools
  kept out of turns), `skill.use` (skill
  leaves the turn catalog/index) and
  `websearch.use` (current backend —
  `searxng` with `BOC_SEARXNG_URL`, else
  `duckduckgo` — refused in the agent tool).
  Legacy `integration.use` `mcp:`/`skill:`
  prefixes convert as OpenCode migrates them.
  Safety: policies only tighten — an `allow`
  lifts an earlier broader `deny` and grants
  nothing; a project `allow` cannot lift a
  global/user deny; invalid statements drop
  with warnings naming actions/keys only.
  Honest limits: `integration.connect`/
  `integration.use` (unprefixed),
  `plugin.use` and
  `experimental.server.pair` warn by name as
  not applied (no such surface here), no
  Console/managed policy source, `boc skills`
  listing still shows installed skills (user
  inspection; turns exclude denied ones).
  Import carries `policies`/`experimental`
  raw; inspection/`boc config get` show
  counts only; wholesale set/unset refuses.
  Baseline verified first and matched round
  239 exactly (Cargo 621: 616 unit + 5 E2E;
  UI 1397/1397; DEMO check-ui 3190 executed
  checks; parity 16/24/4). Tests: Cargo 627
  (622 unit: 106 CLI + 516 core, + 5 E2E; 3
  ignored LSP + 1 doc), UI 1402/1402, DEMO
  check-ui 3194 executed checks, clippy/fmt
  clean. Screenshot
  `docs/screenshots/policies-config.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 239

- **Live merged `update`/`autoupdate` config**
  (rows 5/6/34 improve; counts unchanged
  **16 present / 24 partial / 4 missing**):
  OpenCode's `update` mode (`"disable"` /
`"notify"` / `"auto"`, default `"notify"`;
project-level values ignored there) and the
legacy `autoupdate` spelling (`true` /
`false` / `"notify"`) were ignored here, so
the check-only update stub always behaved
as notify. Now the mode merges live from
trusted layers (global `~/.config/opencode`,
`OPENCODE_CONFIG`, user `config.json`; later
wins, a usable `update` beats `autoupdate`
within a layer; mode + source in Settings →
Project context, `boc chat --dry-run`,
doctor, `boc update` text/JSON and the
desktop Updates verdict), re-read per check,
never persisted. `disable` means no check
and no network at all — even an explicit
`boc update` / Settings check reports
`disabled` instead of contacting the
endpoint. Safety: project config is ignored
+ warned (a checkout must not switch off
update checks; OpenCode ignores
project-level `update` too), invalid values
warn by key only, never echoed. Honest
deviation: `auto` checks + notifies only —
automatic installation needs the parked
signing/release-channel decisions, and the
result message says so instead of
pretending an install happened
(`can_install` stays `false`). Import
carries both keys raw; inspection/`boc
config get` show the usable mode or
`"invalid"`; `boc config set update
<disable|notify|auto>` and `set autoupdate
<true|false|notify>` validate. Baseline verified first and matched round 238 exactly (Cargo 617: 612 unit + 5 E2E; UI 1392/1392; DEMO check-ui 3187 executed checks; parity 16/24/4). Tests: Cargo 621 (616 unit: 106 CLI + 510 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1397/1397, DEMO check-ui 3190 executed checks, clippy/fmt clean. Screenshot
  `docs/screenshots/update-config.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 238

- **Live merged `watcher.ignore` config**
  (rows 5/6/27 improve; counts unchanged
  **16 present / 24 partial / 4 missing**):
  OpenCode's `"watcher": { "ignore":
  ["dist/**", "*.log"] }` was ignored here,
  so generated trees flooded search results
  and `@` autocomplete unless `.gitignore`
  covered them. Now entries union live in
  layer order (global `~/.config/opencode`,
  `OPENCODE_CONFIG`, user `config.json`, then
  project `.opencode` + root; entries +
  sources in Settings → Project context,
  `boc chat --dry-run` and doctor), re-read
  per turn, never persisted, and matching
  dirs/files are pruned from the CLI +
  desktop `search` walk (even with
  `respect_gitignore=false`) and the desktop
  `@` file list; subagent children inherit
  the patterns. Safety: ignoring more is
  tighten-only, so project config may add
  patterns but no layer removes another's;
  negation (`!…`) refuses for the same
  reason, absolute/`~/`/drive/`..` patterns
  and `{env:…}`/`{file:…}` references warn
  by key only, never echoed, other
  `watcher.*` keys warn by name. Honest
  deviation, stated in Settings: there is no
  file watcher in this build — the patterns
  govern the discovery walks a watcher would
  feed, and an explicit `read_file`/`@file`
  mention of an ignored path still works
  (discovery, not access control). Import
  carries the object raw; inspection/`boc
  config get` show usable patterns;
  wholesale set/unset refuses (structured
  key). Baseline verified first and matched round 237 exactly (Cargo 613: 608 unit + 5 E2E; UI 1387/1387; DEMO check-ui 3183 executed checks; parity 16/24/4). Tests: Cargo 617 (612 unit: 106 CLI + 506 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1392/1392, DEMO check-ui 3187 executed checks, clippy/fmt clean. Screenshot
  `docs/screenshots/watcher-config.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 237

- **Live merged top-level `tools` config**
  (rows 5/6 improve, row 3 improves; counts
  unchanged **16 present / 24 partial / 4
  missing**): OpenCode's global
  `"tools": { "write": false, "bash": false,
  "mymcp_*": false }` map (deprecated there in
  favour of `permission`, still honoured) was
  ignored here — only a per-agent `tools:` map
  could remove a tool. Now entries merge live
  in layer order (global `~/.config/opencode`,
  `OPENCODE_CONFIG`, user `config.json`, then
  project `.opencode` + root; last matching
  entry wins, OpenCode aliases normalized,
  MCP globs over our `mcp__<server>__<tool>`
  names; entries + sources in Settings →
  Project context, `boc chat --dry-run`,
  session/permissions JSON and doctor),
  re-read per turn, never persisted, and
  disabled tools are removed from the CLI +
  desktop turn registry after MCP connect —
  absent, not merely gated; an all-MCP glob
  also skips connecting in the CLI, a
  `--tools` allowlist naming a disabled tool
  refuses, and a globally disabled `task`
  refuses `@agent` mentions by name. Safety:
  project config is tighten-only — a project
  `false` disables, a project `true` warns
  and is ignored, because a checkout must not
  re-enable a tool the user switched off
  (`boc import` is the explicit trust act);
  unknown keys, non-boolean values and
  `external_directory`/`doom_loop` warn by
  name only, never echoed. A user/global
  agent's own `tools: { <tool>: true }`
  re-enables a globally disabled tool for
  that agent's primary turn (OpenCode's
  per-agent override); a project agent's
  `true` never does, and subagent children
  keep the global restriction either way —
  delegation never widens the surface.
  Import carries the object raw;
  inspection/`boc config get` show usable
  normalized entries; wholesale set/unset
  refuses (structured key). Baseline verified
  first and matched round 236 exactly (Cargo
  609: 604 unit + 5 E2E; UI 1382/1382; DEMO
  check-ui 3179 executed checks; parity
  16/24/4). Tests: Cargo 613 (608 unit: 106
  CLI + 502 core, + 5 E2E; 3 ignored LSP +
  1 doc), UI 1387/1387, DEMO check-ui 3183
  executed checks, clippy/fmt clean.
  Screenshot
  `docs/screenshots/tools-config.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 236

- **Live merged `shell` config**
  (rows 5/6/23/28 improve; counts unchanged
  **16 present / 24 partial / 4 missing**):
  OpenCode's `"shell": "pwsh"` (a short name
  or an absolute path, for the terminal and
  compatible agent calls) was ignored here —
  the `bash` tool and `!shell` always ran
  `sh -c` / `cmd /C` and terminal tabs always
  opened `$SHELL` / `%COMSPEC%`. Now it
  merges live from global
  `~/.config/opencode`, `OPENCODE_CONFIG`
  and user `config.json` (later wins; source
  in Settings → Project context, `boc chat
  --dry-run` and doctor), re-read per turn,
  never persisted, and drives the `bash`
  tool, `!shell` / `boc run`, and new desktop
  terminal tabs. Safety: a project value is
  ignored with a warning, because a shell
  value is a command to spawn and a checkout
  must not choose it (`boc import` is the
  explicit trust act); only shells whose
  one-shot argument style this build knows
  apply (`sh`/`bash`/`zsh`/`fish`/`dash`/
  `ksh`/`mksh`/`pdksh`/`ash`/`csh`/`tcsh`/
  `nu`/`nushell`/`elvish`/`xonsh` with `-c`,
  `pwsh`/`powershell` with `-Command`, `cmd`
  with `/C`) — relative paths, `~/…`,
  embedded arguments, `{env:…}`/`{file:…}`
  references and unknown shells warn by key
  only, never echoed, and the platform
  default stays in charge. Deviation,
  stated: lifecycle hooks keep their own
  command form and formatter entries their
  own argv (OpenCode's `shell` covers the
  terminal and agent calls). Import carries
  it raw; inspection/`boc config get` show a
  usable shell or `"invalid"`;
  `boc config set shell <name|absolute-path>`
  validates and refuses unusable values
  without echoing them. Baseline verified
  first and matched round 235 exactly (Cargo
  605: 600 unit + 5 E2E; UI 1377/1377; DEMO
  check-ui 3176 executed checks; parity
  16/24/4). Tests: Cargo 609 (604 unit: 106
  CLI + 498 core, + 5 E2E; 3 ignored LSP +
  1 doc), UI 1382/1382, DEMO check-ui 3179
  executed checks, clippy/fmt clean.
  Screenshot
  `docs/screenshots/shell-config.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 235

- **Live merged `tool_output` config**
  (rows 5/6 improve; counts unchanged **16
  present / 24 partial / 4 missing**):
  OpenCode's `"tool_output": {"max_lines": …,
  "max_bytes": …}` (defaults 2,000 lines /
  51,200 bytes) was ignored here — tool
  output was capped at a fixed 100k chars.
  Now it merges live field-for-field from
  global `~/.config/opencode`,
  `OPENCODE_CONFIG` and user `config.json`
  (per-field sources in Settings → Project
  context, `boc chat --dry-run` and doctor),
  re-read per turn, never persisted. One
  global cut in `ToolRegistry::execute`
  caps every tool result — built-ins, MCP
  (incl. resources/prompts), skills, task,
  question — success or error; `bash` keeps
  its tail, the rest keep their head, the
  note states kept/total lines+bytes and
  the limits, and an already-cut result is
  never double-noted. Subagent children
  inherit the parent's limits. Safety:
  project config is tighten-only — a field
  applies only when it lowers the effective
  limit; raising warns and is ignored (a
  checkout must not flood the context;
  `boc import` is the explicit trust act).
  Deviation, stated: the full output is
  **not** written to a truncation directory
  as OpenCode does — tool output can carry
  secrets, so only the labelled preview
  survives; per-tool safety caps (web/LSP/
  skills) still apply under a raised limit.
  Unusable/unknown fields warn by name
  only, never echoed. Import carries the
  object raw; inspection/`boc config get`
  show usable fields + other key names;
  wholesale set/unset refuses (structured
  key, like `compaction`). Baseline verified first and matched round 234 exactly (Cargo 601: 596 unit + 5 E2E; UI 1372/1372; DEMO check-ui 3172 executed checks; parity 16/24/4).
  Tests: Cargo 605 (600 unit: 106 CLI + 494 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1377/1377, DEMO check-ui 3176 executed checks, clippy/fmt clean.
  Screenshot
  `docs/screenshots/tool-output-config.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 234

- **Live merged `snapshots`/`snapshot` config**
  (rows 5/6 improve; counts unchanged **16
  present / 24 partial / 4 missing**):
  OpenCode's `"snapshots": false` (current
  spelling; v1 `"snapshot"`) was ignored
  here — undo snapshots always captured.
  Now it merges live from global
  `~/.config/opencode`, `OPENCODE_CONFIG`
  and user `config.json` (later layer wins;
  within a layer a usable v1 `snapshot`
  beats `snapshots`, with a warning when
  they disagree; source in Settings →
  Project context, `boc chat --dry-run` and
  doctor), re-read per turn, never
  persisted. `false` stops new snapshot
  capture in CLI + desktop turns — the CLI
  prints a capture-off line and every
  write/edit result says the edit cannot be
  undone — while snapshots already captured
  stay undoable (divergence guard intact).
  Safety: a project value is ignored with a
  warning, because a checkout must not
  switch off the undo safety net (`boc
  import` is the explicit trust act);
  unusable values warn by key only, never
  echoed, and leave capture on. Import
  carries both spellings raw;
  inspection/`boc config get` show the
  boolean or `"invalid"`;
  `boc config set snapshots|snapshot
  <true|false>` stores either boolean
  explicitly (absent = on, so `true`
  overrides a trusted `false`). Baseline
  verified first and matched round 233
  exactly (Cargo 598: 593 unit + 5 E2E; UI
  1367/1367; DEMO check-ui 3169; parity
  16/24/4). Tests: Cargo 601 (596 unit: 106 CLI + 490 core, + 5 E2E; 3 ignored LSP + 1 doc), UI 1372/1372, DEMO check-ui 3172 executed checks, clippy/fmt clean.
  Screenshot
  `docs/screenshots/snapshots-config.png`
  (DEMO). Tauri shell uncompiled on this VM
  (webkit2gtk/gtk).

## Closed in round 233

- **Live merged `compaction` config** (rows
  5/6/25 improve; counts unchanged **16 present
  / 24 partial / 4 missing**): OpenCode's
  `"compaction": {"auto": …, "prune": …,
  "reserved": …}` was completely ignored here —
  automatic compaction always ran at 80% of a
  known window / ~100k. Now the object merges
  live field-for-field from global
  `~/.config/opencode`, `OPENCODE_CONFIG` and
  user `config.json` (per-field sources in
  Settings → Project context, `boc chat
  --dry-run` and doctor), re-read per turn,
  never persisted. `auto: false` disables
  automatic compaction in CLI + desktop
  (manual `/compact` / `compact-history`
  unaffected); `reserved` (0–2,000,000) is the
  token buffer below the model's known context
  window, or off the 100k default when the
  window is unknown, floored at 1,000;
  `prune: true` first replaces old large tool
  outputs outside the kept tail with a labelled
  placeholder (ids survive, user text untouched,
  oldest first until it fits) and only
  summary-compacts if still over — a prune-only
  turn makes no summary call, removes no
  messages, and the CLI line / UI divider say
  "pruned N old tool output(s)" (new
  `pruned_count` on the compacted event/DTO).
  `OPENCODE_DISABLE_AUTOCOMPACT` /
  `OPENCODE_DISABLE_PRUNE` force their field
  false over every layer (explicit
  0/false/no/off leaves config in charge).
  Safety: a project `compaction` is ignored
  with a warning — a checkout must not decide
  when history is summarized or pruned
  (`boc import` remains the explicit trust
  act); strict types, wrong-typed/out-of-range
  fields and other keys
  (`preserve_recent_tokens`, `tail_turns`,
  `buffer`, `keep`, typos) warn by name,
  values never echoed. `boc import` carries
  the object raw; inspection/`boc config get
  compaction` show usable fields + other key
  names only; wholesale set/unset refuses.
  Honest limits: pruned outputs are replaced
  in the stored transcript (placeholder names
  the removed size; re-running the tool
  restores it), no
  preserve-recent/tail-turns retention control,
  desktop live MCP still catalog-connect only,
  shell uncompiled on this VM
  (webkit2gtk/gtk) — UI/DEMO-tested.
  Screenshot
  `docs/screenshots/compaction-config.png`
  (DEMO, assertions first).

## Closed in round 232

- **Live merged `instructions` array** (rows
  5/6/42 improve; counts unchanged **16 present
  / 24 partial / 4 missing**): OpenCode's
  `"instructions": ["CONTRIBUTING.md",
  "docs/guidelines/*.md", "~/rules/opencode.md",
  "https://…"]` was completely ignored here —
  only the `AGENTS.md` chain loaded. Now entries
  combine live from global `~/.config/opencode`,
  `OPENCODE_CONFIG`, user `config.json` and
  project `.opencode/opencode.json(c)` then
  `opencode.json(c)` (in that order) and load
  after the `AGENTS.md` chain in listed order,
  sharing its per-file/total caps, in CLI turns,
  desktop turns, `boc instructions [show]` and
  Settings → Project context (configured files
  named with their layer). Relative paths/globs
  resolve against the project root, then
  repo-bounded ancestors; glob matches sorted,
  bounded walk, ≤32 files/entry, ≤64
  entries/layer, ≤128 total. Safety: trusted/
  user layers may name `~/…` and absolute
  paths/globs; a project entry is confined to
  relative paths inside the tree it resolves in
  (absolute/`~/`/`..` dropped with a warning,
  symlinked-dir escape refused at load) — a
  checkout must not pull arbitrary local files
  into a prompt that leaves the machine. URL
  entries are dropped with a warning, never
  fetched (deliberate deviation from OpenCode;
  no config-named network fetch per turn);
  `{env:…}`/`{file:…}` never substituted;
  strict types, warning values never echoed;
  missing files, empty globs, duplicates of an
  already-loaded file and symlink/binary skips
  are reported, never silent. `boc import`
  carries the array raw; inspection/`boc config
  get instructions` show entries with URL
  entries redacted; wholesale set/unset refuses;
  doctor names entry/layer counts. Honest
  limits: no URL fetching, no ancestor search
  beyond the repo boundary, desktop live MCP
  still catalog-connect only, shell uncompiled
  on this VM (webkit2gtk/gtk) — UI/DEMO-tested.
  Screenshot
  `docs/screenshots/instructions-config.png`
  (DEMO, assertions first).

## Closed in round 231

- **JSON-config custom commands + global
  command dirs** (rows 4/5/6 improve; counts
  unchanged **16 present / 24 partial /
  4 missing**): OpenCode commands defined in
  config — `"command": { "test": { "template":
  … } }` in `opencode.json(c)` — were
  completely invisible here; only Markdown
  files loaded, and the global
  `~/.config/opencode/commands` dir was not
  read either. Now the `"command"` /
  `"commands"` maps load live from project
  `.opencode/opencode.json(c)` then
  `opencode.json(c)`, user `config.json`, an
  `OPENCODE_CONFIG` file and global
  `~/.config/opencode` (`OPENCODE_CONFIG_DIR`),
  with global Markdown `command(s)/` dirs —
  precedence project Markdown > project JSON >
  user Markdown/JSON > custom > global >
  plugins (Markdown same-name wins,
  `"command"` beats `"commands"` with a
  warning, mirroring JSON agents). Fields:
  `template` required (≤64 KiB), `description`,
  `agent: plan|build` sets the turn mode,
  `model`, `subtask`/`subagent` (`subagent`
  wins; `true` warns not supported — commands
  run as a normal turn, not a subagent;
  `false` is silent, already the behaviour).
  A custom `agent:` name (JSON or Markdown
  frontmatter) is now recorded and warned as
  not applied — the turn keeps its selected
  agent, because expansion runs after agent
  resolution in both shells — instead of being
  dropped as an invalid mode. Safety: strict
  types (wrong-typed fields warn by name,
  values never echoed), whole-template
  `{file:<path>}` confined to the config
  file's directory tree, `{env:...}` never
  substituted, shell-injection syntax stays
  literal + warned, symlinked/oversized/
  unparseable config files skipped whole with
  one error. Surfaces: `boc commands
  list/expand` (JSON gains `agent`), chat
  expansion, desktop Settings list + palette/
  slash autocomplete via the existing DTO
  (gains `agent`), `boc import` carries the
  maps raw, config inspection / `boc config
  get command` show names only (never
  templates), wholesale set/unset refuses.
  Also fixed two stale UI contract tests
  (round-230 `apply_sampling` pin; structured
  keys list). Honest limits: command
  `agent: <custom>` and `subtask: true` not
  applied, no shell injection by design, no
  full-access General, desktop live MCP still
  catalog-connect only, shell uncompiled on
  this VM (webkit2gtk/gtk) — UI/DEMO-tested.
  Screenshot
  `docs/screenshots/commands-json.png`
  (DEMO, assertions first).

## Closed in round 230

- **Per-agent `variant`/`options`** (rows 2/9
  improve; counts unchanged **16 present /
  24 partial / 4 missing**): OpenCode passes
  extra agent options through to the provider
  (`reasoningEffort`, `textVerbosity`, …) and a
  `variant` names a model variant; here both
  warned as not applied. Now Markdown and JSON
  agents carry `variant:` (or V2 `model#variant`)
  and model options — an `options:` /
  `providerOptions:` map or top-level passthrough
  keys, snake_case and camelCase — mapped onto
  an allowlist of validated sampling fields
  (temperature, top_p, top_k, min_p, penalties,
  maxTokens, seed, reasoningEffort,
  parallelToolCalls, stop, responseFormat,
  toolChoice, textVerbosity sent as `verbosity`,
  a new sampling field). Arbitrary provider-body
  passthrough is deliberately not replicated: a
  project agent must not override
  model/messages/tools or smuggle unvalidated
  fields, so reserved/unknown keys warn by name
  (values never echoed, stop text never listed)
  and out-of-range values refuse by field.
  A reasoning-level variant
  (minimal/low/medium/high/max) applies as
  reasoning effort; custom/catalog variant names
  warn as not applied (no Models.dev catalog
  here). Precedence on a primary turn: explicit
  flag/UI Reasoning picker > agent top-level
  temperature/top_p > agent options > agent
  variant > standing config, source `agent` in
  dry-run/session JSON (verbosity included).
  Built-in overrides and `default_agent` agents
  carry theirs through the same path; subagent
  children keep the turn sampling, as with agent
  model/temperature. The Experiential Labs guard
  still refuses an agent minimal/medium variant
  by name (fix named) and strips
  `parallel_tool_calls`. Surfaces: `boc agents`
  list/show + JSON (variant, option names;
  values in show, stop count only), desktop
  picker/turn toasts name variant + option
  names. Honest limits: no arbitrary passthrough,
  no custom variants, no full-access General,
  desktop live MCP still catalog-connect only,
  shell uncompiled on this VM (webkit2gtk/gtk)
  — UI/DEMO-tested. Screenshot
  `docs/screenshots/agent-variant.png`
  (DEMO, assertions first).

## Closed in round 229

- **`default_agent`** (rows 2/5/6 improve;
  counts unchanged **16 present / 24 partial
  / 4 missing**): OpenCode's configured
  primary agent was silently ignored — every
  turn started as plain Build. Now a turn
  with no explicit selection starts as the
  configured agent: CLI without `--agent`
  (the applied default and its source are
  named on the turn), desktop picker Default
  (labelled `Default (<name>)`, toast states
  the rule, result note marks
  `(default_agent, …)`), with the agent's
  prompt/steps/temperature/top_p/
  `permission:`/`tools:` applied through the
  existing paths. Layers merge live — user
  `config.json` > `OPENCODE_CONFIG` > global
  `~/.config/opencode/opencode.json(c)`
  (`OPENCODE_CONFIG_DIR`) — re-read per
  turn/listing, never persisted back.
  Project `opencode.json(c)` may suggest one
  only when no user/global layer sets it,
  naming only a project or built-in agent
  (a checkout must not auto-apply an agent
  whose `permission:` overlay may loosen),
  and an automatically applied project agent
  cannot redirect the CLI turn model (the
  round-225 override guard, generalised).
  Explicit selection wins: `--agent <name>`
  (explicit `build` is the opt-out), the
  picker's new explicit Build option, and
  explicit Plan mode over a custom default;
  `default_agent: "plan"` selects Plan,
  `"build"` resolves the build override.
  Unknown/hidden/disabled/subagent-only/
  `task` defaults warn and fall back to the
  mode's built-in/override instead of
  bricking turns; invalid values are never
  echoed. Surfaces: `boc config set|get
  default_agent`, `boc agents` (header,
  `[default]` row, JSON report), `boc models
  --json`, `boc doctor`, chat dry-run,
  Settings merged row; `boc import` carries
  it. Honest limits: explicit Plan mode
  replaces rather than composes with a
  custom default (OpenCode keeps one primary
  agent per session; our toggle is the
  explicit choice), no full-access General,
  per-agent `variant`/`options` still warn,
  desktop live MCP still catalog-connect
  only, shell uncompiled on this VM
  (webkit2gtk/gtk) — UI/DEMO-tested.
  Screenshot
  `docs/screenshots/agent-default.png`
  (DEMO, assertions first).

## Closed in round 228

- **Top-level config `permission`** (rows 5/6/13
  improve, row 3 improves; counts unchanged
  **16 present / 24 partial / 4 missing**):
  OpenCode's standing permission rules were the
  next merged-config gap — and a safety one: a
  global `"permission": {"bash": "deny"}` was
  silently ignored here, so `--yes` could
  auto-approve what the user had denied in
  their OpenCode config. Now each layer's
  `permission` (decision string for every tool,
  or tool → decision / nested pattern map;
  OpenCode aliases like `webfetch`/`grep`,
  MCP names and globs, 64-entry cap, unknown
  keys and `external_directory`/`doom_loop`
  warn by name) becomes one per-turn overlay
  layer over the persisted rules, re-read per
  turn/listing and never persisted into the
  rule file. Global / `OPENCODE_CONFIG` / user
  `config.json` may loosen (the user's own
  definitions); project `opencode.json(c)`
  (root and `.opencode/`) may only tighten — a
  checkout can deny/ask more, never
  auto-allow. Across layers a restriction
  sticks (any deny denies, any ask asks, a
  sibling allow never erases it — the agent
  overlay shape, not OpenCode's later-wins
  merge, so no layer silently widens another's
  restriction). The selected agent's own
  `permission:` map layers over the config
  layers; CLI primary turns, `@agent` mention
  validation, subagent children and desktop
  send/mention/task/gate paths all carry the
  combined overlay (stripped before the shell
  gate returns to state). A config deny
  refuses even under `--yes`; `--yes`/
  `--deny-asks` never answer the `question`
  tool, and a config `question: deny` refuses
  that tool without answering anything.
  Surfaces: `boc permissions list` names the
  layers, `boc permissions check` reports the
  effective decision beside the persisted one
  (alias tools now normalize, so `check
  webfetch` names `web_fetch`), chat dry-run
  + session line, `boc doctor`, Settings →
  Project context merged row — sources, tool
  names, counts and trust only, patterns
  never repeated. `boc import` carries
  `permission` raw (the explicit trust act);
  `boc config show/get` show tool names only
  and wholesale set/unset refuses like other
  structured keys. Honest limits: no
  `external_directory`/`doom_loop`/policy
  layer, no per-agent `permission.task`
  allowlist surface beyond config/agent
  patterns, restriction-sticks deviates from
  later-wins merge, desktop live MCP still
  catalog-connect only, shell uncompiled on
  this VM (webkit2gtk/gtk) — UI/DEMO-tested.
  Screenshot
  `docs/screenshots/config-permission.png`
  (DEMO, assertions first).

## Closed in round 227

- **Disabled/enabled providers + MCP timeout/
  headers** (rows 5/6/7/10 improve; counts
  unchanged **16 present / 24 partial /
  4 missing**): `disabled_providers` unions
  across global / `OPENCODE_CONFIG` / user /
  project layers (a disable sticks) and
  `enabled_providers` intersects (no layer
  widens another's; disabled wins over the
  allowlist, as in OpenCode). Project config
  may only tighten both — restricting providers
  cannot redirect content, unlike
  provider/mcp/model keys, which stay ignored.
  A single layer's empty allowlist is ignored
  with a warning (a copied template must not
  brick everything); an intersection sharing
  nothing refuses every provider with a warning.
  Enforcement: `boc chat` explicit/`--default`
  refuses before anything is stored/contacted
  (never a silent fallback), agent/command
  `model:` naming a disabled provider is not
  applied, the small model falls back to the
  turn model, `boc models` marks disabled
  providers and lists the effective lists,
  desktop picker excludes them (no live
  `/models` contact) and a saved selection
  naming one refuses in send; dry-run, doctor,
  Settings → Project context and
  `boc config show/get/validate` report the
  lists (ids only; wholesale set/unset refuses
  like other structured keys). MCP: extra
  remote headers are sent on every request
  (CLI chat/check, desktop catalog connect
  incl. OAuth completion; configured Bearer
  used when no OAuth token), reserved
  transport names (`Host`, `Content-Type`,
  `Accept`, `Mcp-Session-Id`, …) and non-Bearer
  `Authorization` refuse by name, values never
  shown (names only in installed/check/dry-run/
  Settings). Per-server `timeout` (ms,
  100–600000, wrong type/out of range refuses
  by name) bounds stdio + HTTP requests;
  explicit `boc mcp check --timeout` wins,
  absent keeps our 120s default (deviation
  from OpenCode's 5s, so a first `npx`/`uvx`
  download is not failed). `boc import` carries
  the lists and MCP headers/timeout (unusable
  entries/reserved headers dropped). Honest
  limits: desktop live MCP tools still need a
  catalog connect (trusted-only servers are
  listed, CLI auto-connects); no provider
  catalog, managed/remote config or other
  OpenCode keys; shell uncompiled on this VM
  (webkit2gtk/gtk) — UI/DEMO-tested.
  Screenshot `docs/screenshots/provider-lists.png`
  (DEMO, assertions first).

## Closed in round 226

- **Live merged trusted OpenCode config**
  (rows 5/6 improve substantially, rows 7/9/10
  improve, row 8's header claim made true; counts
  unchanged **16 present / 24 partial /
  4 missing**): providers, the default `model`
  and `mcp` servers from global
  `~/.config/opencode/opencode.json(c)`
  (`OPENCODE_CONFIG_DIR`) and an
  `OPENCODE_CONFIG` file merge live under the
  user's own config, field-for-field, re-read per
  turn/listing and never persisted — editing
  global config applies without re-import, and a
  Settings save cannot bake a global provider
  into user config. Both v1/v2 shapes
  (`provider`/`providers`, `mcp` map /
  `mcp.servers` / `mcpServers`), direct and
  `options` spellings. Safety deviation: project
  `opencode.json(c)` provider/mcp/model keys are
  ignored with one warning naming the key classes
  — a checkout must not redirect conversation
  content to an endpoint or live-add an MCP
  server command; `boc import` remains the
  explicit trust act. `{env:NAME}` substitutes
  for provider base URL/key/headers and MCP
  url/command/args/env/headers; `{file:...}` is
  never read; a whole-value `{env:NAME}` apiKey
  is an env reference, not a literal key (import
  fixed too). Provider headers are actually sent
  now, with reserved headers refused and names
  only in `boc models`, dry-run, doctor and
  Settings. A non-OpenAI-compatible `npm`
  provider with no base URL is skipped with a
  warning (this client speaks the OpenAI
  dialect). MCP: user entries overlay trusted
  ones field-for-field (an OAuth stub inherits
  the trusted endpoint), a disable in any layer
  sticks, `boc mcp add/enable/disable/remove`
  refuse or name trusted remainders by source,
  and catalog connect warns on a trusted disable.
  Desktop: picker lists config-only/trusted
  providers, merged default pre-selected (saved
  selection wins), Settings → Project context
  lists the merged state, command/agent `model:`
  may name a trusted provider. Honest limits:
  desktop live MCP tools still need a catalog
  connect (trusted servers are listed, CLI
  auto-connects); non-Authorization MCP headers
  refuse connect; model definitions carry no
  context/pricing (never guessed);
  `disabled_providers`/`enabled_providers`, MCP
  `timeout`, managed/remote config and other
  keys unimplemented; import still drops MCP
  env/headers (live merge preserves them);
  `boc config show/get` inspect the user file
  only. Screenshot
  `docs/screenshots/merged-config.png` (DEMO).

## Closed in round 225

- **Built-in agent override** (row 2 improves,
  rows 3/13 improve; all stay Partial; counts
  unchanged **16 present / 24 partial /
  4 missing**): a Markdown file or JSON entry
  named `build`, `plan` or `task` (any discovery
  layer, Markdown same-name wins as before)
  replaces that built-in. Description and prompt
  may be omitted (inherited/empty — the common
  OpenCode JSON shape of only model/permission
  set loads); prompt/steps/temperature/top_p/
  `permission:`/`tools:`/color/hidden apply as
  for a custom agent. The role is forced:
  build/plan stay primary, plan stays read-only,
  task stays the read-only subagent, and a
  `mode:` asking to widen warns and is ignored.
  The build/plan override applies automatically
  to Default turns in its mode — CLI no
  `--agent` / `--plan`, desktop Default picker +
  Plan/Build toggle (picker Default names the
  build override; overrides are not picker
  entries) — while selecting a custom agent
  replaces it rather than layering, and explicit
  `--agent build|plan` resolves the override.
  `disable: true` refuses that mode (or generic
  delegation/`@task`) by name; a hidden task
  override refuses `@task` only. The task
  override governs generic delegation and
  `@task` (prompt/steps/`permission:`/`tools:`
  layered over the primary's overlay; model/
  temperature/top_p do not apply, like every
  subagent). Safety: project overrides are
  tighten-only and an automatically-applied
  project override cannot redirect the turn
  model (user/global override, or explicitly
  naming `--agent build|plan`, may; desktop
  model picker still wins); overlays stay
  per-turn and never persisted, deny beats
  `--yes`, `--yes`/`--deny-asks` never answer a
  question, and picker/@menu changes are
  next-turn/text-insertion only, mid-turn
  included. Surfaces: `boc agents` effective
  list (`[override]`, `override_count`,
  `overrides_builtin`, no duplicates), `boc
  agents show build|plan|task`, dry-run/session
  `agent_overrides_builtin`, mention JSON.
  Honest limits: no full-access General/Scout,
  per-agent `variant`/`options` still warn, a
  slash command's mode still governs the tool
  surface over the loaded override, and the shell
  is still uncompiled on this VM
  (webkit2gtk/gtk missing) — UI/DEMO-tested, no
  runtime claim. Screenshot
  `docs/screenshots/agent-override.png` (DEMO,
  assertions first).

## Closed in round 224

- **Small model** (row 9 improves, rows 5/6
  improve; all stay Partial; counts unchanged
  **16 present / 24 partial / 4 missing**): the
  OpenCode `"small_model": "<provider>/<model>"`
  key is read live per turn from trusted layers
  only — user `config.json` > `OPENCODE_CONFIG`
  file > global `~/.config/opencode`
  (`OPENCODE_CONFIG_DIR`) — and a project
  `opencode.json(c)` naming one is ignored with a
  warning, because titles/summaries send
  conversation content to that provider and a
  checkout must not redirect it. Strict form
  validation shared by discovery, `boc config
  set|get|show|validate`, `boc import`, `boc
  models`, `boc doctor` and resolution (unknown
  provider / missing base URL / unsafe endpoint
  warn by provider name, values never echoed).
  Uses: compaction summaries run on the small
  model (fallback: turn model, then extractive —
  compaction never fails the run), and a brand-new
  session is titled from its first exchange (CLI
  new saved session without `--title`; desktop
  "New session" first turn, sidebar updated from
  `session_title`; continued/forked/ephemeral/
  `--title`/named sessions never retitled). The
  title reply is sanitized (one line, decoration
  stripped, 60-char cap, placeholders refused),
  the exchange is bounded and treated as data,
  the call is time-bounded, and no turn sampling
  rides along (Experiential Labs never receives
  minimal/medium or `parallel_tool_calls` from
  here). Surfaces: `boc chat` stderr line +
  `--dry-run` preview (JSON + text) + result-line
  `title`, Settings → Project context row.
  Safety: no permission/question prompt is
  answered as a side effect; mid-turn the listing
  is read-only and queued prompts are unaffected.
  Honest limits: no catalog small-model default
  when unconfigured (titles derive locally /
  stay "New session", summaries use the turn
  model), small-model calls are not
  usage-recorded, subagent children do not
  inherit it, and the shell is still uncompiled
  on this VM (webkit2gtk/gtk missing) —
  UI/DEMO-tested, no runtime claim. Screenshot
  `docs/screenshots/small-model.png` (DEMO,
  assertions first).

## Closed in round 223

- **MCP resources + prompts** (row 11, was
  Missing; counts now **16 present / 24 partial /
  4 missing**): `initialize` capabilities are
  captured; a server advertising `resources`
  and/or `prompts` registers catalog tools beside
  its own tools — `mcp__<server>__list_resources`
  (resources + templates), `…__read_resource`,
  `…__list_prompts`, `…__get_prompt` — in
  `boc chat` and desktop turns alike, through the
  existing registration path. Names join the same
  disambiguation as real tools (a server tool
  literally named `list_resources` keeps its name,
  the catalog tool becomes `…__list_resources__2`).
  Listing is lazy and paginated (100-page /
  1000-entry caps, deduped, unusable entries
  dropped), so connect cannot be broken by a bad
  catalog and an unadvertised capability is never
  requested. Arguments are strict (unknown keys
  refuse by name, values never echoed; URI
  whitespace/control/cap validation, prompt
  arguments string-valued and capped). Safety:
  catalog tools never declare read-only, so plan
  mode and subagent children exclude them and the
  permission gate defaults to ask (`--yes`/
  `--deny-asks` behave as for any MCP tool; no
  permission/question prompt is answered as a
  side effect); resource/prompt content is
  labelled server-supplied untrusted data, binary
  `blob` payloads are placeholders, and a fetched
  prompt returns as tool output — server-claimed
  `system`/`user` roles are shown as labels, never
  injected as messages. Surfaces: `boc mcp check`
  lists capability flags plus resource/template/
  prompt names, counts and prompt argument names
  (URIs, descriptions and bodies never shown; a
  catalog list failure is a warning beside the
  tools, not a failed check), and the desktop MCP
  card names the catalog (shell DTO flags only).
  Honest limits: no `@` resource attach, no
  prompt slash commands, no
  subscriptions/completion or template-expansion
  UI, and the shell is still uncompiled on this
  VM (webkit2gtk/gtk missing) — UI/DEMO-tested,
  no runtime claim. Screenshot
  `docs/screenshots/mcp-resources.png` (DEMO,
  assertions first).

## Closed in round 222

- **Formatters** (row 17, was Missing; rows 5/6
  improve; counts now **16 present / 23 partial /
  5 missing**): the OpenCode `"formatter"` key is
  read live per turn — `true` enables the
  built-ins (and resets inherited entries),
  `false` disables, an object enables and
  overrides/adds named entries (`command` argv
  with `$FILE`, `extensions`, `environment`,
  `disabled`; strict validation, warnings by
  field name, command/environment values never
  echoed). 25 of OpenCode's 26 built-ins in
  registered matching order with their project
  requirements (Prettier/oxfmt need the
  `package.json` dependency, Biome its config,
  clang-format `.clang-format`, Ruff a Ruff
  config, ocamlformat `.ocamlformat`, Pint the
  composer entry; project-local
  `node_modules/.bin`/`vendor/bin` preferred,
  then PATH). Matching is the final extension,
  case-sensitive; each match is tried until one
  exits successfully (30s timeout, killed past
  it); a missing executable/requirement skips
  silently, a failure is reported by name + exit
  status only (stderr never echoed) and the edit
  stands. Formatting runs inside
  `write_file`/`edit_file` after the write and
  before the undo snapshot commits, so
  undo/redo/diff see the formatted content; the
  tool result notes what ran. Surfaces:
  `boc formatters [list] [--json]` (program name
  + argument count, environment key names only),
  `boc chat --dry-run` preview, Settings →
  Project context listing, `boc import` carries
  the key, config saves preserve it,
  `boc config show/get` show names only.
  Safety: formatters are off by default (as
  OpenCode now ships them); only user config,
  an `OPENCODE_CONFIG` file, or global
  `~/.config/opencode` may enable or define a
  command — project `opencode.json(c)` is
  tighten-only (`"formatter": false` or
  `disabled: true`; enabling/redefining is
  ignored with a warning), because a formatter
  command is code execution and several
  built-ins load project config that can itself
  be code. The write/edit still passes the
  permission gate first; no permission/question
  prompt is answered as a side effect; subagent
  children (read-only) never format. Honest
  limits: no `htmlbeautifier`, `air`
  self-identification not replicated, custom
  entries match in name order (our JSON maps are
  sorted) not object order, detection does not
  look above the project root, and the shell is
  still uncompiled on this VM (webkit2gtk/gtk
  missing) — UI/DEMO-tested, no runtime claim.
  Screenshot `docs/screenshots/formatters.png`
  (DEMO, assertions first).

## Closed in round 221

- **JSON-config agents + `color` + global OpenCode
  agents dir** (row 2, rows 5/6 improve; all stay
  Partial; counts unchanged **16 present /
  22 partial / 6 missing**): the `"agent"` /
  `"agents"` maps are read live at every discovery
  from project `.opencode/opencode.jsonc|json` then
  `opencode.jsonc|json`, the user's own
  `config.json`, an `OPENCODE_CONFIG` file, and
  global `~/.config/opencode/opencode.jsonc|json`
  (`OPENCODE_CONFIG_DIR` overrides the global dir,
  which also contributes `agent/` + `agents/`
  Markdown). Precedence: project Markdown >
  project JSON > user Markdown > user JSON >
  custom config > global Markdown > global JSON —
  first name wins, so custom Markdown beats JSON
  for the same name, and `"agent"` beats `"agents"`
  within one file (warned). Same fields as
  frontmatter plus `prompt` (omittable; a whole
  `{file:<path>}` reference is read only from
  inside the config file's own directory tree,
  canonicalized so `..`/symlinks cannot escape;
  `{env:...}` is left literal with a warning, never
  substituted into a prompt), `maxSteps` alias,
  strict types (wrong-typed/out-of-range fields
  warn by field name, values and permission
  patterns never echoed; `variant`/`options` warn
  as not applied; unknown keys warn by name).
  Safety is unchanged: project JSON agents are
  tighten-only like project Markdown, user/global
  agents may loosen, overlays stay per-turn and
  never persisted, deny beats `--yes`, and no
  permission/question prompt is answered as a side
  effect (picker/menu changes are next-turn /
  text-insertion only, mid-turn included).
  `color` (`#rrggbb` or primary/secondary/accent/
  success/warning/error/info, Markdown and JSON)
  renders as the picker and `@` menu dot,
  re-validated in the UI before it reaches a style.
  `boc import` now carries the agent maps,
  `AppConfig` preserves them across saves, and
  `boc config show/get` report agent names only
  (wholesale set/unset refuses like providers).
  Honest limits: built-in override still refuses
  by name, providers/MCP in a project
  `opencode.json` are still import-only (a
  checkout cannot live-add an endpoint or a server
  command), symlinked config files are skipped
  with a collected error, and the shell is still
  uncompiled on this VM (webkit2gtk/gtk missing) —
  UI/DEMO-tested, no runtime claim. Screenshot
  `docs/screenshots/agent-json.png` (DEMO,
  assertions first).

## Closed in round 220

- **`@mention` custom-agent invocation + named
  delegation** (rows 2 + 3, row 13 improves; all
  stay Partial for the reasons in the table; counts
  unchanged **16 present / 22 partial / 6
  missing**): a bare `@name` matching an enabled,
  non-hidden `mode: subagent|all` Markdown agent
  (or `@task`, the built-in generic) manually
  invokes it as a deterministic read-only child run
  before the primary turn, sequentially, at most 4
  distinct per message, in `boc chat` and desktop
  send/edit/regenerate (queued prompts carry their
  text, so mentions resolve when they send). The
  child gets the stripped task text plus `@file`
  attached context; its report (or failure report)
  joins the model-facing prompt, the stored message
  stays as typed, and a compacted transcript
  restores the typed text. The named agent's
  prompt (first appended section, never stored),
  `steps` cap, `tools:` narrowing and `permission:`
  overlay apply to the child, layered over the
  primary agent's overlay so neither loosens the
  other; its `model:`/temperature/top_p do not
  (child runs on the turn provider/model/sampling,
  reported in CLI stderr/preview). The `task` tool
  also takes an `agent` argument — visible
  subagents listed by name+description in the tool
  description for model delegation, hidden agents
  resolvable when named, strict argument validation
  (unknown key/agent or wrong type refuses by
  name). Agent namespace wins over a same-named
  file (`@"name"` is the file); quoted and
  code-span/fence tokens never invoke; a token
  naming a disabled/hidden/primary-only agent or
  `@build`/`@plan` refuses the turn by name before
  anything is stored/spawned/contacted, as do a
  primary agent disabling `task`, a tool
  restriction removing `task` (CLI), a
  persisted/overlay `task` deny, `--deny-asks`
  meeting an `ask` rule (CLI), an empty task, and
  an over-cap child prompt. A mention is the
  user's explicit invocation, so an `ask` rule
  raises no prompt of its own; `--yes` answers
  nothing here and no permission/question prompt is
  answered as a side effect (the `@` menu stays
  closed while either waits; picking only inserts
  text, mid-turn queueing included). Desktop `@`
  menu offers agents first (kind label +
  description), then files; outcome chips render
  beside `@file` chips from the live
  `agent_mentions` event or the result aggregate.
  CLI `--dry-run` previews mentions (names/counts
  only), `--json` emits an `agent_mentions` line,
  and Ctrl+C/Stop during a mentioned run skips the
  primary turn. Honest limits: the child is always
  read-only (no full-access General), reports are
  not stored as navigable child sessions, and the
  shell is still uncompiled on this VM
  (webkit2gtk/gtk missing) — UI/DEMO-tested, no
  runtime claim.

## Closed in round 219

- **Desktop custom-agent picker** (rows 2 + 13; both stay
  Partial for the reasons in the table; counts unchanged
  **16 present / 22 partial / 6 missing**): composer
  picker (Default + usable primary/all, enabled,
  non-hidden agents; EN/AR chrome, near-black design
  preserved) fed by the shell's `list_custom_agents`
  (discovery re-run per session switch; no prompt
  bodies or permission patterns reach the UI — counts
  and tool names only). The selection rides on
  send/edit/regenerate and is re-resolved in the shell
  against the session project before anything is
  stored or truncated (core `resolve_primary_agent`,
  shared validation with the CLI: unknown / disabled /
  subagent-only refuse by name). Applied per turn:
  prompt as the first appended system section (never
  stored, inherited by subagent children), `steps`
  cap, temperature/top_p over standing config, the
  `permission:` overlay (project tighten-only, user
  may loosen, never persisted, stripped before the
  gate returns to app state so it cannot leak into
  later turns), and `tools:` removal after MCP
  registration with subagent children narrowed under
  the same overlay. The Plan/Build toggle still
  decides read-only vs full tools. The model picker
  is the explicit selection and wins over the agent's
  `model:` — choosing an agent switches the picker
  visibly when its model is listed, and an unlisted
  model is reported, never guessed. Mid-turn the
  picker changes the next turn only; queued prompts
  keep the agent they were queued under (badge in the
  queue panel); a selection that stops resolving in a
  new project falls back to Default with a toast,
  never sends stale. Shell still uncompiled on this
  VM (webkit2gtk/gtk missing) — UI/DEMO-tested, no
  runtime claim.

## Closed in round 218

- **Question tool** (row 30, was Missing; counts now
  **16 present / 22 partial / 6 missing**): core
  `question` tool with strict argument validation
  (1–4 questions, 2–8 options each, duplicate labels /
  unknown keys / wrong types refuse by name), answers
  validated against the questions asked before they reach
  the model, custom free-form answer always available,
  `multiple` selections, and dismissal (button/Esc/
  backdrop/empty line/EOF/timeout) cancelling with a
  tool result that says no answer was given — nothing
  answers it on the user's behalf (`--yes`/`--deny-asks`
  answer permission asks only). Desktop: modal over the
  paused turn (EN/AR chrome, model text as text, queue
  and composer treat it like a permission pause, stop
  clears it; shell still uncompiled on this VM). CLI:
  offered only when stdin is a terminal (numbered options
  + custom line on stderr, `question_request` JSONL line
  in `--json` mode, dry-run preview reports availability,
  `--tools question` off-terminal refuses by name).
  Read-only, so plan mode may ask; subagent children
  never get it. Permission: `question` defaults to allow
  (including pre-218 rule files with no question rule),
  a persisted deny/ask or a custom agent's
  `permission: { question: deny }` / `tools: { question:
  false }` still applies (row 13 improves within Partial).

## Closed in round 217

- **Per-agent `permission:` / `tools:` maps** (rows 2, 13; both stay
  Partial for the reasons in the table): block, flow and scalar
  forms; nested pattern maps; OpenCode aliases (`webfetch`,
  `grep`/`glob`/`list` → `search`, `patch` → `edit`, `skill`,
  `todowrite`, …); MCP names and globs; duplicates last-wins;
  unknown keys (`question`, `external_directory`, `doom_loop`,
  typos) and invalid values warn by name, pattern text never
  echoed into warnings, list JSON or previews. The permission map
  is a per-turn overlay on the persisted gate, never persisted
  itself: a project agent may only tighten (stricter of base and
  overlay wins, so a cloned repo cannot ship an auto-allow), a
  config-dir agent may also loosen as OpenCode applies it, an
  overlay `deny` refuses even under `--yes`, and `--yes` /
  `--deny-asks` still answer an overlay `ask`. `tools: false`
  removes the tool from the turn registry (MCP globs match real
  connected names; disabling every MCP tool skips connecting),
  narrows subagent children, and the child's gate carries the
  same overlay. `--tools` naming an agent-disabled tool refuses
  by name in preview and real turn alike. Counts unchanged:
  **15 present / 22 partial / 7 missing** — rows 2 and 13 move
  within Partial, not out of it.

## Closed in round 216

- **Custom Markdown agents** (row 2, was Missing): discovery
  (`.boc/agents` > `.opencode/agent` > `.opencode/agents` > config
  `agents/`, first name wins, symlinks/hidden/oversized refused or
  skipped with errors collected), strict frontmatter
  (description/mode/model/temperature/top_p/steps/disable/hidden;
  unsupported keys warn by name, never silently dropped),
  `boc agents [list] [--json]` (prompt bodies omitted from list JSON),
  `boc agents show [--json] <name>`, and `boc chat --agent <name>`
  applying prompt (first appended section, never stored), steps cap,
  temperature/top_p (flag > agent > config, source `agent`), and model
  (only with `--default`; explicit preset/model wins; unresolvable
  agent model warns and keeps the default). Unknown/disabled/
  subagent-only/reserved-name agents refuse by name before a stdin
  prompt is consumed. Shell completions and `--help` cover the new
  command and flag.
- **JSONC + v2 config import** (row 5): comments and trailing commas
  (string-aware; unterminated comment/string refuse), `"providers"`
  map and `"mcp": { "servers": {...} }` shapes alongside the v1 shapes.
- **Experiential Labs output limit corrected to 128000** (was 393216):
  Nibal's tested OpenCode config found 128000 works with GitHub MCP
  while 131072/393216 fail with free-provider 429s. Context stays
  655360, variants `low/high/max` only, `parallel_tool_calls` never
  sent, own key only. Historical changelog/morning entries that say
  393216 are superseded by this round.
- **Indented code blocks** in assistant Markdown (display parity
  detail): four spaces or a tab after a blank line renders as code
  with the same surface as fences; see CHANGELOG round 216.

## Parked (needs Nibal / external / security decision)

Publish, GitHub Actions, final name/bundle ID, SignPath application,
Microsoft Store, update channel + signing key, release/installers,
docs hosting, reqwest-TLS choice, dictation, HP compile of the Tauri
shell, remote-image CSP change (`img-src self/data` stays), share-link
service, plugin/custom-tool code execution, serve/web/attach/IDE
surface. SignPath preparation remains exactly as prepared: not
applied, nothing signed, MSIX not submitted.
