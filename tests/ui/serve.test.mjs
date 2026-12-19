/* Round 373 serve/web/attach/ACP (OpenCode parity row 38):
 * loopback-by-default server + web UI + attach client + ACP
 * stdio surface. Behaviour is Rust-tested over real sockets
 * (crates/cli/src/serve.rs); here the wiring and the safety
 * contract are pinned: dispatch/help/completions know the
 * commands, turns reuse `boc chat --json` through the bridge,
 * non-loopback binds and remote attach refuse without the
 * explicit flag, the token is always required, and the web UI
 * ships no external assets.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const cli = read("crates/cli/src/main.rs");
const serve = read("crates/cli/src/serve.rs");
const completions = read("crates/core/src/completions.rs");
const docs = read("docs/SERVE.md");

test("cli contract: serve/webui/attach/acp dispatched, helped, completed", () => {
  assert.match(cli, /^mod serve;$/m);
  for (const cmd of ["serve", "webui", "attach", "acp"]) {
    assert.match(cli, new RegExp(`Some\\("${cmd}"\\) => \\{`));
    assert.match(completions, new RegExp(`"${cmd}",`));
  }
  assert.match(cli, /boc serve \[--host <ip\|localhost>\]/);
  assert.match(cli, /boc attach \[--url <http:\/\/127\.0\.0\.1:4096>\]/);
  assert.match(cli, /boc acp \[--cwd <dir>\]/);
});

test("safety contract: loopback default, explicit flags, token always", () => {
  assert.match(serve, /refusing to bind non-loopback address/);
  assert.match(serve, /--allow-non-loopback/);
  assert.match(serve, /refusing non-loopback attach URL/);
  assert.match(serve, /--allow-remote/);
  assert.match(serve, /BOC_SERVE_TOKEN/);
  assert.match(serve, /printed exactly once|shown once/);
  assert.match(serve, /fn token_matches/);
  assert.match(serve, /no CORS grant is ever issued/);
  assert.match(serve, /DNS-rebinding defence|Host-header/);
  assert.match(docs, /no hosted mode/i);
  assert.match(docs, /no editor extension/i);
});

test("turn contract: same chat turn via the bridge, no second loop", () => {
  assert.match(serve, /"chat"\.to_string\(\),\n\s+"--json"\.to_string\(\),\n\s+"--session"\.to_string\(\)/);
  assert.match(serve, /\.env\(SERVE_BRIDGE_ENV, "1"\)/);
  assert.match(cli, /serve::SERVE_BRIDGE_ENV/);
  assert.match(serve, /permission_request/);
  assert.match(serve, /question_request/);
  assert.match(serve, /text\/event-stream/);
});

test("web UI contract: inline, near-black, no external assets", () => {
  const htmlStart = serve.indexOf("const WEB_UI_HTML");
  const html = serve.slice(htmlStart, serve.indexOf("</html>", htmlStart));
  assert.match(html, /--bg:#0a0a0b/);
  assert.doesNotMatch(html, /<script src/);
  assert.doesNotMatch(html, /<link rel="stylesheet"/);
  assert.doesNotMatch(html, /https?:\/\//);
  assert.match(html, /sessionStorage/);
});

test("acp contract: initialize/new/prompt/cancel, honest refusals", () => {
  for (const method of ["initialize", "session/new", "session/prompt", "session/cancel"]) {
    assert.match(serve, new RegExp(`"${method.replace("/", "\\/")}"`));
  }
  assert.match(serve, /session\/request_permission/);
  assert.match(serve, /mcpServers over ACP are not supported/);
  assert.match(docs, /stopReason/);
});

test("run --attach spelling contract (round 374)", () => {
  // One translator, one attach parser: dispatch routes the
  // OpenCode spelling through serve.rs, shell run untouched.
  assert.match(serve, /pub fn translate_run_attach_args/);
  assert.match(serve, /RUN_ATTACH_USAGE/);
  assert.match(cli, /serve::translate_run_attach_args\(&args\)/);
  assert.match(cli, /boc run --attach <http:\/\/127\.0\.0\.1:4096>/);
  assert.match(completions, /vflag\("--attach"\)/);
  assert.match(completions, /flag\("--continue"\)/);
  // Unsupported run flags refuse by name, never silently drop.
  for (const needle of [
    "--share is not supported",
  ]) {
    assert.ok(serve.includes(needle), needle);
  }
  // --continue resumes newest non-archived; --auto is ask-only.
  assert.match(serve, /fn pick_continue_session/);
  assert.match(docs, /run --attach/);
  assert.match(docs, /--continue/);
});

test("fork + variant over attach contract (round 375)", () => {
  // Server: fork endpoint is core's fork, mid-turn refusal;
  // turn body variant rides to the chat child's --variant.
  assert.match(serve, /\["api", "sessions", id, "fork"\]/);
  assert.match(serve, /state\.store\.fork\(id, title\.as_deref\(\), None\)/);
  assert.match(serve, /a turn is running in this session; fork after it finishes/);
  assert.match(serve, /parse_variant_flag/);
  assert.match(serve, /--variant=\{variant\}/);
  assert.match(serve, /body\["variant"\]/);
  // Attach + run --attach: --fork needs a session to branch.
  assert.match(serve, /--fork needs --session <id> or --continue/);
  assert.match(serve, /\[forked \{session_id\} -> \{fork_id\}\]/);
  assert.doesNotMatch(serve, /--fork is not supported over --attach/);
  assert.doesNotMatch(serve, /--variant is not supported over --attach/);
  // Help + completions carry both flags on both spellings.
  assert.match(cli, /--continue\] \[--fork\][\s\S]{0,80}?\[--model <provider\/model>\]/);
  assert.match(cli, /\[--file <path>\]\.\.\. \[--plan\]/);
  assert.match(completions, /flag\("--fork"\)/);
  assert.match(completions, /vflag\("--variant"\)/);
  // Web UI: Fork button + variant field, same near-black page.
  assert.match(serve, /id="forksession"/);
  assert.match(serve, /id="variant"/);
  assert.match(serve, /body\.variant/);
  assert.match(docs, /--fork/);
  assert.match(docs, /\/api\/sessions\/\{id\}\/fork/);
});

test("acp session/resume contract (round 383)", () => {
  // Advertised as sessionCapabilities.resume, handled on
  // the same attach path as load (trust rules shared), and
  // resume reads no history so nothing can replay.
  assert.match(serve, /"sessionCapabilities": \{\s+"close": \{\},\s+"fork": \{\},\s+"list": \{\},\s+"resume": \{\},/);
  assert.match(serve, /"session\/load" \| "session\/resume"/);
  assert.match(serve, /fn acp_attach_stored/);
  assert.match(serve, /resume must not replay/);
  assert.match(cli, /session\/resume \(reattach/);
  assert.match(docs, /session\/resume/);
  assert.match(docs, /sessionCapabilities\.resume/);
  assert.doesNotMatch(docs, /`session\/resume`, audio/);
});

test("acp session/list contract (round 384)", () => {
  // Advertised as sessionCapabilities.list, discovery
  // only: loadable set (top-level, non-archived, stored
  // folder present), metadata only, strict params, and
  // the unadvertised archived filter refuses by name.
  assert.match(serve, /"session\/list" => \{/);
  assert.match(serve, /fn acp_list_sessions/);
  assert.match(serve, /fn acp_list_page/);
  assert.match(serve, /ACP_LIST_PAGE_SIZE: usize = 100/);
  assert.match(serve, /unknown session\/list field/);
  assert.match(serve, /invalid session\/list cursor/);
  assert.match(cli, /session\/list \(discover/);
  assert.match(docs, /session\/list/);
  assert.match(docs, /sessionCapabilities\.list/);
  // Delete stays unadvertised and unhandled: no
  // capability, no dispatch arm dressed up as support
  // (close landed round 385, fork round 386, below).
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("acp session/close contract (round 385)", () => {
  // Advertised as sessionCapabilities.close, detach-only:
  // the saved session is kept (not delete, not archive),
  // strict params refuse by name, closing the running
  // session mid-prompt cancels its turn, and an
  // unattached/unknown close still succeeds.
  assert.match(serve, /"session\/close" => \{/);
  assert.match(serve, /fn acp_parse_close_params/);
  assert.match(serve, /unknown session\/close field/);
  assert.match(serve, /session\/close needs a sessionId/);
  assert.match(serve, /pending_closes/);
  assert.match(serve, /close is not delete/);
  assert.match(cli, /session\/close \(detach,/);
  assert.match(docs, /session\/close/);
  assert.match(docs, /sessionCapabilities\.close/);
  // Delete remains the unadvertised remainder (fork
  // landed round 386, below).
  assert.match(docs, /`session\/delete` is not\n  advertised/);
});

test("acp session/fork contract (round 386)", () => {
  // Advertised as sessionCapabilities.fork, handled on
  // the shared stored-session validation (trust rules
  // shared with load/resume), core's fork copies the
  // transcript, the branch attaches immediately with no
  // replay, and delete stays unadvertised.
  assert.match(serve, /"session\/fork" => \{/);
  assert.match(serve, /fn acp_fork_stored/);
  assert.match(serve, /fn acp_stored_session/);
  assert.match(serve, /state\.store\.fork\(&source\.id, None, None\)/);
  assert.match(serve, /unknown session\/fork field|cursorId/);
  assert.match(cli, /session\/fork \(branch a/);
  assert.match(docs, /session\/fork/);
  assert.match(docs, /sessionCapabilities\.fork/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
});

test("web diff review contract (round 387)", () => {
  // Read-only diff for the open session: authenticated
  // endpoint, folder from the stored session (no query/path
  // widening), hardened git like core's git_diff tool,
  // untracked contents never shown, text-only rendering.
  // ACP delete stays unadvertised: its documented shape has
  // no confirmation field and every other delete here is
  // confirm-gated.
  assert.match(serve, /\["api", "sessions", id, "diff"\]/);
  assert.match(serve, /fn session_diff_json/);
  assert.match(serve, /fn run_git_readonly/);
  assert.match(serve, /--no-ext-diff/);
  assert.match(serve, /--no-textconv/);
  assert.match(serve, /core\.fsmonitor=false/);
  assert.match(serve, /GIT_OPTIONAL_LOCKS/);
  assert.match(serve, /diff takes no query parameters/);
  assert.match(serve, /untracked files are listed in status/);
  assert.match(serve, /id="diffsession"/);
  assert.match(serve, /id="diffpanel"/);
  assert.match(serve, /Diff \(read-only\)/);
  assert.match(serve, /span\.textContent = line/);
  assert.doesNotMatch(serve, /diffbody.*innerHTML/);
  assert.match(cli, /read-only Diff review/);
  assert.match(docs, /\/api\/sessions\/\{id\}\/diff/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web settings read-only contract (round 388)", () => {
  // Allowlisted summary only: the payload builder never
  // serializes AppConfig/provider/MCP entries, so keys,
  // URLs, commands and headers cannot leak; GET-only (no
  // edit route), no query selector, text-only rendering.
  // A web terminal stays unadded (a shell is not
  // read-only) and ACP delete stays unadvertised.
  assert.match(serve, /\["api", "settings"\]/);
  assert.match(serve, /fn settings_json/);
  assert.match(serve, /fn safe_settings_label/);
  assert.match(serve, /settings takes no query parameters/);
  assert.match(serve, /"settings_read_only": true/);
  assert.match(serve, /"terminal": false/);
  assert.match(serve, /id="settingsbutton"/);
  assert.match(serve, /id="settingspanel"/);
  assert.match(serve, /Settings \(read-only\)/);
  assert.match(serve, /dd\.textContent/);
  assert.doesNotMatch(serve, /settingsbody.*innerHTML/);
  assert.match(cli, /read-only Settings view/);
  assert.match(docs, /\/api\/settings/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("acp additionalDirectories trust-safe contract (round 390)", () => {
  // Inside-folder roots only, on new/load/resume/fork via
  // one validator: canonical containment (symlink escapes
  // refuse), cap, values un-echoed, strict session/new,
  // systemPrompt still unknown, delete unadvertised.
  assert.match(serve, /fn acp_validate_additional_directories/);
  assert.match(serve, /MAX_ACP_ADDITIONAL_DIRS: usize = 16/);
  assert.match(serve, /canonical\.starts_with\(&root\)/);
  assert.match(serve, /outside the \\\n\s+session folder; additionalDirectories cannot widen access/);
  assert.match(serve, /fn acp_parse_new_params/);
  assert.match(serve, /unknown session\/new field/);
  assert.match(cli, /additionalDirectories/);
  assert.match(docs, /additionalDirectories/);
  assert.match(docs, /round 390/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web session search read-only contract (round 393)", () => {
  // Core full-text search for the token holder only:
  // query in the JSON body (never the URL, never echoed),
  // no query parameters, strict fields/limit, system
  // messages excluded by core, archived/child hits
  // labelled, explicit ask only (never per keystroke),
  // text-only rendering, child hit opens its parent.
  // Web terminal / ACP delete / systemPrompt / cursor /
  // audio / client fs-terminal stay unadded.
  assert.match(serve, /\["api", "sessions", "search"\]/);
  assert.match(serve, /fn search_json/);
  assert.match(serve, /fn clean_search_text/);
  assert.match(serve, /MAX_SEARCH_LIMIT: usize = 50/);
  assert.match(serve, /search takes no query parameters/);
  assert.match(serve, /send the query in the JSON body/);
  assert.match(serve, /"search_read_only": true/);
  assert.match(serve, /id="sessionsearch"/);
  assert.match(serve, /id="searchresults"/);
  assert.match(serve, /opens parent/);
  assert.doesNotMatch(serve, /\$\("searchresults"\)\.innerHTML/);
  assert.doesNotMatch(serve, /sessionsearch.*addEventListener\("input"/);
  assert.match(cli, /sessions, search, chat, Fork/);
  assert.match(docs, /\/api\/sessions\/search/);
  assert.match(docs, /round 393/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web task list read-only contract (round 394)", () => {
  // Stored checklist for the open session, token holder
  // only: no query selector, GET-only (no edit route —
  // the list changes through todo_write in a turn),
  // unknown session 404s instead of an empty list,
  // items cleaned/capped, text-only rendering, panel
  // hidden on session switch and refreshed after a turn
  // if left open. Web terminal / ACP delete /
  // systemPrompt stay unadded; share not expanded.
  assert.match(serve, /\["api", "sessions", id, "todos"\]/);
  assert.match(serve, /fn todos_json/);
  assert.match(serve, /todos takes no query parameters/);
  assert.match(serve, /"todos_read_only": true/);
  assert.match(serve, /id="todosession"/);
  assert.match(serve, /id="todopanel"/);
  assert.match(serve, /Tasks \(read-only\)/);
  assert.match(serve, /content\.textContent = item\.content/);
  assert.doesNotMatch(serve, /todobody.*innerHTML/);
  assert.match(cli, /read-only Tasks list/);
  assert.match(docs, /\/api\/sessions\/\{id\}\/todos/);
  assert.match(docs, /round 394/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web session usage read-only contract (round 395)", () => {
  // Provider-reported tokens for the open session,
  // token holder only: no query selector, GET-only
  // (no edit/reset route — recorded usage is
  // accounting history), unknown session 404s instead
  // of zero totals, labels cleaned/capped, unknown
  // pricing named, text-only rendering, panel hidden
  // on session switch and refreshed after a turn if
  // left open. Web terminal / ACP delete /
  // systemPrompt stay unadded; share not expanded.
  assert.match(serve, /\["api", "sessions", id, "usage"\]/);
  assert.match(serve, /fn usage_json/);
  assert.match(serve, /usage takes no query parameters/);
  assert.match(serve, /"usage_read_only": true/);
  assert.match(serve, /id="usagesession"/);
  assert.match(serve, /id="usagepanel"/);
  assert.match(serve, /Usage \(read-only\)/);
  assert.match(serve, /row\.textContent = text/);
  assert.doesNotMatch(serve, /usagebody.*innerHTML/);
  assert.match(cli, /read-only Usage view/);
  assert.match(docs, /\/api\/sessions\/\{id\}\/usage/);
  assert.match(docs, /round 395/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web session memory read-only contract (round 408)", () => {
  // Memory files a turn would load, token holder only:
  // metadata only (content/full paths/error text never
  // selected), no query selector (no ?show=/?search=
  // body read, no ?add= note plant), GET-only (no
  // show/search/add/delete route — adding stays the
  // gated remember tool / boc memory add), unknown
  // session 404s instead of an empty list, text-only
  // rendering, panel hidden on session switch and
  // refreshed after a turn if left open. Web terminal /
  // ACP delete / systemPrompt stay unadded; share not
  // expanded.
  assert.match(serve, /\["api", "sessions", id, "memory"\]/);
  assert.match(serve, /fn session_memory_json/);
  assert.match(serve, /load_memory\(Some\(&folder\), &state\.cfg_dir\)/);
  assert.match(serve, /memory takes no query parameters/);
  assert.match(serve, /"memory_read_only": true/);
  assert.match(serve, /id="memorysession"/);
  assert.match(serve, /id="memorypanel"/);
  assert.match(serve, /Memory \(read-only\)/);
  assert.match(serve, /name\.textContent = file\.name/);
  assert.doesNotMatch(serve, /memorybody.*innerHTML/);
  assert.match(cli, /read-only Memory list/);
  assert.match(docs, /\/api\/sessions\/\{id\}\/memory/);
  assert.match(docs, /round 408/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web session worktree read-only contract (round 409)", () => {
  // Git worktrees of the session repo, token holder
  // only: metadata only (full paths/lock-reason text/
  // dirty file names never selected), no query
  // selector (no ?create=/?remove=/?prune= mutation),
  // GET-only (no create/remove/prune route — those
  // stay boc worktrees / desktop), unknown session
  // 404s instead of an empty list, a non-repo folder
  // answers honestly, text-only rendering, panel
  // hidden on session switch and refreshed after a
  // turn if left open. Web terminal / ACP delete /
  // systemPrompt stay unadded; share not expanded.
  assert.match(serve, /\["api", "sessions", id, "worktrees"\]/);
  assert.match(serve, /fn session_worktrees_json/);
  assert.match(serve, /parse_worktree_porcelain/);
  assert.match(serve, /worktrees takes no query parameters/);
  assert.match(serve, /"worktrees_read_only": true/);
  assert.match(serve, /id="worktreessession"/);
  assert.match(serve, /id="worktreespanel"/);
  assert.match(serve, /Worktrees \(read-only\)/);
  assert.match(serve, /name\.textContent = tree\.name/);
  assert.doesNotMatch(serve, /worktreesbody.*innerHTML/);
  assert.match(cli, /read-only Worktrees list/);
  assert.match(docs, /\/api\/sessions\/\{id\}\/worktrees/);
  assert.match(docs, /round 409/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web session provider read-only contract (round 410)", () => {
  // Providers/models a turn would resolve, token holder
  // only: metadata only (base URLs/keys/header names and
  // values/body fields never selected, key values never
  // read), no query selector (no ?set=/?enable=/?key=
  // mutation), GET-only (no set/enable/disable/key route
  // — those stay boc config / desktop), unknown session
  // 404s instead of an empty list, text-only rendering,
  // panel hidden on session switch and refreshed after a
  // turn if left open. Web terminal / ACP delete /
  // systemPrompt stay unadded; share not expanded.
  assert.match(serve, /\["api", "sessions", id, "providers"\]/);
  assert.match(serve, /fn session_providers_json/);
  assert.match(serve, /discover_merged_config\(Some\(&folder\), &config\)/);
  assert.match(serve, /providers takes no query parameters/);
  assert.match(serve, /"providers_read_only": true/);
  assert.match(serve, /id="providerssession"/);
  assert.match(serve, /id="providerspanel"/);
  assert.match(serve, /Providers \(read-only\)/);
  assert.match(serve, /name\.textContent = provider\.name/);
  assert.doesNotMatch(serve, /providersbody.*innerHTML/);
  assert.match(cli, /read-only Providers list/);
  assert.match(docs, /\/api\/sessions\/\{id\}\/providers/);
  assert.match(docs, /round 410/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web session variant read-only contract (round 411)", () => {
  // Declared variants a turn could name, token holder
  // only: metadata only (option values/stop text/header
  // and body names and values never selected, junk names
  // dropped un-echoed), Experiential Labs reasoning
  // low/high/max only, no query selector (no
  // ?apply=/?set=/?edit= mutation), GET-only (no
  // apply/set/edit route — typing stays the composer,
  // declaring stays config), unknown session 404s
  // instead of an empty list, text-only rendering,
  // panel hidden on session switch and refreshed after
  // a turn if left open. Web terminal / ACP delete /
  // systemPrompt stay unadded; share not expanded.
  assert.match(serve, /\["api", "sessions", id, "variants"\]/);
  assert.match(serve, /fn session_variants_json/);
  assert.match(serve, /variants takes no query parameters/);
  assert.match(serve, /"variants_read_only": true/);
  assert.match(serve, /EXPERIENTIAL_LABS_REASONING_EFFORTS/);
  assert.match(serve, /id="variantssession"/);
  assert.match(serve, /id="variantspanel"/);
  assert.match(serve, /Variants \(read-only\)/);
  assert.match(serve, /name\.textContent = variant\.reference/);
  assert.doesNotMatch(serve, /variantsbody.*innerHTML/);
  assert.match(cli, /read-only Variants list/);
  assert.match(docs, /\/api\/sessions\/\{id\}\/variants/);
  assert.match(docs, /round 411/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web session config read-only contract (round 412)", () => {
  // Effective merged-config sections a turn would run
  // under, token holder only: safe scalars, counts, mode
  // names and layer kinds only (shell command, watcher
  // patterns, worktree directory, policy resources,
  // source paths/env names and warning text never
  // selected), no query selector (no ?set=/?edit=/?apply=
  // mutation), GET-only (no set/edit/apply route — those
  // stay boc config / desktop), unknown session 404s
  // instead of an empty summary, text-only rendering,
  // panel hidden on session switch and refreshed after a
  // turn if left open. Web terminal / ACP delete /
  // systemPrompt stay unadded; share not expanded (the
  // share section only reports the effective mode).
  assert.match(serve, /\["api", "sessions", id, "config"\]/);
  assert.match(serve, /fn session_config_json/);
  assert.match(serve, /fn safe_config_source/);
  assert.match(serve, /config takes no query parameters/);
  assert.match(serve, /"config_read_only": true/);
  assert.match(serve, /id="configsession"/);
  assert.match(serve, /id="configpanel"/);
  assert.match(serve, /Config \(read-only\)/);
  assert.match(serve, /name\.textContent = section\.label/);
  assert.doesNotMatch(serve, /configbody.*innerHTML/);
  assert.match(cli, /read-only Config summary/);
  assert.match(docs, /\/api\/sessions\/\{id\}\/config/);
  assert.match(docs, /round 412/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web library stats read-only contract (round 413)", () => {
  // Library-wide recorded usage/tool aggregates in four
  // fixed UTC slices, token holder only: totals/by-model/
  // by-kind/by-tool with unknown pricing named, labels
  // cleaned/capped, attribution ids/project paths never
  // selected, no query selector (no ?days=/?year=/
  // ?project= widening, no client path accepted),
  // GET-only (no edit/reset/export route — arbitrary
  // windows stay boc stats / desktop), text-only
  // rendering, library-wide panel refreshed after a turn
  // if left open. Web terminal / ACP delete /
  // systemPrompt stay unadded; share not expanded.
  assert.match(serve, /\["api", "stats"\]/);
  assert.match(serve, /fn stats_json/);
  assert.match(serve, /stats takes no query parameters/);
  assert.match(serve, /"stats_read_only": true/);
  assert.match(serve, /usage_stats_window\(now_ms, \*days, None\)/);
  assert.match(serve, /id="statsbutton"/);
  assert.match(serve, /id="statspanel"/);
  assert.match(serve, /Stats \(read-only\)/);
  assert.match(serve, /row\.textContent = text/);
  assert.doesNotMatch(serve, /statsbody.*innerHTML/);
  assert.match(cli, /read-only Stats view/);
  assert.match(docs, /\/api\/stats/);
  assert.match(docs, /round 413/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web/attach image attachments contract (round 414)", () => {
  // The composer capability desktop/chat/ACP already
  // had: pick/paste/drop in the page, --image on both
  // attach spellings, strict server parse (client name
  // never kept/echoed), core validation, private
  // staging to the chat child, auth+route-scoped body
  // cap. Web terminal / ACP delete / systemPrompt stay
  // unadded; share not expanded.
  assert.match(serve, /fn parse_turn_images/);
  assert.match(serve, /web-image-\{n\}/);
  assert.match(serve, /"image_attachments": true/);
  assert.match(serve, /fn body_cap/);
  assert.match(serve, /MAX_TURN_BODY_BYTES/);
  assert.match(serve, /id="attachimage"/);
  assert.match(serve, /id="imagechips"/);
  assert.match(serve, /stageImageFiles/);
  assert.match(serve, /body\.images/);
  assert.match(serve, /fn load_attach_images/);
  assert.match(cli, /--image attaches/);
  assert.match(completions, /vflag\("--image"\)/);
  assert.match(docs, /round 414/);
  assert.match(docs, /--image <path>/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});

test("web/attach text-file attachments contract (round 418)", () => {
  // The composer capability boc chat --file already
  // had: pick/drop text files in the page, --file/-f
  // on both attach spellings, strict server parse
  // (bare name only, content never echoed), core
  // caps, private manifest staging to the chat child
  // by bridge env. Web terminal / ACP delete /
  // systemPrompt stay unadded; share not expanded.
  assert.match(serve, /fn parse_turn_files/);
  assert.match(serve, /fn stage_text_files/);
  assert.match(serve, /BOC_SERVE_ATTACHED_FILES/);
  assert.match(serve, /"text_file_attachments": true/);
  assert.match(serve, /stageTextFile/);
  assert.match(serve, /body\.files/);
  assert.match(serve, /fn load_attach_files/);
  assert.doesNotMatch(serve, /--file is not supported over --attach/);
  assert.match(cli, /fn bridge_attached_files/);
  assert.match(cli, /text-file attachments/);
  assert.match(completions, /vflag\("--file"\)/);
  assert.match(docs, /round 418/);
  assert.match(docs, /--file <path>/);
  assert.doesNotMatch(serve, /"delete": \{\},/);
  assert.doesNotMatch(serve, /"session\/delete" =>/);
});
