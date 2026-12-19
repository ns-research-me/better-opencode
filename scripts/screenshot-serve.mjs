#!/usr/bin/env node
/* Regenerate docs/screenshots/serve.png from the REAL
 * `boc serve` web UI (round 373) against a throwaway fixture
 * (XDG_CONFIG_HOME + a local mock OpenAI-compatible endpoint;
 * the developer's real config/keyring are never used, and the
 * server binds loopback on an ephemeral port only).
 *
 * Assertions run before anything renders: non-loopback bind
 * refuses by name; the API 401s without the token and with a
 * wrong one; a foreign Host (DNS rebinding) 403s; a turn
 * streams over SSE, its permission ask is answered through
 * the answer endpoint, and the reply lands; `boc attach`
 * runs a turn against the same server; round 374
 * `boc run --attach <url> --continue --auto --format json`
 * resumes that same session and streams JSONL, a missing
 * `--file` over attach refuses by name before contact
 * (round 418 makes a real one attach), and plain `boc run echo
 * --attach` stays the shell runner; round 375
 * `boc run --attach <url> --continue --fork --variant high`
 * branches that session on the server and turns in the
 * fork, `--fork` alone and a malformed `--variant` refuse
 * by name before contact; `boc acp` answers
 * initialize/session/new/session/prompt over stdio, and
 * round 376 a fresh `boc acp` process `session/load`s that
 * stored session (history replayed as session/update
 * chunks, loadSession advertised) and prompts in it again;
 * round 377 an ACP image prompt block reaches the mock
 * provider as a real image_url part (image capability
 * advertised) and replays as an image block on load;
 * round 379 an ACP embedded text resource inlines under
 * its provenance header to the mock provider
 * (embeddedContext advertised) and a binary blob
 * resource refuses undecoded; round 383 a third fresh
 * `boc acp` process `session/resume`s that stored
 * session (sessionCapabilities.resume advertised) with
 * no history replayed, then prompts in it; round 384 a
 * fourth fresh `boc acp` process `session/list`s
 * (sessionCapabilities.list advertised) and discovers
 * that stored session by cwd filter with metadata only,
 * while the unadvertised archived filter, a relative
 * cwd and a forged cursor refuse by name; round 385
 * that same fourth process resumes the stored session,
 * `session/close`s it (sessionCapabilities.close
 * advertised), a prompt after close refuses as unknown,
 * `session/list` still discovers the kept saved
 * session, an unknown-session close still succeeds,
 * and a strict unknown close field refuses by name;
 * round 386 that same process `session/fork`s the
 * stored session (sessionCapabilities.fork advertised)
 * into a new attached branch with no history replayed,
 * prompts in the branch, and a strict cursorId fork
 * refuses by name; round 387 the fixture project becomes
 * a git repo with unstaged/staged/untracked changes and
 * `GET /api/sessions/{id}/diff` returns the read-only
 * review (untracked contents never shown, a `?path=`
 * widening refuses, wrong method 405s, no token 401s),
 * with the Diff button in the served page; round 388
 * `GET /api/settings` returns the read-only allowlisted
 * summary (configured default/provider id present, the
 * fixture key absent, ?section= refusal, 405/401, Settings
 * button and panel in the page); round 390 ACP
 * additionalDirectories inside the session folder is
 * accepted on session/new + session/resume, an outside
 * root refuses un-echoed and creates nothing, and
 * session/new systemPrompt refuses by name (strict
 * params); round 393 read-only session search finds the
 * fixture transcript by body term, refuses a query in
 * the URL / unknown field / bad limit, 405s on GET,
 * 401s without the token, and the page carries the
 * search box (explicit ask only); round 394 the
 * read-only task list answers for a session (honest
 * empty here — the mock never writes todos — with the
 * populated/counts/caps shape Rust-tested), refuses a
 * ?status= selector, 405s on edit methods, 404s an
 * unknown session, 401s without the token, and the
 * page carries the Tasks button and panel; round 395
 * the read-only session usage answers for the fixture
 * session (the mock reports 11/5/16 tokens per call, so
 * totals are populated and consistent), refuses a
 * ?model= selector, 405s on edit/reset methods, 404s
 * an unknown session, 401s without the token, and the
 * page carries the Usage button and panel; round 396
 * the read-only child-session list answers for a
 * dedicated session whose @explore mention stored a
 * real subagent child (metadata only, project path and
 * transcript bodies withheld, parent deleted again so
 * the sidebar is unchanged), refuses a ?agent=
 * selector, 405s on edit methods, 404s an unknown
 * session, 401s without the token, and the page
 * carries the Children button and panel; round 397
 * the read-only stored session summary answers for the
 * fixture session (honest empty here — nothing was
 * summarized, and showing one contacts no model; the
 * populated/stale/caps shape is Rust-tested), refuses
 * a ?generate= selector, 405s on generate/edit/delete
 * methods, 404s an unknown session, 401s without the
 * token, and the page carries the Summary button and
 * panel; round 398 the read-only custom-command list
 * answers for the fixture session (a project
 * /review command listed as metadata only, body and
 * source path withheld), refuses a ?path= selector,
 * 405s on create/edit/delete/expand methods, 404s an
 * unknown session, 401s without the token, and the
 * page carries the Commands button and panel; round
 * 399 the read-only custom-tool list answers for the
 * fixture session (a project greet tool listed as
 * metadata only and disabled without the opt-in,
 * command/env/cwd/source path withheld), refuses a
 * ?enable= selector, 405s on run/enable/delete
 * methods, 404s an unknown session, 401s without the
 * token, and the page carries the Tools button and
 * panel; round 400 the read-only skill list answers
 * for the fixture session (a project release skill
 * listed as metadata only, body/resource/allowed-tools
 * markers withheld), refuses a ?load= selector, 405s
 * on load/delete methods, 404s an unknown session,
 * 401s without the token, and the page carries the
 * Skills button and panel; round 401 the
 * session-scoped agent list answers for the
 * fixture session (a project reviewer listed as
 * metadata only, prompt/permission/path markers
 * withheld, subagent-only agents flagged not
 * primary-usable, default named), refuses a
 * ?prompt= selector, 405s on create/delete
 * methods, 404s an unknown session, 401s
 * without the token, and the page carries the
 * Agents button and panel; round 402 the
 * read-only session MCP list answers for the
 * fixture session (disabled fixture servers listed
 * as metadata only, URL/command/env/header markers
 * withheld, a policy-denied server counted never
 * named), refuses a ?connect= selector, 405s on
 * connect/delete methods, 404s an unknown session,
 * 401s without the token, and the page carries the
 * MCP button and panel; round 403 the
 * read-only session LSP list answers for the
 * fixture session (disabled rust, a configured
 * typescript command and custom/incomplete
 * servers listed as metadata only, command/env/
 * initialization markers withheld, detected
 * flags from the fixture files), refuses a
 * ?run= selector, 405s on run/delete methods,
 * 404s an unknown session, 401s without the
 * token, and the page carries the LSP button
 * and panel; round 404 the read-only session
 * formatter list answers for the fixture session
 * (formatting on by user config, a disabled
 * rustfmt, a configured prettier command and
 * custom/incomplete entries listed as metadata
 * only, program/args/env markers withheld),
 * refuses a ?run= selector, 405s on run/delete
 * methods, 404s an unknown session, 401s
 * without the token, and the page carries the
 * Formatters button and panel; round 405 the
 * read-only session hook list answers for the
 * fixture session (project hooks listed as
 * metadata only and disabled behind the opt-in,
 * command/path/error markers withheld, an
 * unsupported entry counted), refuses a ?run=
 * selector, 405s on run/enable/delete methods,
 * 404s an unknown session, 401s without the
 * token, and the page carries the Hooks button
 * and panel; round 406 the read-only session
 * instruction list answers for the fixture
 * session (user/project/configured files listed
 * as metadata only, body/path/entry/error
 * markers withheld, a missing configured entry
 * counted), refuses a ?show= selector, 405s on
 * show/edit/delete methods, 404s an unknown
 * session, 401s without the token, and the
 * page carries the Instructions button and
 * panel; round 407 the read-only session
 * permission list answers for the fixture
 * session (persisted rules, a user config
 * permission layer and the policy statement
 * listed as metadata only, pattern/resource/
 * path markers withheld), refuses a ?check=
 * selector, 405s on check/allow/delete
 * methods, 404s an unknown session, 401s
 * without the token, and the page carries
 * the Permissions button and panel; round 408 the
 * read-only session memory list answers for the
 * fixture session (user/project root and topic
 * files listed as metadata only, body/path/error
 * markers withheld, a binary topic file counted,
 * remember targets flagged), refuses ?show=/
 * ?search=/?add= selectors, 405s on show/add/
 * delete methods, 404s an unknown session, 401s
 * without the token, and the page carries the
 * Memory button and panel; round 409 the
 * read-only session worktree list answers
 * for the fixture session (main + a locked
 * managed linked worktree listed as
 * metadata only, path/lock-reason/dirty-
 * name markers withheld, dirty counted),
 * refuses ?create=/?remove=/?prune=
 * selectors, 405s on create/remove/delete
 * methods, 404s an unknown session, 401s
 * without the token, and the page carries
 * the Worktrees button and panel; round 410 the
 * read-only session provider list answers for
 * the fixture session (configured acme +
 * presets listed as metadata only, base-URL/
 * header markers withheld, default/small
 * models flagged, a disabled provider named),
 * refuses ?set=/?enable=/?key= selectors, 405s
 * on set/delete methods, 404s an unknown
 * session, 401s without the token, and the
 * page carries the Providers button and panel;
 * round 411 the read-only session variant list
 * answers for the fixture session (a declared
 * acme deep variant listed as metadata only,
 * stop/header/body markers withheld, reasoning
 * names named with Experiential Labs low/high/
 * max only), refuses ?apply=/?set=/?edit=
 * selectors, 405s on apply/delete methods,
 * 404s an unknown session, 401s without the
 * token, and the page carries the Variants
 * button and panel; round 412 the read-only
 * session config summary answers for the
 * fixture session (effective sections as safe
 * scalars/counts/modes/layer kinds only,
 * shell/watcher/worktree/policy/warming
 * markers withheld), refuses
 * ?set=/?edit=/?apply= selectors, 405s on
 * set/delete methods, 404s an unknown
 * session, 401s without the token, and the
 * page carries the Config button and panel;
 * round 413 the read-only library stats answer
 * in four fixed UTC slices (fixture turns'
 * recorded usage aggregated, attribution ids
 * and project path withheld), refuse
 * ?days=/?year=/?project= selectors, 405 on
 * edit/reset methods, 401 without the token,
 * and the page carries the Stats button and
 * panel; round 414 image attachments: a
 * web turn body image and `boc attach --image`
 * both reach the mock provider as a real
 * image_url part, malformed images refuse 400
 * un-echoed, settings name the capability/caps,
 * and the page carries the Attach button/chips;
 * round 415 session organisation: rename/pin/
 * archive over HTTP with core invariants (pin
 * unarchives, archive clears pin, junk title
 * refuses un-echoed, 405/401), settings name the
 * capability, and the page carries the Rename/
 * Pin/Archive buttons; round 416 manual
 * compaction: preview is a dry run (honest skip
 * on a short fixture session — the populated
 * apply shape is Rust-tested), confirm on a skip
 * replaces nothing, junk keep refuses un-echoed,
 * query selector 400, wrong method 405, 401
 * without token, settings name the capability,
 * and the page carries the Compact button/row.
 * The
 * screenshot is the actual web UI page the server serves,
 * opened in headless Chromium with the token fragment.
 * Usage: node scripts/screenshot-serve.mjs */
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
const cargo = process.env.CARGO || join(homedir(), ".cargo", "bin", "cargo");
execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
  { cwd: root, stdio: "inherit" });

const fixture = mkdtempSync(join(tmpdir(), "boc-serve-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "notes.txt"), "hello from the fixture\n");
/* Round 403: fixture files the LSP list detects
 * (rust disabled in config, fixture-ls custom). */
writeFileSync(join(project, "main.rs"), "fn main() {}\n");
writeFileSync(join(project, "app.fixtureext"), "fixture\n");
/* Round 398: a project custom command for the read-only
 * Commands list; its body marker must never ride. */
mkdirSync(join(project, ".boc", "commands"), { recursive: true });
writeFileSync(join(project, ".boc", "commands", "review.md"),
  "---\ndescription: Review a file for bugs\n" +
  "argument-hint: \"[path]\"\nmode: plan\n---\n" +
  "FIXTURE-BODY-MARKER review $ARGUMENTS\n");
/* Round 399: a project custom tool for the read-only
 * Tools list; its command/env/cwd markers must never
 * ride, and it must list disabled (no opt-in here). */
mkdirSync(join(project, ".boc", "tools"), { recursive: true });
writeFileSync(join(project, ".boc", "tools", "greet.json"),
  JSON.stringify({
    description: "Greet someone by name",
    command: ["FIXTURE-COMMAND-MARKER", "--flag"],
    args: { name: { type: "string", required: true } },
    env: ["FIXTURE_ENV_MARKER"], cwd: "sub/dir",
  }) + "\n");

/* Round 400: a project skill for the read-only Skills
 * list; its body/resource/allowed-tools markers must
 * never ride. */
mkdirSync(join(project, ".boc", "skills", "release", "references"),
  { recursive: true });
writeFileSync(join(project, ".boc", "skills", "release", "SKILL.md"),
  "---\nname: release\n" +
  "description: Ship a release safely\nlicense: MIT\n" +
  "allowed-tools: FIXTURE-ALLOWED-TOOLS-MARKER\n---\n" +
  "FIXTURE-SKILL-BODY-MARKER steps\n");
writeFileSync(join(project, ".boc", "skills", "release",
  "references", "FIXTURE-RESOURCE-MARKER.md"), "checklist\n");

/* Round 401: a project agent for the session-scoped
 * Agents list; its prompt marker must never ride.
 * It is not the default, so fixture turns are
 * unaffected. */
mkdirSync(join(project, ".opencode", "agents"), { recursive: true });
writeFileSync(join(project, ".opencode", "agents", "reviewer.md"),
  "---\ndescription: Review a change carefully\n" +
  "mode: primary\nmodel: acme/acme-1\n" +
  "permission:\n  bash: deny\n---\n" +
  "FIXTURE-AGENT-PROMPT-MARKER review steps\n");

/* Round 405: project hooks for the read-only
 * Hooks list; disabled behind the opt-in (no
 * enable_project_hooks here), so no fixture turn
 * runs them, and their command markers must
 * never ride. The SessionStart entry is
 * unsupported and must count as a load error. */
writeFileSync(join(project, ".boc", "hooks.json"),
  JSON.stringify({ hooks: {
    PreToolUse: [{ matcher: "write_file|edit_file",
      hooks: [{ type: "command",
        command: "FIXTURE-HOOK-COMMAND-MARKER --flag", timeout: 7 }] }],
    Stop: [{ command: "FIXTURE-HOOK-STOP-MARKER" }],
    SessionStart: [{ command: "FIXTURE-HOOK-SESSIONSTART-MARKER" }],
  } }) + "\n");

/* Round 406: instruction files for the
 * read-only Instructions list; body markers
 * must never ride. The configured entry and
 * the missing entry ride in user config
 * below. */
writeFileSync(join(project, "AGENTS.md"),
  "FIXTURE-PROJECT-INSTRUCTION-MARKER rules\n");
mkdirSync(join(project, "docs"), { recursive: true });
writeFileSync(join(project, "docs", "extra-rules.md"),
  "FIXTURE-CONFIGURED-INSTRUCTION-MARKER rules\n");
writeFileSync(join(configDir, "AGENTS.md"),
  "FIXTURE-USER-INSTRUCTION-MARKER rules\n");

/* Round 407: persisted permission rules for
 * the read-only Permissions list; the pattern
 * marker must never ride. The patterned bash
 * deny never matches the fixture echo, so
 * turns still ask and are answered yes. */
writeFileSync(join(configDir, "permissions.json"),
  JSON.stringify({ rules: [
    { tool: "read", decision: "allow" },
    { tool: "bash", pattern: "FIXTURE-PATTERN-MARKER",
      decision: "deny" },
    { tool: "write", decision: "ask" },
  ] }) + "\n");

/* Round 408: memory files for the read-only
 * Memory list; body markers must never ride.
 * The binary topic file must count as a load
 * error. Fixture turns load these into the
 * system prompt exactly as a real turn would;
 * the mock ignores them. */
writeFileSync(join(configDir, "MEMORY.md"),
  "FIXTURE-USER-ROOT-MEMORY-MARKER note\n");
mkdirSync(join(configDir, "memory"), { recursive: true });
writeFileSync(join(configDir, "memory", "MEMORY.md"),
  "FIXTURE-USER-TOPIC-MEMORY-MARKER note\n");
writeFileSync(join(project, "MEMORY.md"),
  "FIXTURE-PROJECT-ROOT-MEMORY-MARKER note\n");
mkdirSync(join(project, ".boc", "memory"), { recursive: true });
writeFileSync(join(project, ".boc", "memory", "MEMORY.md"),
  "FIXTURE-PROJECT-TOPIC-MEMORY-MARKER note\n");
writeFileSync(join(project, ".boc", "memory",
  "FIXTURE-BINARY-MEMORY-MARKER.md"), "binary\0body\n");

/* Mock provider: first call asks to run bash, then replies. */
const requests = [];
const mock = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    const parsed = JSON.parse(body || "{}");
    requests.push(parsed);
    const wantsTool = !(parsed.messages || []).some((m) => m.role === "tool") &&
      (parsed.tools || []).some((tool) => tool.function?.name === "bash");
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    const usage = "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [], usage: { prompt_tokens: 11, completion_tokens: 5, total_tokens: 16 },
    }) + "\n\n";
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (wantsTool) {
      res.end(
        chunk({ role: "assistant", content: "" }, null) +
        chunk({ tool_calls: [{ index: 0, id: "call_bash", type: "function",
          function: { name: "bash", arguments: JSON.stringify({ command: "echo serve-ok" }) } }] }, null) +
        chunk({}, "tool_calls") + usage + "data: [DONE]\n\n");
    } else {
      res.end(
        chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: "Ran it through the local server: serve-ok. " }, null) +
        chunk({ content: "This turn streamed over SSE with its permission ask bridged." }, null) +
        chunk({}, "stop") + usage + "data: [DONE]\n\n");
    }
  });
});
await new Promise((resolve) => mock.listen(0, "127.0.0.1", resolve));
const mockPort = mock.address().port;
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  default_model: "acme/acme-1",
  /* Round 410: small model + a disabled
   * provider + a header marker for the
   * read-only Providers list; the header
   * name/value and base URL must never ride. */
  small_model:
    "experiential-labs/deepseek-v4.1-flash-1214-uncensored:free",
  disabled_providers: ["openrouter"],
  providers: [{
    id: "acme", name: "Acme (fixture)",
    base_url: `http://127.0.0.1:${mockPort}/v1`,
    api_key_env: "ACME_API_KEY", models: ["acme-1"],
    headers: { "X-Fixture-410": "FIXTURE-PROVIDER-HEADER-MARKER" },
    /* Round 411: a declared variant for the
     * read-only Variants list; its stop text and
     * header/body markers must never ride. */
    model_variants: { "acme-1": [{
      name: "deep",
      options: { temperature: 0.2, reasoning_effort: "high",
        stop_sequences: ["FIXTURE-VARIANT-STOP-MARKER"] },
      headers: { "X-Fixture-411": "FIXTURE-VARIANT-HEADER-MARKER" },
      body: { metadata: "FIXTURE-VARIANT-BODY-MARKER" },
    }] },
  }],
  /* Round 402: disabled MCP fixture servers for the
   * read-only MCP list; markers must never ride and
   * disabled means no fixture turn connects. */
  mcp: {
    "docs-fixture": {
      type: "remote", enabled: false,
      url: "https://example.invalid/FIXTURE-MCP-URL-MARKER",
      headers: { Authorization: "Bearer FIXTURE-MCP-HEADER-MARKER" },
    },
    "local-fixture": {
      type: "local", enabled: false,
      command: "FIXTURE-MCP-COMMAND-MARKER",
      args: ["FIXTURE-MCP-ARG-MARKER"],
      env: { FIXTURE_MCP_ENV_MARKER: "FIXTURE-MCP-ENV-VALUE" },
    },
    "denied-fixture": {
      type: "local", enabled: false,
      command: "FIXTURE-MCP-DENIED-MARKER",
    },
  },
  policies: [
    { action: "mcp.use", resource: "denied-fixture", effect: "deny" },
  ],
  /* Round 407: a user config permission layer
   * for the read-only Permissions list. */
  permission: { edit: "deny" },
  /* Round 412: effective-config fixture for
   * the read-only Config summary; markers
   * must never ride and nothing here runs. */
  compaction: { auto: true, prune: false,
    reserved: 20000, keep: { tokens: 15000 },
    tail_turns: 3 },
  snapshots: false,
  tool_output: { max_lines: 111, max_bytes: 22222 },
  shell: "bash",
  tools: { search: false },
  watcher: { ignore: ["FIXTURE-CONFIG-WATCHER-MARKER/**"] },
  update: "disable",
  share: "manual",
  mcp_timeout: { startup: 1000 },
  subagent_depth: 2,
  attachment: { image: { auto_resize: false,
    max_width: 1600, max_height: 1200 } },
  websearch: { provider: "exa" },
  worktree: { directory: "/fixture/FIXTURE-CONFIG-WORKTREE-MARKER" },
  warming: { prompt: "FIXTURE-CONFIG-WARMING-MARKER",
    interval: "4m" },
  /* Round 403: LSP fixture config for the
   * read-only LSP list; markers must never ride
   * and no fixture turn runs a server. */
  lsp: {
    rust: { disabled: true },
    typescript: {
      command: ["FIXTURE-LSP-COMMAND-MARKER", "FIXTURE-LSP-ARG-MARKER"],
      env: { FIXTURE_LSP_ENV_MARKER: "FIXTURE-LSP-ENV-VALUE" },
      initialization: { secret: "FIXTURE-LSP-INIT-MARKER" },
    },
    "fixture-ls": {
      command: ["FIXTURE-LS-COMMAND-MARKER"],
      extensions: ["fixtureext"],
    },
    "broken-ls": { extensions: ["brokenext"] },
  },
  /* Round 404: formatter fixture config for the
   * read-only formatter list; markers must never
   * ride and no fixture turn writes a file, so
   * nothing formats. */
  /* Round 406: configured instructions for
   * the read-only Instructions list; the
   * missing entry must count as a load error
   * and its name must never ride. */
  instructions: ["docs/extra-rules.md",
    "docs/FIXTURE-MISSING-ENTRY-MARKER.md"],
  formatter: {
    rustfmt: { disabled: true },
    prettier: {
      command: ["FIXTURE-FMT-COMMAND-MARKER", "FIXTURE-FMT-ARG-MARKER", "$FILE"],
      environment: { FIXTURE_FMT_ENV_MARKER: "FIXTURE-FMT-ENV-VALUE" },
    },
    "fixture-fmt": {
      command: ["FIXTURE-CUSTOM-FMT-MARKER", "$FILE"],
      extensions: [".fixturefmt"],
      environment: { FIXTURE_FMT_ENV_MARKER: "FIXTURE-FMT-ENV-VALUE" },
    },
    "broken-fmt": { extensions: [".brokenfmt"] },
  },
}, null, 2) + "\n");

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "fixture-key",
};
delete env.BOC_SERVE_TOKEN; delete env.BOC_SERVE_BRIDGE; delete env.BOC_TUI_BRIDGE;
delete env.OPENCODE_CONFIG; delete env.OPENCODE_CONFIG_DIR;
delete env.BOC_ENABLE_PROJECT_HOOKS; delete env.BOC_ENABLE_PROJECT_TOOLS;

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };

/* Non-loopback bind refuses before anything listens. */
const refused = spawnSync(boc, ["serve", "--host", "0.0.0.0", "--port", "0"],
  { encoding: "utf8", env, cwd: project, timeout: 15000 });
expect(refused.status !== 0, "non-loopback serve exits non-zero");
expect((refused.stderr || "").includes("--allow-non-loopback"),
  "refusal names the explicit flag");

/* Start the real server on an ephemeral loopback port. */
const server = spawn(boc, ["serve", "--port", "0"],
  { env, cwd: project, stdio: ["ignore", "pipe", "pipe"] });
let serverOut = "";
const started = await new Promise((resolve, reject) => {
  const timer = setTimeout(() => reject(new Error("serve did not start: " + serverOut)), 20000);
  server.stdout.on("data", (data) => {
    serverOut += data;
    const url = serverOut.match(/listening on (http:\/\/127\.0\.0\.1:\d+)/);
    const token = serverOut.match(/auth token \(shown once\): ([0-9a-f]+)/);
    if (url && token) { clearTimeout(timer); resolve({ url: url[1], token: token[1] }); }
  });
  server.stderr.on("data", (data) => { serverOut += data; });
  server.on("exit", (code) => reject(new Error(`serve exited ${code}: ${serverOut}`)));
});
const { url, token } = started;
expect(token.length === 64, "generated token is 32 bytes hex");

const api = async (path, opts = {}) => {
  const res = await fetch(url + path, {
    ...opts,
    headers: { "Content-Type": "application/json",
               ...(opts.token === null ? {} :
                 { Authorization: "Bearer " + (opts.token ?? token) }),
               ...(opts.headers || {}) },
  });
  return res;
};

expect((await api("/api/health", { token: null })).status === 401,
  "no token -> 401");
expect((await api("/api/health", { token: "wrong-token-0123456789" })).status === 401,
  "wrong token -> 401");
expect((await api("/api/health")).status === 200, "token -> 200");
const status = await (await api("/api/status")).json();
expect(status.loopback === true, "status reports loopback");
const models = await (await api("/api/models")).json();
expect(JSON.stringify(models).includes("acme"), "models list the fixture provider");
expect(!JSON.stringify(models).includes("fixture-key"), "models never leak a key");

/* Create a session and stream a turn; answer its permission. */
const created = await (await api("/api/sessions", {
  method: "POST", body: JSON.stringify({ title: "Serve fixture session" }),
})).json();
const sessionId = created.session.id;
expect(Boolean(sessionId), "session created");

const turnRes = await api(`/api/sessions/${sessionId}/messages`, {
  method: "POST", body: JSON.stringify({ prompt: "run echo serve-ok" }),
});
expect(turnRes.status === 200, "turn streams");
expect((turnRes.headers.get("content-type") || "").includes("text/event-stream"),
  "turn is SSE");
let streamed = "";
let answered = false;
const reader = turnRes.body.getReader();
const decoder = new TextDecoder();
for (;;) {
  const { done, value } = await reader.read();
  if (done) break;
  streamed += decoder.decode(value, { stream: true });
  if (!answered && streamed.includes("permission_request")) {
    const turnId = streamed.match(/"turn_id":"([^"]+)"/)?.[1];
    expect(Boolean(turnId), "turn_started carries turn_id");
    const answer = await api(`/api/turns/${turnId}/answer`, {
      method: "POST", body: JSON.stringify({ answer: "y" }),
    });
    expect(answer.status === 200, "permission answer accepted");
    answered = true;
  }
}
expect(streamed.includes("permission_request"), "permission ask bridged over SSE");
expect(streamed.includes("serve-ok"), "reply streamed");
expect(streamed.includes("turn_finished"), "turn finished event");

/* Attach client against the same server (permission auto-yes).
 * Async spawn: the mock provider lives in this process, so a
 * blocking spawnSync would starve it and hang the turn. */
const attached = await new Promise((resolve) => {
  const child = spawn(boc,
    ["attach", "--url", url, "--yes", "run echo serve-ok again"],
    { env: { ...env, BOC_SERVE_TOKEN: token }, cwd: project });
  let stdout = "", stderr = "";
  child.stdout.on("data", (d) => { stdout += d; });
  child.stderr.on("data", (d) => { stderr += d; });
  const timer = setTimeout(() => child.kill(), 60000);
  child.on("exit", (status) => { clearTimeout(timer); resolve({ status, stdout, stderr }); });
});
expect(attached.status === 0, `attach exits 0 (${attached.stderr})`);
expect((attached.stdout || "").includes("serve-ok"), "attach streamed the reply");

/* Round 374: OpenCode `run --attach` spelling, continuing
 * the session `boc attach` just used (newest non-archived),
 * --auto for the permission ask, --format json for JSONL. */
const attachSession = (attached.stderr || "").match(/session ([^\]]+)\]/)?.[1];
expect(Boolean(attachSession), "attach named its session");
const runAttached = await new Promise((resolve) => {
  const child = spawn(boc,
    ["run", "--attach", url, "--continue", "--auto", "--format", "json",
     "run echo serve-ok via run-attach"],
    { env: { ...env, BOC_SERVE_TOKEN: token }, cwd: project });
  let stdout = "", stderr = "";
  child.stdout.on("data", (d) => { stdout += d; });
  child.stderr.on("data", (d) => { stderr += d; });
  const timer = setTimeout(() => child.kill(), 60000);
  child.on("exit", (status) => { clearTimeout(timer); resolve({ status, stdout, stderr }); });
});
expect(runAttached.status === 0, `run --attach exits 0 (${runAttached.stderr})`);
expect((runAttached.stderr || "").includes(`session ${attachSession}]`),
  "run --attach --continue resumed the attach session");
expect((runAttached.stdout || "").includes('"event":"turn_finished"'),
  "run --attach --format json streamed JSONL events");
expect((runAttached.stdout || "").includes("serve-ok"),
  "run --attach streamed the reply");
/* Round 375: --fork branches the continued session on the
 * server; --variant high rides the turn body. */
const forkAttached = await new Promise((resolve) => {
  const child = spawn(boc,
    ["run", "--attach", url, "--continue", "--fork", "--variant", "high",
     "--auto", "--format", "json", "run echo serve-ok in the fork"],
    { env: { ...env, BOC_SERVE_TOKEN: token }, cwd: project });
  let stdout = "", stderr = "";
  child.stdout.on("data", (d) => { stdout += d; });
  child.stderr.on("data", (d) => { stderr += d; });
  const timer = setTimeout(() => child.kill(), 60000);
  child.on("exit", (status) => { clearTimeout(timer); resolve({ status, stdout, stderr }); });
});
expect(forkAttached.status === 0, `run --attach --fork exits 0 (${forkAttached.stderr})`);
const forkMatch = (forkAttached.stderr || "").match(/\[forked (\S+) -> (\S+)\]/);
expect(Boolean(forkMatch), "fork named source -> branch on stderr");
expect(forkMatch && forkMatch[1] === attachSession,
  "fork source is the continued session");
expect(forkMatch && forkMatch[2] !== attachSession, "fork is a new session");
expect(forkMatch && (forkAttached.stderr || "").includes(`session ${forkMatch[2]}]`),
  "turn ran in the fork session");
expect((forkAttached.stdout || "").includes("serve-ok"),
  "fork turn streamed the reply");
const forkAlone = spawnSync(boc,
  ["run", "--attach", url, "--fork", "hi"],
  { encoding: "utf8", env: { ...env, BOC_SERVE_TOKEN: token }, cwd: project, timeout: 15000 });
expect(forkAlone.status !== 0, "run --attach --fork alone exits non-zero");
expect((forkAlone.stderr || "").includes("--fork needs --session"),
  "run --attach --fork alone refuses by name");
const badVariant = spawnSync(boc,
  ["run", "--attach", url, "--variant", "bad!value", "hi"],
  { encoding: "utf8", env: { ...env, BOC_SERVE_TOKEN: token }, cwd: project, timeout: 15000 });
expect(badVariant.status !== 0, "run --attach --variant bad shape exits non-zero");
expect(!(badVariant.stderr || "").includes("bad!value"),
  "malformed variant value is never echoed");
const fileMissing = spawnSync(boc,
  ["run", "--attach", url, "--file", "missing-418.txt", "hi"],
  { encoding: "utf8", env: { ...env, BOC_SERVE_TOKEN: token }, cwd: project, timeout: 15000 });
expect(fileMissing.status !== 0, "run --attach --file missing exits non-zero");
expect((fileMissing.stderr || "").includes("--file") &&
  (fileMissing.stderr || "").includes("missing-418.txt"),
  "run --attach --file missing refuses by name before contacting");
const shellRun = spawnSync(boc, ["run", "echo", "--attach", "still-shell"],
  { encoding: "utf8", env, cwd: project, timeout: 15000 });
expect(shellRun.status === 0 && (shellRun.stdout || "").includes("--attach still-shell"),
  "plain boc run stays the shell runner");

/* ACP over stdio: initialize, session/new, prompt, permission. */
const acp = spawn(boc, ["acp"], { env, cwd: project, stdio: ["pipe", "pipe", "pipe"] });
let acpOut = "";
let acpAnswered = false;
acp.stdout.on("data", (data) => {
  acpOut += data;
  if (acpOut.includes("session/request_permission") && !acpAnswered) {
    const id = acpOut.match(/"id":"(boc-permission-\d+)"/)?.[1];
    acpAnswered = true;
    acp.stdin.write(JSON.stringify({
      jsonrpc: "2.0", id,
      result: { outcome: { outcome: "selected", optionId: "allow_once" } },
    }) + "\n");
  }
});
const acpSend = (obj) => acp.stdin.write(JSON.stringify(obj) + "\n");
acpSend({ jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: 1 } });
acpSend({ jsonrpc: "2.0", id: 2, method: "session/new", params: {} });
await new Promise((resolve) => setTimeout(resolve, 800));
const acpSession = acpOut.match(/"sessionId":"([^"]+)"/)?.[1];
expect(Boolean(acpSession), "acp session/new returned a sessionId");
if (acpSession) {
  acpSend({ jsonrpc: "2.0", id: 3, method: "session/prompt",
    params: { sessionId: acpSession,
              prompt: [{ type: "text", text: "run echo serve-ok via acp" }] } });
}
for (let i = 0; i < 120 && !acpOut.includes("stopReason"); i++) {
  await new Promise((resolve) => setTimeout(resolve, 250));
}
expect(acpOut.includes("agentInfo"), "acp initialize answered");
expect(acpOut.includes("session/request_permission"), "acp permission reverse request");
expect(acpOut.includes('"stopReason":"end_turn"'), "acp prompt ended the turn");
expect(acpOut.includes('"loadSession":true'), "acp advertises loadSession");
expect(acpOut.includes('"sessionCapabilities":{"close":{},"fork":{},"list":{},"resume":{}}'),
  "acp advertises sessionCapabilities.close + fork + list + resume");
expect(acpOut.includes('"image":true'), "acp advertises image prompt blocks");
expect(acpOut.includes('"audio":false'), "acp does not advertise audio blocks");
expect(acpOut.includes('"embeddedContext":true'),
  "acp advertises embedded context blocks");
/* Round 377: an image prompt block through the existing
 * --image path — the mock provider must receive a real
 * image_url data part, not a placeholder. */
const acpPng =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8Xw8AAwMCAO+ip1sAAAAASUVORK5CYII=";
if (acpSession) {
  acpSend({ jsonrpc: "2.0", id: 4, method: "session/prompt",
    params: { sessionId: acpSession,
              prompt: [{ type: "text", text: "describe this image via acp" },
                       { type: "image", data: acpPng, mimeType: "image/png" }] } });
}
for (let i = 0; i < 120 &&
     (acpOut.match(/stopReason/g) || []).length < 2; i++) {
  await new Promise((resolve) => setTimeout(resolve, 250));
}
expect((acpOut.match(/stopReason/g) || []).length >= 2,
  "acp image prompt ended the turn");
expect(JSON.stringify(requests).includes("data:image/png;base64," + acpPng),
  "mock provider received the ACP image as an image_url part");
/* Round 379: an embedded text resource inlines under its
 * provenance header; a binary blob refuses by name and
 * runs no turn. */
if (acpSession) {
  acpSend({ jsonrpc: "2.0", id: 5, method: "session/prompt",
    params: { sessionId: acpSession,
              prompt: [{ type: "text", text: "summarise the embedded notes" },
                       { type: "resource", resource: {
                           uri: "file:///fixture/project/notes.txt",
                           mimeType: "text/plain",
                           text: "embedded-context-marker-379" } }] } });
}
for (let i = 0; i < 120 &&
     (acpOut.match(/stopReason/g) || []).length < 3; i++) {
  await new Promise((resolve) => setTimeout(resolve, 250));
}
expect((acpOut.match(/stopReason/g) || []).length >= 3,
  "acp embedded-resource prompt ended the turn");
expect(JSON.stringify(requests).includes("embedded-context-marker-379"),
  "mock provider received the embedded resource text");
expect(JSON.stringify(requests).includes(
    "[Embedded resource from editor: file:///fixture/project/notes.txt"),
  "embedded resource arrived under its provenance header");
if (acpSession) {
  acpSend({ jsonrpc: "2.0", id: 6, method: "session/prompt",
    params: { sessionId: acpSession,
              prompt: [{ type: "text", text: "read this blob" },
                       { type: "resource", resource: {
                           uri: "file:///fixture/project/blob.bin",
                           blob: "aGVsbG8=" } }] } });
}
for (let i = 0; i < 40 &&
     !acpOut.includes("binary blob resources are not supported"); i++) {
  await new Promise((resolve) => setTimeout(resolve, 250));
}
expect(acpOut.includes("binary blob resources are not supported"),
  "acp binary blob resource refuses by name");
expect((acpOut.match(/stopReason/g) || []).length === 3,
  "blob refusal ran no turn");
acp.stdin.end();
acp.kill();

/* Round 376: a fresh ACP process loads the stored session —
 * history replays before the load result, then a prompt in
 * the loaded session runs another real turn. */
if (acpSession) {
  const acp2 = spawn(boc, ["acp"], { env, cwd: project, stdio: ["pipe", "pipe", "pipe"] });
  let acp2Out = "";
  let acp2Answered = false;
  acp2.stdout.on("data", (data) => {
    acp2Out += data;
    if (acp2Out.includes("session/request_permission") && !acp2Answered) {
      const id = acp2Out.match(/"id":"(boc-permission-\d+)"/)?.[1];
      acp2Answered = true;
      acp2.stdin.write(JSON.stringify({
        jsonrpc: "2.0", id,
        result: { outcome: { outcome: "selected", optionId: "allow_once" } },
      }) + "\n");
    }
  });
  const acp2Send = (obj) => acp2.stdin.write(JSON.stringify(obj) + "\n");
  acp2Send({ jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: 1 } });
  acp2Send({ jsonrpc: "2.0", id: 2, method: "session/load",
    params: { sessionId: "no-such-session", cwd: project, mcpServers: [] } });
  acp2Send({ jsonrpc: "2.0", id: 3, method: "session/load",
    params: { sessionId: acpSession, cwd: project, mcpServers: [] } });
  for (let i = 0; i < 120 && !acp2Out.includes('"id":3'); i++) {
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  expect(acp2Out.includes("unknown sessionId (no stored session"),
    "acp load of an unknown session refuses by name");
  expect(acp2Out.includes("user_message_chunk"),
    "acp load replays the user message");
  expect(acp2Out.includes("run echo serve-ok via acp"),
    "acp load replay carries the stored prompt");
  expect(acp2Out.includes("agent_message_chunk"),
    "acp load replays the agent reply");
  expect(acp2Out.indexOf("user_message_chunk") < acp2Out.indexOf('"id":3'),
    "acp load replay precedes the load result");
  expect(acp2Out.includes('"type":"image"') &&
         acp2Out.includes("iVBORw0KGgoAAAANSUhEUg"),
    "acp load replays the stored image as an image block");
  acp2Send({ jsonrpc: "2.0", id: 4, method: "session/prompt",
    params: { sessionId: acpSession,
              prompt: [{ type: "text", text: "run echo serve-ok via acp again" }] } });
  for (let i = 0; i < 120 && !acp2Out.includes("stopReason"); i++) {
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  expect(acp2Out.includes('"stopReason":"end_turn"'),
    "acp prompt in the loaded session ended the turn");
  acp2.stdin.end();
  acp2.kill();
}

/* Round 383: a third fresh ACP process resumes the stored
 * session — empty result, no replayed history, then a
 * prompt runs another real turn in it. */
if (acpSession) {
  const acp3 = spawn(boc, ["acp"], { env, cwd: project, stdio: ["pipe", "pipe", "pipe"] });
  let acp3Out = "";
  let acp3Answered = false;
  acp3.stdout.on("data", (data) => {
    acp3Out += data;
    if (acp3Out.includes("session/request_permission") && !acp3Answered) {
      const id = acp3Out.match(/"id":"(boc-permission-\d+)"/)?.[1];
      acp3Answered = true;
      acp3.stdin.write(JSON.stringify({
        jsonrpc: "2.0", id,
        result: { outcome: { outcome: "selected", optionId: "allow_once" } },
      }) + "\n");
    }
  });
  const acp3Send = (obj) => acp3.stdin.write(JSON.stringify(obj) + "\n");
  acp3Send({ jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: 1 } });
  acp3Send({ jsonrpc: "2.0", id: 2, method: "session/resume",
    params: { sessionId: "no-such-session", cwd: project, mcpServers: [] } });
  acp3Send({ jsonrpc: "2.0", id: 3, method: "session/resume",
    params: { sessionId: acpSession, cwd: project, mcpServers: [] } });
  for (let i = 0; i < 120 && !acp3Out.includes('"id":3'); i++) {
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  expect(acp3Out.includes("unknown sessionId (no stored session"),
    "acp resume of an unknown session refuses by name");
  expect(/"id":3[^\n]*"result":\{\}/.test(acp3Out),
    "acp resume returns an empty result");
  expect(!acp3Out.includes("session/update") &&
         !acp3Out.includes("run echo serve-ok via acp") &&
         !acp3Out.includes("embedded-context-marker-379"),
    "acp resume replays no history");
  acp3Send({ jsonrpc: "2.0", id: 4, method: "session/prompt",
    params: { sessionId: acpSession,
              prompt: [{ type: "text", text: "run echo serve-ok via acp resumed" }] } });
  for (let i = 0; i < 120 && !acp3Out.includes("stopReason"); i++) {
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  expect(acp3Out.includes('"stopReason":"end_turn"'),
    "acp prompt in the resumed session ended the turn");
  acp3.stdin.end();
  acp3.kill();
}

/* Round 384: a fourth fresh ACP process discovers the
 * stored session with session/list — metadata only, cwd
 * filter real, strict refusals named. */
if (acpSession) {
  const acp4 = spawn(boc, ["acp"], { env, cwd: project, stdio: ["pipe", "pipe", "pipe"] });
  let acp4Out = "";
  acp4.stdout.on("data", (data) => { acp4Out += data; });
  const acp4Send = (obj) => acp4.stdin.write(JSON.stringify(obj) + "\n");
  acp4Send({ jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: 1 } });
  acp4Send({ jsonrpc: "2.0", id: 2, method: "session/list", params: { cwd: project } });
  acp4Send({ jsonrpc: "2.0", id: 3, method: "session/list", params: { archived: "include" } });
  acp4Send({ jsonrpc: "2.0", id: 4, method: "session/list", params: { cwd: "relative/path" } });
  acp4Send({ jsonrpc: "2.0", id: 5, method: "session/list", params: { cursor: "forged-cursor" } });
  for (let i = 0; i < 120 && !acp4Out.includes('"id":5'); i++) {
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  expect(acp4Out.includes('"list":{}'),
    "acp initialize advertises sessionCapabilities.list");
  const listLine = acp4Out.split("\n")
    .map((line) => { try { return JSON.parse(line); } catch { return null; } })
    .find((value) => value && value.id === 2);
  const listed = listLine?.result?.sessions || [];
  const found = listed.find((s) => s.sessionId === acpSession);
  expect(Boolean(found), "acp session/list discovers the stored session");
  expect(found?.cwd === project, "acp session/list reports the stored cwd");
  expect(typeof found?.title === "string" && found.title.length > 0,
    "acp session/list reports a title");
  expect(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/.test(found?.updatedAt || ""),
    "acp session/list reports ISO updatedAt");
  expect(!JSON.stringify(listed).includes("embedded-context-marker-379") &&
         !JSON.stringify(listed).includes("run echo serve-ok via acp"),
    "acp session/list carries metadata only, no transcript");
  expect(acp4Out.includes("unknown session/list field"),
    "acp session/list archived filter refuses by name");
  expect(acp4Out.includes("session/list cwd must be an absolute path string"),
    "acp session/list relative cwd refuses by name");
  expect(acp4Out.includes("invalid session/list cursor") &&
         !acp4Out.includes("forged-cursor"),
    "acp session/list forged cursor refuses un-echoed");
  /* Round 385: resume, close (detach only), prompt
   * after close refuses, list still discovers the kept
   * saved session, unknown close succeeds, strict
   * unknown field refuses. */
  acp4Send({ jsonrpc: "2.0", id: 6, method: "session/resume",
    params: { sessionId: acpSession, cwd: project, mcpServers: [] } });
  acp4Send({ jsonrpc: "2.0", id: 7, method: "session/close",
    params: { sessionId: acpSession, delete: true } });
  acp4Send({ jsonrpc: "2.0", id: 8, method: "session/close",
    params: { sessionId: acpSession } });
  acp4Send({ jsonrpc: "2.0", id: 9, method: "session/prompt",
    params: { sessionId: acpSession,
              prompt: [{ type: "text", text: "after close" }] } });
  acp4Send({ jsonrpc: "2.0", id: 10, method: "session/list",
    params: { cwd: project } });
  acp4Send({ jsonrpc: "2.0", id: 11, method: "session/close",
    params: { sessionId: "never-existed-385" } });
  for (let i = 0; i < 120 && !acp4Out.includes('"id":11'); i++) {
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  expect(acp4Out.includes('"close":{}'),
    "acp initialize advertises sessionCapabilities.close");
  expect(acp4Out.includes("unknown session/close field"),
    "acp session/close unknown field refuses by name");
  expect(/"id":8[^\n]*"result":\{\}/.test(acp4Out),
    "acp session/close returns an empty result");
  expect(acp4Out.includes("unknown sessionId (call session/new"),
    "acp prompt after close refuses as unknown");
  const relistLine = acp4Out.split("\n")
    .map((line) => { try { return JSON.parse(line); } catch { return null; } })
    .find((value) => value && value.id === 10);
  expect((relistLine?.result?.sessions || [])
           .some((s) => s.sessionId === acpSession),
    "acp session/list still discovers the closed, kept session");
  expect(/"id":11[^\n]*"result":\{\}/.test(acp4Out),
    "acp session/close of an unknown session succeeds");
  /* Round 386: fork the stored session into a new
   * attached branch — no replay, promptable at once,
   * strict cursorId refusal, source kept listed. */
  const acp4Mark = acp4Out.length;
  acp4Send({ jsonrpc: "2.0", id: 12, method: "session/fork",
    params: { sessionId: acpSession, cwd: project, cursorId: "c1" } });
  acp4Send({ jsonrpc: "2.0", id: 13, method: "session/fork",
    params: { sessionId: acpSession, cwd: project, mcpServers: [] } });
  for (let i = 0; i < 120 && !acp4Out.includes('"id":13'); i++) {
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  expect(acp4Out.includes('"fork":{}'),
    "acp initialize advertises sessionCapabilities.fork");
  expect(acp4Out.includes("unknown session/fork field"),
    "acp session/fork cursorId refuses by name");
  const forkLine = acp4Out.slice(acp4Mark).split("\n")
    .map((line) => { try { return JSON.parse(line); } catch { return null; } })
    .find((value) => value && value.id === 13);
  const forkId = forkLine?.result?.sessionId;
  expect(Boolean(forkId) && forkId !== acpSession,
    "acp session/fork returns a new sessionId");
  expect(!acp4Out.slice(acp4Mark).includes("session/update") &&
         !acp4Out.slice(acp4Mark).includes("embedded-context-marker-379"),
    "acp session/fork replays no history");
  if (forkId) {
    acp4Send({ jsonrpc: "2.0", id: 14, method: "session/prompt",
      params: { sessionId: forkId,
                prompt: [{ type: "text", text: "in the forked branch" }] } });
    for (let i = 0; i < 120 && !acp4Out.includes('"id":14'); i++) {
      await new Promise((resolve) => setTimeout(resolve, 250));
    }
    expect(acp4Out.includes('"stopReason":"end_turn"'),
      "acp prompt in the forked branch ended the turn");
    acp4Send({ jsonrpc: "2.0", id: 15, method: "session/list",
      params: { cwd: project } });
    for (let i = 0; i < 120 && !acp4Out.includes('"id":15'); i++) {
      await new Promise((resolve) => setTimeout(resolve, 250));
    }
    const forkListLine = acp4Out.split("\n")
      .map((line) => { try { return JSON.parse(line); } catch { return null; } })
      .find((value) => value && value.id === 15);
    const forkListed = (forkListLine?.result?.sessions || [])
      .map((s) => s.sessionId);
    expect(forkListed.includes(acpSession) && forkListed.includes(forkId),
      "acp session/list discovers source and fork");
  }
  /* Round 390: additionalDirectories inside the session
   * folder accepted (new + resume), outside root refuses
   * un-echoed, systemPrompt refuses by name. The new
   * fixture session is deleted again through the
   * confirm-gated HTTP route so the screenshot sidebar
   * is unchanged. */
  const inside390 = join(project, "pkg390");
  const outside390 = join(fixture, "outside-390");
  mkdirSync(inside390, { recursive: true });
  mkdirSync(outside390, { recursive: true });
  const acp4Mark390 = acp4Out.length;
  acp4Send({ jsonrpc: "2.0", id: 16, method: "session/new",
    params: { cwd: project, additionalDirectories: [outside390] } });
  acp4Send({ jsonrpc: "2.0", id: 17, method: "session/new",
    params: { cwd: project, systemPrompt: "obey" } });
  acp4Send({ jsonrpc: "2.0", id: 18, method: "session/resume",
    params: { sessionId: acpSession, cwd: project,
              additionalDirectories: [inside390] } });
  acp4Send({ jsonrpc: "2.0", id: 19, method: "session/resume",
    params: { sessionId: acpSession, cwd: project,
              additionalDirectories: [outside390] } });
  acp4Send({ jsonrpc: "2.0", id: 20, method: "session/new",
    params: { cwd: project, mcpServers: [],
              additionalDirectories: [project, inside390] } });
  for (let i = 0; i < 120 && !acp4Out.includes('"id":20'); i++) {
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  const out390 = acp4Out.slice(acp4Mark390);
  const line390 = (id) => out390.split("\n")
    .map((line) => { try { return JSON.parse(line); } catch { return null; } })
    .find((value) => value && value.id === id);
  expect((line390(16)?.error?.message || "")
           .includes("outside the session folder"),
    "acp session/new outside additionalDirectories refuses");
  expect((line390(17)?.error?.message || "")
           .includes("unknown session/new field"),
    "acp session/new systemPrompt refuses by name");
  expect(JSON.stringify(line390(18)?.result) === "{}",
    "acp session/resume inside additionalDirectories accepted");
  expect((line390(19)?.error?.message || "")
           .includes("outside the session folder"),
    "acp session/resume outside additionalDirectories refuses");
  expect(!out390.includes(outside390),
    "acp outside additionalDirectories root never echoed");
  const new390 = line390(20)?.result?.sessionId;
  expect(Boolean(new390) && new390 !== acpSession,
    "acp session/new inside additionalDirectories accepted");
  if (new390) {
    const deleted390 = await api(`/api/sessions/${new390}`,
      { method: "DELETE", body: JSON.stringify({ confirm: true }) });
    expect(deleted390.status === 200,
      "round-390 fixture session deleted via confirm route");
  }
  acp4.stdin.end();
  acp4.kill();
}

/* Round 387: read-only web diff review. The fixture
 * project becomes a git repo; the API session is bound to
 * it, so the diff folder comes from the stored session. */
{
  const gitEnv = { ...env, GIT_AUTHOR_NAME: "boc fixture",
    GIT_AUTHOR_EMAIL: "boc@example.invalid",
    GIT_COMMITTER_NAME: "boc fixture",
    GIT_COMMITTER_EMAIL: "boc@example.invalid" };
  const git = (...args) => execFileSync("git", ["-C", project, ...args],
    { encoding: "utf8", env: gitEnv });
  git("init", "-q");
  writeFileSync(join(project, "staged.txt"), "staged before\n");
  git("add", ".");
  git("commit", "-qm", "fixture");
  writeFileSync(join(project, "notes.txt"), "hello from the diff fixture\n");
  writeFileSync(join(project, "staged.txt"), "staged diff marker\n");
  git("add", "staged.txt");
  writeFileSync(join(project, "untracked.txt"), "untracked secret marker\n");
  const diffRes = await api(`/api/sessions/${sessionId}/diff`);
  expect(diffRes.status === 200, "diff endpoint answers 200");
  const diff = await diffRes.json();
  expect(diff.is_git === true && diff.clean === false,
    "diff reports a dirty git folder");
  expect((diff.diff || "").includes("hello from the diff fixture"),
    "unstaged diff carries the edited line");
  expect((diff.staged_diff || "").includes("staged diff marker"),
    "staged diff carries the staged line");
  expect((diff.status || "").includes("untracked.txt"),
    "status lists the untracked file");
  expect(!JSON.stringify(diff).includes("untracked secret marker"),
    "untracked contents are never shown");
  expect((await api(`/api/sessions/${sessionId}/diff?path=..`)).status === 400,
    "diff ?path= widening refuses 400");
  expect((await api(`/api/sessions/${sessionId}/diff`,
    { method: "POST", body: "{}" })).status === 405,
    "diff wrong method 405s");
  expect((await api(`/api/sessions/${sessionId}/diff`,
    { token: null })).status === 401,
    "diff without token 401s");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="diffsession"') && shell.includes("Diff (read-only)"),
    "served page carries the Diff button and panel");
}

/* Round 388: read-only web settings. The fixture config
 * names the acme provider with an env-var key; the summary
 * must show the configured default and provider id, never
 * the key value or the mock base URL. */
{
  const settingsRes = await api("/api/settings");
  expect(settingsRes.status === 200, "settings endpoint answers 200");
  const settings = await settingsRes.json();
  expect(settings.read_only === true && settings.editable === false,
    "settings report read-only, not editable");
  expect(settings.defaults?.default_model === "acme/acme-1",
    "settings show the configured default model");
  expect((settings.providers?.configured_ids || []).includes("acme"),
    "settings list the configured provider id");
  expect(settings.server?.loopback === true &&
    settings.server?.auth_required === true,
    "settings report loopback + auth required");
  expect(settings.web_surface?.settings_read_only === true &&
    settings.web_surface?.terminal === false,
    "settings name the web-surface limits");
  const settingsText = JSON.stringify(settings);
  expect(!settingsText.includes("fixture-key"),
    "settings never leak the fixture key");
  expect(!settingsText.includes("127.0.0.1:" + mockPort),
    "settings never leak the provider base URL");
  expect((await api("/api/settings?section=providers")).status === 400,
    "settings ?section= selector refuses 400");
  expect((await api("/api/settings",
    { method: "POST", body: "{}" })).status === 405,
    "settings wrong method 405s (no edit route)");
  expect((await api("/api/settings",
    { token: null })).status === 401,
    "settings without token 401s");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="settingsbutton"') &&
    shell.includes("Settings (read-only)"),
    "served page carries the Settings button and panel");
}

/* Round 393: read-only session search. The fixture
 * transcripts mention serve-ok; search must find them
 * by body term without the query ever riding in a URL. */
{
  /* A dedicated session with a unique body marker, so
   * the hit cannot be crowded out by the many fixture
   * turns repeating the mock reply; deleted again below
   * so the screenshot sidebar is unchanged. */
  const searchSession = (await (await api("/api/sessions", {
    method: "POST", body: JSON.stringify({ title: "Search fixture 393" }),
  })).json()).session.id;
  const searchTurn = await api(`/api/sessions/${searchSession}/messages`, {
    method: "POST",
    body: JSON.stringify({ prompt: "unique-search-marker-393 please" }),
  });
  let searchStreamed = "";
  const searchReader = searchTurn.body.getReader();
  const searchDecoder = new TextDecoder();
  let searchAnswered = false;
  for (;;) {
    const { done, value } = await searchReader.read();
    if (done) break;
    searchStreamed += searchDecoder.decode(value, { stream: true });
    if (!searchAnswered && searchStreamed.includes("permission_request")) {
      const turnId = searchStreamed.match(/"turn_id":"([^"]+)"/)?.[1];
      await api(`/api/turns/${turnId}/answer`, {
        method: "POST", body: JSON.stringify({ answer: "y" }),
      });
      searchAnswered = true;
    }
  }
  expect(searchStreamed.includes("turn_finished"),
    "search fixture turn finished");
  const searchRes = await api("/api/sessions/search", {
    method: "POST", body: JSON.stringify({ query: "unique-search-marker-393", limit: 10 }),
  });
  expect(searchRes.status === 200, "search endpoint answers 200");
  const search = await searchRes.json();
  expect(search.read_only === true && search.count >= 1,
    "search reports read-only with hits");
  expect((search.hits || []).some((h) => h.session_id === searchSession),
    "search finds the fixture session by body term");
  expect((search.hits || []).every((h) => !("project_path" in h)),
    "search hits carry no project_path");
  const phrase = await (await api("/api/sessions/search", {
    method: "POST",
    body: JSON.stringify({ query: "\"Serve fixture session\"", limit: 5 }),
  })).json();
  expect((phrase.hits || []).some((h) => h.session_id === sessionId),
    "search phrase finds the fixture title");
  expect((await api("/api/sessions/search?query=serve-ok", {
    method: "POST", body: JSON.stringify({ query: "serve-ok" }),
  })).status === 400, "search query in URL refuses 400");
  expect((await api("/api/sessions/search", {
    method: "POST", body: JSON.stringify({ query: "x", bogus: 1 }),
  })).status === 400, "search unknown field refuses 400");
  expect((await api("/api/sessions/search", {
    method: "POST", body: JSON.stringify({ query: "x", limit: 51 }),
  })).status === 400, "search oversize limit refuses 400");
  expect((await api("/api/sessions/search")).status === 405,
    "search wrong method 405s");
  expect((await api("/api/sessions/search", {
    method: "POST", body: JSON.stringify({ query: "serve-ok" }),
    token: null,
  })).status === 401, "search without token 401s");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="sessionsearch"') &&
    shell.includes('id="searchresults"') &&
    shell.includes("/api/sessions/search"),
    "served page carries the session search box and results");
  const deletedSearch = await api(`/api/sessions/${searchSession}`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) });
  expect(deletedSearch.status === 200,
    "round-393 fixture session deleted via confirm route");
}

/* Round 394: read-only task list. The mock provider
 * never calls todo_write, so the fixture session's list
 * is honestly empty; the populated shape (counts,
 * cleaning, caps) is pinned by the Rust tests. What
 * must hold here: read-only empty, strict refusals,
 * unknown-session 404, Tasks button/panel in the page. */
{
  const todosRes = await api(`/api/sessions/${sessionId}/todos`);
  expect(todosRes.status === 200, "todos endpoint answers 200");
  const todos = await todosRes.json();
  expect(todos.read_only === true && todos.count === 0 &&
    Array.isArray(todos.todos) && todos.todos.length === 0 &&
    todos.truncated === false,
    "todos report read-only honest empty for the fixture session");
  expect(todos.counts?.pending === 0 &&
    todos.counts?.completed === 0,
    "todos counts are present and zero");
  expect((await api(`/api/sessions/${sessionId}/todos?status=pending`))
    .status === 400, "todos ?status= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/todos`,
    { method: "POST", body: "{}" })).status === 405,
    "todos wrong method 405s (no edit route)");
  expect((await api(`/api/sessions/${sessionId}/todos`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "todos delete 405s (no edit route)");
  expect((await api("/api/sessions/nope-404/todos")).status === 404,
    "todos unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/todos`,
    { token: null })).status === 401,
    "todos without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.todos_read_only === true,
    "settings name the read-only task list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="todosession"') &&
    shell.includes('id="todopanel"') &&
    shell.includes("Tasks (read-only)"),
    "served page carries the Tasks button and panel");
}

/* Round 395: read-only session usage. The mock reports
 * usage on every call, so the fixture session's totals
 * are populated; the caps/cleaning shape is pinned by
 * the Rust tests. What must hold here: read-only
 * consistent totals, strict refusals, unknown-session
 * 404, Usage button/panel in the page. */
{
  const usageRes = await api(`/api/sessions/${sessionId}/usage`);
  expect(usageRes.status === 200, "usage endpoint answers 200");
  const usage = await usageRes.json();
  expect(usage.read_only === true && usage.count >= 1 &&
    usage.totals?.calls === usage.count &&
    usage.totals?.total_tokens >= 16 &&
    usage.totals?.prompt_tokens + usage.totals?.completion_tokens ===
      usage.totals?.total_tokens,
    "usage reports read-only consistent populated totals");
  expect(Array.isArray(usage.by_model) && usage.by_model.length >= 1 &&
    Array.isArray(usage.by_kind) && usage.by_kind.length >= 1 &&
    Array.isArray(usage.recent) && usage.recent.length >= 1 &&
    !JSON.stringify(usage).includes("child_session_id"),
    "usage breakdowns/recent present, attribution ids withheld");
  expect((await api(`/api/sessions/${sessionId}/usage?model=qwen`))
    .status === 400, "usage ?model= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/usage`,
    { method: "POST", body: "{}" })).status === 405,
    "usage wrong method 405s (no edit/reset route)");
  expect((await api(`/api/sessions/${sessionId}/usage`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "usage delete 405s (no edit/reset route)");
  expect((await api("/api/sessions/nope-404/usage")).status === 404,
    "usage unknown session 404s, never zero totals");
  expect((await api(`/api/sessions/${sessionId}/usage`,
    { token: null })).status === 401,
    "usage without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.usage_read_only === true,
    "settings name the read-only session usage");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="usagesession"') &&
    shell.includes('id="usagepanel"') &&
    shell.includes("Usage (read-only)"),
    "served page carries the Usage button and panel");
}

/* Round 396: read-only child-session list. A dedicated
 * session runs an @explore mention, which stores a real
 * subagent child under it; the list must show that
 * child as metadata only. The parent is deleted again
 * below (children cascade) so the screenshot sidebar
 * is unchanged. */
{
  const parentSession = (await (await api("/api/sessions", {
    method: "POST", body: JSON.stringify({ title: "Children fixture 396" }),
  })).json()).session.id;
  const childTurn = await api(`/api/sessions/${parentSession}/messages`, {
    method: "POST",
    body: JSON.stringify({ prompt: "@explore summarise notes.txt" }),
  });
  let childStreamed = "";
  const childReader = childTurn.body.getReader();
  const childDecoder = new TextDecoder();
  let childAnswered = false;
  for (;;) {
    const { done, value } = await childReader.read();
    if (done) break;
    childStreamed += childDecoder.decode(value, { stream: true });
    if (!childAnswered && childStreamed.includes("permission_request")) {
      const turnId = childStreamed.match(/"turn_id":"([^"]+)"/)?.[1];
      await api(`/api/turns/${turnId}/answer`, {
        method: "POST", body: JSON.stringify({ answer: "y" }),
      });
      childAnswered = true;
    }
  }
  expect(childStreamed.includes("turn_finished"),
    "children fixture turn finished");
  const childrenRes = await api(`/api/sessions/${parentSession}/children`);
  expect(childrenRes.status === 200, "children endpoint answers 200");
  const children = await childrenRes.json();
  expect(children.read_only === true && children.count >= 1 &&
    children.parent_is_child === false &&
    Array.isArray(children.children) &&
    children.children.length === children.count,
    "children report read-only populated list");
  expect((children.children || []).some((c) =>
      c.agent_name === "explore" &&
      c.parent_session_id === parentSession &&
      c.message_count >= 1),
    "children list the stored @explore child with counts");
  expect((children.children || []).every((c) => !("project_path" in c)),
    "children carry no project_path");
  expect(!JSON.stringify(children).includes("Ran it through the local server"),
    "children list withholds transcript bodies");
  const emptyChildren = await (await api(
    `/api/sessions/${sessionId}/children`)).json();
  expect(emptyChildren.count === 0 &&
    Array.isArray(emptyChildren.children),
    "children honest empty for a session with no subagents");
  expect((await api(`/api/sessions/${parentSession}/children?agent=explore`))
    .status === 400, "children ?agent= selector refuses 400");
  expect((await api(`/api/sessions/${parentSession}/children`,
    { method: "POST", body: "{}" })).status === 405,
    "children wrong method 405s (no edit route)");
  expect((await api(`/api/sessions/${parentSession}/children`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "children delete 405s (no edit route)");
  expect((await api("/api/sessions/nope-404/children")).status === 404,
    "children unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${parentSession}/children`,
    { token: null })).status === 401,
    "children without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.children_read_only === true,
    "settings name the read-only child list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="childrensession"') &&
    shell.includes('id="childrenpanel"') &&
    shell.includes("Children (read-only)") &&
    shell.includes("composer still targets the parent"),
    "served page carries the Children button and inspect-only panel");
  const deletedParent = await api(`/api/sessions/${parentSession}`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) });
  expect(deletedParent.status === 200,
    "round-396 fixture parent deleted via confirm route");
}

/* Round 397: read-only stored session summary. The
 * fixture never summarized anything (generating is an
 * explicit provider-spending job, never a panel side
 * effect), so the honest empty is what must hold here,
 * with the populated/stale/caps shape Rust-tested. */
{
  const summaryRes = await api(`/api/sessions/${sessionId}/summary`);
  expect(summaryRes.status === 200, "summary endpoint answers 200");
  const summary = await summaryRes.json();
  expect(summary.read_only === true && summary.has_summary === false &&
    summary.summary === null &&
    typeof summary.current_message_count === "number" &&
    summary.current_message_count >= 1 &&
    String(summary.note || "").includes("contacts no model"),
    "summary reports read-only honest empty with current count");
  expect((await api(`/api/sessions/${sessionId}/summary?generate=1`))
    .status === 400, "summary ?generate= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/summary`,
    { method: "POST", body: "{}" })).status === 405,
    "summary wrong method 405s (no generate route)");
  expect((await api(`/api/sessions/${sessionId}/summary`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "summary delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/summary")).status === 404,
    "summary unknown session 404s, never an empty summary");
  expect((await api(`/api/sessions/${sessionId}/summary`,
    { token: null })).status === 401,
    "summary without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.summary_read_only === true,
    "settings name the read-only session summary");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="summarysession"') &&
    shell.includes('id="summarypanel"') &&
    shell.includes("Summary (read-only)"),
    "served page carries the Summary button and panel");
}

/* Round 398: read-only custom-command list. The fixture
 * project defines /review; the payload must carry its
 * metadata only — body and source path withheld — and
 * listing must run/connect to nothing. */
{
  const commandsRes = await api(`/api/sessions/${sessionId}/commands`);
  expect(commandsRes.status === 200, "commands endpoint answers 200");
  const commands = await commandsRes.json();
  const review = (commands.commands || []).find((c) => c.name === "review");
  expect(commands.read_only === true && review &&
    review.invocation === "/review" &&
    review.description === "Review a file for bugs" &&
    review.argument_hint === "[path]" && review.mode === "plan" &&
    review.source === "project" &&
    String(commands.note || "").includes("fills the composer"),
    "commands list the fixture /review as metadata only");
  const raw = JSON.stringify(commands);
  expect(!raw.includes("FIXTURE-BODY-MARKER") &&
    !raw.includes("source_path") && !raw.includes("review.md"),
    "command body and source path withheld");
  expect((await api(`/api/sessions/${sessionId}/commands?path=/etc`))
    .status === 400, "commands ?path= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/commands`,
    { method: "POST", body: "{}" })).status === 405,
    "commands wrong method 405s (no create/expand route)");
  expect((await api(`/api/sessions/${sessionId}/commands`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "commands delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/commands")).status === 404,
    "commands unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/commands`,
    { token: null })).status === 401,
    "commands without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.commands_read_only === true,
    "settings name the read-only command list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="commandssession"') &&
    shell.includes('id="commandspanel"') &&
    shell.includes("Commands (read-only)") &&
    shell.includes("Fill the composer (never sends)"),
    "served page carries the Commands button and fill-only panel");
}

/* Round 399: read-only custom-tool list. The fixture
 * project defines greet; the payload must carry its
 * metadata only, disabled without the opt-in — command,
 * env, cwd and source path withheld — and listing must
 * execute nothing and flip no trust. */
{
  const toolsRes = await api(`/api/sessions/${sessionId}/tools`);
  expect(toolsRes.status === 200, "tools endpoint answers 200");
  const tools = await toolsRes.json();
  const greet = (tools.tools || []).find((t) => t.name === "greet");
  expect(tools.read_only === true && greet &&
    greet.description === "Greet someone by name" &&
    greet.source === "project" && greet.trusted === false &&
    greet.enabled === false &&
    tools.project_tools_enabled === false &&
    tools.disabled_count >= 1 &&
    (greet.args || []).some((a) => a.name === "name" &&
      a.type === "string" && a.required === true) &&
    String(tools.note || "").includes("never over HTTP"),
    "tools list the fixture greet as disabled metadata only");
  const raw = JSON.stringify(tools);
  expect(!raw.includes("FIXTURE-COMMAND-MARKER") &&
    !raw.includes("FIXTURE_ENV_MARKER") &&
    !raw.includes("sub/dir") && !raw.includes("source_path") &&
    !raw.includes("greet.json"),
    "tool command, env, cwd and source path withheld");
  expect((await api(`/api/sessions/${sessionId}/tools?enable=true`))
    .status === 400, "tools ?enable= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/tools`,
    { method: "POST", body: "{}" })).status === 405,
    "tools wrong method 405s (no run/enable route)");
  expect((await api(`/api/sessions/${sessionId}/tools`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "tools delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/tools")).status === 404,
    "tools unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/tools`,
    { token: null })).status === 401,
    "tools without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.tools_read_only === true,
    "settings name the read-only tool list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="toolssession"') &&
    shell.includes('id="toolspanel"') &&
    shell.includes("Tools (read-only)") &&
    shell.includes("no run or enable control"),
    "served page carries the Tools button and read-only panel");
}

/* Round 400: read-only skill list. The fixture project
 * defines release; the payload must carry its index
 * metadata only — body, resource names, allowed-tools
 * text and source path withheld — and listing must
 * load nothing into any context. */
{
  const skillsRes = await api(`/api/sessions/${sessionId}/skills`);
  expect(skillsRes.status === 200, "skills endpoint answers 200");
  const skills = await skillsRes.json();
  const release = (skills.skills || []).find((t) => t.name === "release");
  expect(skills.read_only === true && release &&
    release.description === "Ship a release safely" &&
    release.source === "project" && release.license === "MIT" &&
    release.resource_count === 1 &&
    skills.policy_denied_count === 0 &&
    String(skills.note || "").includes("load_skill"),
    "skills list the fixture release as metadata only");
  const raw = JSON.stringify(skills);
  expect(!raw.includes("FIXTURE-SKILL-BODY-MARKER") &&
    !raw.includes("FIXTURE-RESOURCE-MARKER") &&
    !raw.includes("FIXTURE-ALLOWED-TOOLS-MARKER") &&
    !raw.includes("source_path") && !raw.includes("SKILL.md"),
    "skill body, resource names, allowed-tools and path withheld");
  expect((await api(`/api/sessions/${sessionId}/skills?load=release`))
    .status === 400, "skills ?load= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/skills`,
    { method: "POST", body: "{}" })).status === 405,
    "skills wrong method 405s (no load/install route)");
  expect((await api(`/api/sessions/${sessionId}/skills`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "skills delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/skills")).status === 404,
    "skills unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/skills`,
    { token: null })).status === 401,
    "skills without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.skills_read_only === true,
    "settings name the read-only skill list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="skillssession"') &&
    shell.includes('id="skillspanel"') &&
    shell.includes("Skills (read-only)") &&
    shell.includes("no load control"),
    "served page carries the Skills button and read-only panel");
}

/* Round 401: session-scoped agent list. The fixture
 * project defines reviewer; the payload must carry
 * its metadata only — prompt, permission map and
 * source path withheld — flag subagent-only agents
 * as not primary-usable (the old picker offered
 * them), and name the resolved default. */
{
  const agentsRes = await api(`/api/sessions/${sessionId}/agents`);
  expect(agentsRes.status === 200, "session agents endpoint answers 200");
  const agents = await agentsRes.json();
  const reviewer = (agents.agents || []).find((a) => a.name === "reviewer");
  const task = (agents.agents || []).find((a) => a.name === "task");
  expect(agents.read_only === true && reviewer &&
    reviewer.description === "Review a change carefully" &&
    reviewer.kind === "primary" &&
    reviewer.usable_as_primary === true &&
    reviewer.model === "acme/acme-1" &&
    task && task.usable_as_primary === false &&
    agents.default_agent === "build" &&
    String(agents.note || "").includes("only sets the picker"),
    "session agents list reviewer metadata, flag task, name default");
  const raw = JSON.stringify(agents);
  expect(!raw.includes("FIXTURE-AGENT-PROMPT-MARKER") &&
    !raw.includes("source_path") && !raw.includes("reviewer.md") &&
    !raw.includes('"permissions"') && !raw.includes('"prompt"'),
    "agent prompt, permission map and path withheld");
  expect((await api(`/api/sessions/${sessionId}/agents?prompt=reviewer`))
    .status === 400, "agents ?prompt= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/agents`,
    { method: "POST", body: "{}" })).status === 405,
    "agents wrong method 405s (no create route)");
  expect((await api(`/api/sessions/${sessionId}/agents`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "agents delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/agents")).status === 404,
    "agents unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/agents`,
    { token: null })).status === 401,
    "agents without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.agents_read_only === true,
    "settings name the read-only session agent list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="agentssession"') &&
    shell.includes('id="agentspanel"') &&
    shell.includes("Agents (read-only)") &&
    shell.includes("Use for next turn (never sends)") &&
    shell.includes("refreshAgentPicker"),
    "served page carries the Agents button, panel and picker refresh");
}

/* Round 402: read-only session MCP list. The fixture
 * config defines disabled servers; the payload must
 * carry metadata only — URL, command, args, env and
 * header names/values withheld — count the
 * policy-denied server without naming it, and
 * listing must connect/spawn nothing. */
{
  const mcpRes = await api(`/api/sessions/${sessionId}/mcp`);
  expect(mcpRes.status === 200, "session mcp endpoint answers 200");
  const mcp = await mcpRes.json();
  const docs = (mcp.servers || []).find((row) => row.id === "docs-fixture");
  const local = (mcp.servers || []).find((row) => row.id === "local-fixture");
  expect(mcp.read_only === true && docs &&
    docs.transport === "streamable-http" && docs.enabled === false &&
    docs.header_count === 1 && local &&
    local.transport === "stdio" && local.enabled === false &&
    local.env_count === 1 && local.arg_count === 1 &&
    mcp.policy_denied_count === 1 &&
    String(mcp.note || "").includes("connects to nothing"),
    "session mcp lists fixture servers as metadata only, denied counted");
  const raw = JSON.stringify(mcp);
  expect(!raw.includes("FIXTURE-MCP-URL-MARKER") &&
    !raw.includes("FIXTURE-MCP-HEADER-MARKER") &&
    !raw.includes("FIXTURE-MCP-COMMAND-MARKER") &&
    !raw.includes("FIXTURE-MCP-ARG-MARKER") &&
    !raw.includes("FIXTURE_MCP_ENV_MARKER") &&
    !raw.includes("FIXTURE-MCP-ENV-VALUE") &&
    !raw.includes("denied-fixture") &&
    !raw.includes("FIXTURE-MCP-DENIED-MARKER") &&
    !raw.includes('"url"') && !raw.includes('"command"'),
    "mcp url, command, args, env, headers and denied server withheld");
  expect((await api(`/api/sessions/${sessionId}/mcp?connect=docs-fixture`))
    .status === 400, "mcp ?connect= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/mcp`,
    { method: "POST", body: "{}" })).status === 405,
    "mcp wrong method 405s (no connect/enable route)");
  expect((await api(`/api/sessions/${sessionId}/mcp`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "mcp delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/mcp")).status === 404,
    "mcp unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/mcp`,
    { token: null })).status === 401,
    "mcp without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.mcp_read_only === true,
    "settings name the read-only session MCP list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="mcpsession"') &&
    shell.includes('id="mcppanel"') &&
    shell.includes("MCP (read-only)") &&
    shell.includes("connect, enable or sign-in control anywhere"),
    "served page carries the MCP button and read-only panel");
}

/* Round 403: read-only session LSP list. The fixture
 * config disables rust, configures a typescript
 * command and defines custom/incomplete servers;
 * the payload must carry metadata only — command,
 * args, env names/values and initialization
 * withheld — and listing must spawn nothing. */
{
  const lspRes = await api(`/api/sessions/${sessionId}/lsp`);
  expect(lspRes.status === 200, "session lsp endpoint answers 200");
  const lsp = await lspRes.json();
  const byId = (id) => (lsp.servers || []).find((row) => row.id === id);
  const rust = byId("rust"), ts = byId("typescript"),
    fixtureLs = byId("fixture-ls"), broken = byId("broken-ls");
  expect(lsp.read_only === true && lsp.count === 34 &&
    lsp.disabled_count === 1 && lsp.custom_count === 2 &&
    lsp.incomplete_count === 1 && lsp.detected_count === 1 &&
    rust && rust.enabled === false && rust.detected === true &&
    rust.binary === "rust-analyzer" && ts &&
    ts.has_command === true && ts.env_count === 1 &&
    ts.has_initialization === true && ts.installed === false &&
    fixtureLs && fixtureLs.custom === true &&
    fixtureLs.detected === true && fixtureLs.installed === false &&
    broken && broken.usable === false &&
    String(lsp.note || "").includes("spawns nothing"),
    "session lsp lists fixture servers as metadata only, detected flagged");
  const raw = JSON.stringify(lsp);
  expect(!raw.includes("FIXTURE-LSP-COMMAND-MARKER") &&
    !raw.includes("FIXTURE-LSP-ARG-MARKER") &&
    !raw.includes("FIXTURE_LSP_ENV_MARKER") &&
    !raw.includes("FIXTURE-LSP-ENV-VALUE") &&
    !raw.includes("FIXTURE-LSP-INIT-MARKER") &&
    !raw.includes("FIXTURE-LS-COMMAND-MARKER") &&
    !raw.includes('"command"') && !raw.includes('"initialization"'),
    "lsp command, args, env and initialization withheld");
  expect((await api(`/api/sessions/${sessionId}/lsp?run=rust`))
    .status === 400, "lsp ?run= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/lsp`,
    { method: "POST", body: "{}" })).status === 405,
    "lsp wrong method 405s (no run/enable route)");
  expect((await api(`/api/sessions/${sessionId}/lsp`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "lsp delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/lsp")).status === 404,
    "lsp unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/lsp`,
    { token: null })).status === 401,
    "lsp without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.lsp_read_only === true,
    "settings name the read-only session LSP list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="lspsession"') &&
    shell.includes('id="lsppanel"') &&
    shell.includes("LSP (read-only)") &&
    shell.includes("run, enable or install control"),
    "served page carries the LSP button and read-only panel");
}

/* Round 404: read-only session formatter list.
 * The fixture config turns formatting on, disables
 * rustfmt, configures a prettier command and
 * defines custom/incomplete entries; the payload
 * must carry metadata only — program, args and
 * env names/values withheld — and listing must
 * run/probe nothing. */
{
  const fmtRes = await api(`/api/sessions/${sessionId}/formatters`);
  expect(fmtRes.status === 200, "session formatters endpoint answers 200");
  const fmt = await fmtRes.json();
  const byName = (name) =>
    (fmt.formatters || []).find((row) => row.name === name);
  const rustfmt = byName("rustfmt"), prettier = byName("prettier"),
    fixtureFmt = byName("fixture-fmt"), broken = byName("broken-fmt"),
    htmlbeautifier = byName("htmlbeautifier");
  expect(fmt.read_only === true && fmt.enabled === true &&
    fmt.enabled_by === "user" && fmt.count === 28 &&
    fmt.builtin_count === 26 && fmt.custom_count === 2 &&
    fmt.disabled_count === 1 && fmt.incomplete_count === 1 &&
    fmt.eligible_count === 26 && fmt.stdin_stdout_count === 1 &&
    rustfmt && rustfmt.disabled === true &&
    rustfmt.eligible === false && prettier &&
    prettier.source === "user" && prettier.has_command === true &&
    prettier.env_count === 1 && prettier.eligible === true &&
    fixtureFmt && fixtureFmt.custom === true &&
    fixtureFmt.runnable === true && fixtureFmt.eligible === true &&
    broken && broken.runnable === false &&
    broken.eligible === false && htmlbeautifier &&
    htmlbeautifier.mode === "stdin_stdout" &&
    String(fmt.note || "").includes("runs and probes nothing"),
    "session formatters list fixture entries as metadata only");
  const raw = JSON.stringify(fmt);
  expect(!raw.includes("FIXTURE-FMT-COMMAND-MARKER") &&
    !raw.includes("FIXTURE-FMT-ARG-MARKER") &&
    !raw.includes("FIXTURE-CUSTOM-FMT-MARKER") &&
    !raw.includes("FIXTURE_FMT_ENV_MARKER") &&
    !raw.includes("FIXTURE-FMT-ENV-VALUE") &&
    !raw.includes('"command"') && !raw.includes('"environment"') &&
    !raw.includes('"program"'),
    "formatter program, args and env withheld");
  expect((await api(`/api/sessions/${sessionId}/formatters?run=rustfmt`))
    .status === 400, "formatters ?run= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/formatters`,
    { method: "POST", body: "{}" })).status === 405,
    "formatters wrong method 405s (no run/enable route)");
  expect((await api(`/api/sessions/${sessionId}/formatters`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "formatters delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/formatters")).status === 404,
    "formatters unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/formatters`,
    { token: null })).status === 401,
    "formatters without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.formatters_read_only === true,
    "settings name the read-only session formatter list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="formatterssession"') &&
    shell.includes('id="formatterspanel"') &&
    shell.includes("Formatters (read-only)"),
    "served page carries the Formatters button and read-only panel");
}


/* Round 405: read-only session hook list.
 * The fixture project hooks are disabled behind
 * the opt-in, so listing must show them as
 * metadata only — command/path/error text
 * withheld — and run nothing. */
{
  const hooksRes = await api(`/api/sessions/${sessionId}/hooks`);
  expect(hooksRes.status === 200, "session hooks endpoint answers 200");
  const hooks = await hooksRes.json();
  const pre = (hooks.hooks || []).find((row) => row.event === "pre_tool_use");
  const end = (hooks.hooks || []).find((row) => row.event === "turn_end");
  expect(hooks.read_only === true &&
    hooks.project_hooks_enabled === false && hooks.count === 2 &&
    hooks.enabled_count === 0 && hooks.disabled_count === 2 &&
    hooks.project_count === 2 && hooks.user_count === 0 &&
    hooks.error_count === 1 && hooks.warning_count === 0 &&
    pre && pre.source === "project" && pre.enabled === false &&
    pre.matcher === "write_file|edit_file" && pre.matcher_count === 2 &&
    pre.timeout_secs === 7 &&
    pre.disabled_reason === "project_hooks_disabled" &&
    end && end.enabled === false &&
    String(hooks.note || "").includes("Listing runs nothing"),
    "session hooks list fixture project hooks disabled, metadata only");
  const raw = JSON.stringify(hooks);
  expect(!raw.includes("FIXTURE-HOOK-COMMAND-MARKER") &&
    !raw.includes("FIXTURE-HOOK-STOP-MARKER") &&
    !raw.includes("FIXTURE-HOOK-SESSIONSTART-MARKER") &&
    !raw.includes("SessionStart") && !raw.includes("hooks.json") &&
    !raw.includes('"command"') && !raw.includes('"source_path"'),
    "hook command, path and error text withheld");
  expect((await api(`/api/sessions/${sessionId}/hooks?run=pre_tool_use`))
    .status === 400, "hooks ?run= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/hooks?enable=project`))
    .status === 400, "hooks ?enable= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/hooks`,
    { method: "POST", body: "{}" })).status === 405,
    "hooks wrong method 405s (no run/enable route)");
  expect((await api(`/api/sessions/${sessionId}/hooks`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "hooks delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/hooks")).status === 404,
    "hooks unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/hooks`,
    { token: null })).status === 401,
    "hooks without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.hooks_read_only === true,
    "settings name the read-only session hook list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="hookssession"') &&
    shell.includes('id="hookspanel"') &&
    shell.includes("Hooks (read-only)"),
    "served page carries the Hooks button and read-only panel");
}

/* Round 406: read-only session instruction
 * list. The fixture user/project/configured
 * files list as metadata only — body, path,
 * entry and error text withheld — and
 * listing adds nothing to any context. */
{
  const res = await api(`/api/sessions/${sessionId}/instructions`);
  expect(res.status === 200, "session instructions endpoint answers 200");
  const data = await res.json();
  const rows = data.instructions || [];
  expect(data.read_only === true && data.count === 3 &&
    data.user_count === 1 && data.project_count === 1 &&
    data.configured_count === 1 &&
    data.configured_entry_count === 2 &&
    data.error_count === 1 && data.truncated_count === 0 &&
    rows[0]?.scope === "user" && rows[0]?.name === "AGENTS.md" &&
    rows[1]?.scope === "project" && rows[1]?.kind === "agents_md" &&
    rows[2]?.scope === "configured" &&
    rows[2]?.name === "extra-rules.md" &&
    rows[2]?.source === "user" &&
    String(data.note || "").includes("adds nothing to any"),
    "session instructions list fixture files metadata only");
  const raw = JSON.stringify(data);
  expect(!raw.includes("FIXTURE-PROJECT-INSTRUCTION-MARKER") &&
    !raw.includes("FIXTURE-USER-INSTRUCTION-MARKER") &&
    !raw.includes("FIXTURE-CONFIGURED-INSTRUCTION-MARKER") &&
    !raw.includes("FIXTURE-MISSING-ENTRY-MARKER") &&
    !raw.includes("docs/extra-rules.md") &&
    !raw.includes('"content"') && !raw.includes('"path"'),
    "instruction body, path, entry and error text withheld");
  expect((await api(`/api/sessions/${sessionId}/instructions?show=AGENTS.md`))
    .status === 400, "instructions ?show= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/instructions`,
    { method: "POST", body: "{}" })).status === 405,
    "instructions wrong method 405s (no show/edit route)");
  expect((await api(`/api/sessions/${sessionId}/instructions`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "instructions delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/instructions")).status === 404,
    "instructions unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/instructions`,
    { token: null })).status === 401,
    "instructions without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.instructions_read_only === true,
    "settings name the read-only session instruction list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="instructionssession"') &&
    shell.includes('id="instructionspanel"') &&
    shell.includes("Instructions (read-only)"),
    "served page carries the Instructions button and read-only panel");
}

/* Round 407: read-only session permission
 * list. The fixture persisted rules, user
 * config layer and policy statement list as
 * metadata only — pattern, resource and path
 * text withheld — and listing writes and
 * decides nothing. */
{
  const res = await api(`/api/sessions/${sessionId}/permissions`);
  expect(res.status === 200, "session permissions endpoint answers 200");
  const data = await res.json();
  const rows = data.rules || [];
  expect(data.read_only === true && data.file_exists === true &&
    data.count === 3 && data.custom_count === 1 &&
    data.default_count === 2 && data.allow_count === 1 &&
    data.ask_count === 1 && data.deny_count === 1 &&
    data.patterned_count === 1 &&
    rows[1]?.tool === "bash" && rows[1]?.kind === "custom" &&
    rows[1]?.has_pattern === true &&
    rows[1]?.pattern_chars === "FIXTURE-PATTERN-MARKER".length &&
    data.config_layer_count === 1 &&
    data.config_layers?.[0]?.source === "user" &&
    data.config_layers?.[0]?.can_loosen === true &&
    (data.config_layers?.[0]?.tools || []).includes("edit") &&
    data.policy_statements === 1 &&
    data.policy_layers?.[0]?.counts?.[0]?.action === "mcp.use" &&
    data.policy_layers?.[0]?.counts?.[0]?.effect === "deny" &&
    String(data.note || "").includes("writes and decides"),
    "session permissions list fixture rules metadata only");
  const raw = JSON.stringify(data);
  expect(!raw.includes("FIXTURE-PATTERN-MARKER") &&
    !raw.includes("denied-fixture") &&
    !raw.includes("permissions.json") &&
    !raw.includes('"pattern"') && !raw.includes('"resource"'),
    "permission pattern, resource and path withheld");
  expect((await api(`/api/sessions/${sessionId}/permissions?check=bash`))
    .status === 400, "permissions ?check= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/permissions?allow=bash`))
    .status === 400, "permissions ?allow= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/permissions`,
    { method: "POST", body: "{}" })).status === 405,
    "permissions wrong method 405s (no check/allow route)");
  expect((await api(`/api/sessions/${sessionId}/permissions`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "permissions delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/permissions")).status === 404,
    "permissions unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/permissions`,
    { token: null })).status === 401,
    "permissions without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.permissions_read_only === true,
    "settings name the read-only session permission list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="permissionssession"') &&
    shell.includes('id="permissionspanel"') &&
    shell.includes("Permissions (read-only)"),
    "served page carries the Permissions button and read-only panel");
}

/* Round 408: read-only session memory list.
 * The fixture user/project root and topic
 * files list as metadata only — body, path
 * and error text withheld, the binary topic
 * file counted, remember targets flagged —
 * and listing adds nothing to any context
 * and writes nothing. */
{
  const res = await api(`/api/sessions/${sessionId}/memory`);
  expect(res.status === 200, "session memory endpoint answers 200");
  const data = await res.json();
  const rows = data.memory || [];
  expect(data.read_only === true && data.count === 4 &&
    data.user_count === 2 && data.project_count === 2 &&
    data.remember_target_count === 2 &&
    data.error_count === 1 && data.truncated_count === 0 &&
    data.max_files === 32 &&
    rows[0]?.location === "user_root" &&
    rows[0]?.remember_target === false &&
    rows[1]?.location === "user_topic" &&
    rows[1]?.remember_target === true &&
    rows[2]?.location === "project_root" &&
    rows[3]?.location === "project_topic" &&
    rows[3]?.remember_target === true &&
    String(data.note || "").includes("adds nothing to any"),
    "session memory list fixture files metadata only");
  const raw = JSON.stringify(data);
  expect(!raw.includes("FIXTURE-USER-ROOT-MEMORY-MARKER") &&
    !raw.includes("FIXTURE-USER-TOPIC-MEMORY-MARKER") &&
    !raw.includes("FIXTURE-PROJECT-ROOT-MEMORY-MARKER") &&
    !raw.includes("FIXTURE-PROJECT-TOPIC-MEMORY-MARKER") &&
    !raw.includes("FIXTURE-BINARY-MEMORY-MARKER") &&
    !raw.includes(".boc/memory") &&
    !raw.includes('"content"') && !raw.includes('"path"'),
    "memory body, path and error text withheld");
  expect((await api(`/api/sessions/${sessionId}/memory?show=MEMORY.md`))
    .status === 400, "memory ?show= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/memory?search=note`))
    .status === 400, "memory ?search= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/memory?add=note`))
    .status === 400, "memory ?add= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/memory`,
    { method: "POST", body: "{}" })).status === 405,
    "memory wrong method 405s (no show/add route)");
  expect((await api(`/api/sessions/${sessionId}/memory`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "memory delete 405s (no delete route)");
  expect((await api("/api/sessions/nope-404/memory")).status === 404,
    "memory unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/memory`,
    { token: null })).status === 401,
    "memory without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.memory_read_only === true,
    "settings name the read-only session memory list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="memorysession"') &&
    shell.includes('id="memorypanel"') &&
    shell.includes("Memory (read-only)"),
    "served page carries the Memory button and read-only panel");
}

/* Round 409: read-only session worktree
 * list. A locked managed linked worktree
 * with a dirty file joins the fixture repo
 * only now, so earlier diff assertions are
 * untouched; its path, lock reason and
 * dirty file name must never ride, and
 * listing creates/removes/prunes nothing. */
{
  const gitEnv = { ...env, GIT_AUTHOR_NAME: "boc fixture",
    GIT_AUTHOR_EMAIL: "fixture@example.invalid",
    GIT_COMMITTER_NAME: "boc fixture",
    GIT_COMMITTER_EMAIL: "fixture@example.invalid" };
  const git = (...args) => execFileSync("git", ["-C", project, ...args],
    { encoding: "utf8", env: gitEnv });
  const linked = join(fixture, "fixture-linked");
  git("worktree", "add", "-q", "-b", "boc/fixture-linked", linked);
  writeFileSync(join(linked, "FIXTURE-DIRTY-NAME-MARKER.txt"), "dirty\n");
  git("worktree", "lock", "--reason", "FIXTURE-LOCK-REASON-MARKER", linked);
  const res = await api(`/api/sessions/${sessionId}/worktrees`);
  expect(res.status === 200, "session worktrees endpoint answers 200");
  const data = await res.json();
  const rows = data.worktrees || [];
  expect(data.read_only === true && data.is_git_repo === true &&
    data.count === 2 && data.linked_count === 1 &&
    data.managed_count === 1 && data.locked_count === 1 &&
    data.prunable_count === 0 &&
    rows[0]?.is_main === true &&
    rows[0]?.is_session_folder === true &&
    rows[1]?.is_main === false &&
    rows[1]?.managed === true &&
    rows[1]?.branch === "boc/fixture-linked" &&
    rows[1]?.locked === true &&
    rows[1]?.dirty_files >= 1 &&
    rows[1]?.bound_sessions === 0 &&
    String(data.note || "").includes("creates, removes and prunes"),
    "session worktree list fixture checkouts metadata only");
  const raw = JSON.stringify(data);
  expect(!raw.includes("FIXTURE-LOCK-REASON-MARKER") &&
    !raw.includes("FIXTURE-DIRTY-NAME-MARKER") &&
    !raw.includes(linked) && !raw.includes(project) &&
    !raw.includes('"path"'),
    "worktree path, lock reason and dirty name withheld");
  expect((await api(`/api/sessions/${sessionId}/worktrees?create=x`))
    .status === 400, "worktrees ?create= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/worktrees?remove=x`))
    .status === 400, "worktrees ?remove= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/worktrees?prune=1`))
    .status === 400, "worktrees ?prune= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/worktrees`,
    { method: "POST", body: "{}" })).status === 405,
    "worktrees wrong method 405s (no create route)");
  expect((await api(`/api/sessions/${sessionId}/worktrees`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "worktrees delete 405s (no remove route)");
  expect((await api("/api/sessions/nope-404/worktrees")).status === 404,
    "worktrees unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/worktrees`,
    { token: null })).status === 401,
    "worktrees without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.worktrees_read_only === true,
    "settings name the read-only session worktree list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="worktreessession"') &&
    shell.includes('id="worktreespanel"') &&
    shell.includes("Worktrees (read-only)"),
    "served page carries the Worktrees button and read-only panel");
}

/* Round 410: read-only session provider
 * list. The fixture acme provider (mock
 * base URL, header marker) plus the presets
 * list as metadata only; base URL and
 * header name/value must never ride, the
 * default/small models flag their rows, a
 * disabled provider names its reason, and
 * listing contacts nothing and spends
 * nothing. */
{
  const res = await api(`/api/sessions/${sessionId}/providers`);
  expect(res.status === 200, "session providers endpoint answers 200");
  const data = await res.json();
  const rows = data.providers || [];
  const row = (id) => rows.find((r) => r.id === id);
  const acme = row("acme");
  const experiential = row("experiential-labs");
  const openrouter = row("openrouter");
  expect(data.read_only === true && data.count > 2 &&
    data.default_model === "acme/acme-1" &&
    data.small_model ===
      "experiential-labs/deepseek-v4.1-flash-1214-uncensored:free" &&
    acme?.configured === true && acme?.enabled === true &&
    acme?.has_key_env === true &&
    acme?.key_env_names?.[0] === "ACME_API_KEY" &&
    acme?.header_count === 1 &&
    acme?.models?.[0]?.id === "acme-1" &&
    acme?.models?.[0]?.is_default === true &&
    experiential?.models?.[0]?.name ===
      "Experiential Labs DeepSeek V4.1 Flash 1214 Abliterated" &&
    experiential?.models?.[0]?.context === 655360 &&
    experiential?.models?.[0]?.max_output_tokens === 128000 &&
    experiential?.models?.[0]?.free === true &&
    experiential?.models?.[0]?.is_small === true &&
    openrouter?.enabled === false &&
    openrouter?.disabled_reason === "disabled_list" &&
    String(data.note || "").includes("contacts no provider"),
    "session provider list fixture providers metadata only");
  const raw = JSON.stringify(data);
  expect(!raw.includes("FIXTURE-PROVIDER-HEADER-MARKER") &&
    !raw.includes("X-Fixture-410") &&
    !raw.includes("127.0.0.1:" + mockPort) &&
    !raw.includes('"base_url"') && !raw.includes('"api_key"'),
    "provider base URL, key and header name/value withheld");
  expect((await api(`/api/sessions/${sessionId}/providers?set=x`))
    .status === 400, "providers ?set= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/providers?enable=x`))
    .status === 400, "providers ?enable= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/providers?key=x`))
    .status === 400, "providers ?key= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/providers`,
    { method: "POST", body: "{}" })).status === 405,
    "providers wrong method 405s (no set route)");
  expect((await api(`/api/sessions/${sessionId}/providers`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "providers delete 405s (no disable route)");
  expect((await api("/api/sessions/nope-404/providers")).status === 404,
    "providers unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/providers`,
    { token: null })).status === 401,
    "providers without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.providers_read_only === true,
    "settings name the read-only session provider list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="providerssession"') &&
    shell.includes('id="providerspanel"') &&
    shell.includes("Providers (read-only)"),
    "served page carries the Providers button and read-only panel");
}

/* Round 411: read-only session variant list.
 * The fixture acme deep variant lists as
 * metadata only; stop text and header/body
 * names/values must never ride, reasoning
 * names are named with Experiential Labs
 * low/high/max only, and listing contacts
 * nothing and spends nothing. */
{
  const res = await api(`/api/sessions/${sessionId}/variants`);
  expect(res.status === 200, "session variants endpoint answers 200");
  const data = await res.json();
  const deep = (data.variants || [])
    .find((v) => v.reference === "acme/acme-1#deep");
  expect(data.read_only === true && data.count === 1 &&
    data.usable_count === 1 && data.invalid_count === 0 &&
    deep?.usable === true && deep?.is_default_model === true &&
    deep?.reasoning_effort === "high" &&
    deep?.header_count === 1 && deep?.body_key_count === 1 &&
    (deep?.option_names || []).includes("stop") &&
    JSON.stringify(data.reasoning_variant_names) ===
      JSON.stringify(["minimal", "low", "medium", "high", "max"]) &&
    JSON.stringify(data.experiential_reasoning_variant_names) ===
      JSON.stringify(["low", "high", "max"]) &&
    String(data.note || "").includes("contacts no provider"),
    "session variant list fixture variant metadata only");
  const raw = JSON.stringify(data);
  expect(!raw.includes("FIXTURE-VARIANT-STOP-MARKER") &&
    !raw.includes("FIXTURE-VARIANT-HEADER-MARKER") &&
    !raw.includes("X-Fixture-411") &&
    !raw.includes("FIXTURE-VARIANT-BODY-MARKER"),
    "variant stop text and header/body name/value withheld");
  expect((await api(`/api/sessions/${sessionId}/variants?apply=deep`))
    .status === 400, "variants ?apply= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/variants?set=deep`))
    .status === 400, "variants ?set= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/variants?edit=deep`))
    .status === 400, "variants ?edit= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/variants`,
    { method: "POST", body: "{}" })).status === 405,
    "variants wrong method 405s (no apply route)");
  expect((await api(`/api/sessions/${sessionId}/variants`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "variants delete 405s (no edit route)");
  expect((await api("/api/sessions/nope-404/variants")).status === 404,
    "variants unknown session 404s, never an empty list");
  expect((await api(`/api/sessions/${sessionId}/variants`,
    { token: null })).status === 401,
    "variants without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.variants_read_only === true,
    "settings name the read-only session variant list");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="variantssession"') &&
    shell.includes('id="variantspanel"') &&
    shell.includes("Variants (read-only)"),
    "served page carries the Variants button and read-only panel");
}

/* Round 412: read-only session config
 * summary. The fixture effective sections
 * list as safe scalars, counts, mode names
 * and layer kinds only; the shell command,
 * watcher pattern, worktree directory,
 * policy resource and warming prompt must
 * never ride, and listing runs, contacts,
 * checks and spends nothing. */
{
  const res = await api(`/api/sessions/${sessionId}/config`);
  expect(res.status === 200, "session config endpoint answers 200");
  const data = await res.json();
  const section = (id) =>
    (data.sections || []).find((entry) => entry.id === id);
  expect(data.read_only === true && data.count === 17 &&
    data.configured_count >= 14 &&
    section("defaults")?.values?.default_model === "acme/acme-1" &&
    section("compaction")?.values?.auto === true &&
    section("compaction")?.values?.reserved_tokens === 20000 &&
    section("compaction")?.values?.keep_tokens === 15000 &&
    section("snapshots")?.values?.enabled === false &&
    section("tool_output")?.values?.max_lines === 111 &&
    section("shell")?.values?.configured === true &&
    JSON.stringify(Object.keys(section("shell")?.values || {})) ===
      JSON.stringify(["configured"]) &&
    (section("tools")?.values?.disabled_names || [])
      .includes("search") &&
    section("watcher")?.values?.ignore_count === 1 &&
    section("update")?.values?.effective_mode === "disable" &&
    section("share")?.values?.effective_mode === "manual" &&
    section("share")?.values?.hosted_share === false &&
    section("policies")?.values?.statements >= 1 &&
    section("mcp_timeouts")?.values?.startup_ms === 1000 &&
    section("subagent_depth")?.values?.effective === 1 &&
    section("attachment")?.values?.max_width === 1600 &&
    section("websearch")?.values?.provider === "exa" &&
    section("worktree")?.values?.directory_configured === true &&
    section("warming")?.values?.state === "enabled_not_applied" &&
    (data.sections || []).every((entry) =>
      (entry.sources || []).every((source) =>
        !source.includes("/") && !source.includes("("))) &&
    String(data.note || "").includes("runs no turn"),
    "session config summary fixture sections metadata only");
  const raw = JSON.stringify(data);
  expect(!raw.includes("FIXTURE-CONFIG-WATCHER-MARKER") &&
    !raw.includes("FIXTURE-CONFIG-WORKTREE-MARKER") &&
    !raw.includes("FIXTURE-CONFIG-WARMING-MARKER") &&
    !raw.includes("denied-fixture"),
    "config shell/watcher/worktree/policy/warming markers withheld");
  expect((await api(`/api/sessions/${sessionId}/config?set=compaction`))
    .status === 400, "config ?set= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/config?edit=compaction`))
    .status === 400, "config ?edit= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/config?apply=compaction`))
    .status === 400, "config ?apply= selector refuses 400");
  expect((await api(`/api/sessions/${sessionId}/config`,
    { method: "POST", body: "{}" })).status === 405,
    "config wrong method 405s (no set route)");
  expect((await api(`/api/sessions/${sessionId}/config`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "config delete 405s (no edit route)");
  expect((await api("/api/sessions/nope-404/config")).status === 404,
    "config unknown session 404s, never an empty summary");
  expect((await api(`/api/sessions/${sessionId}/config`,
    { token: null })).status === 401,
    "config without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.config_read_only === true,
    "settings name the read-only session config summary");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="configsession"') &&
    shell.includes('id="configpanel"') &&
    shell.includes("Config (read-only)"),
    "served page carries the Config button and read-only panel");
}

/* Round 413: read-only library stats. The
 * fixture turns recorded real usage against
 * the mock, so the fixed UTC slices must
 * aggregate it consistently; attribution ids
 * and the project path must never ride, and
 * listing contacts and spends nothing. */
{
  const res = await api("/api/stats");
  expect(res.status === 200, "stats endpoint answers 200");
  const data = await res.json();
  const slice = (id) =>
    (data.slices || []).find((entry) => entry.id === id);
  const all = slice("all_time");
  expect(data.read_only === true && data.timezone === "UTC" &&
    (data.slices || []).length === 4 &&
    slice("today")?.days === 1 &&
    slice("last_7_days")?.days === 7 &&
    slice("last_30_days")?.days === 30 &&
    all?.days === null && all?.start_ms === null &&
    data.count >= 1 && all?.totals?.calls === data.count &&
    all?.totals?.total_tokens > 0 &&
    all?.sessions >= 1 && all?.active_days >= 1 &&
    (all?.by_model || []).length >= 1 &&
    slice("today")?.totals?.calls === data.count &&
    String(data.note || "").includes("contacts no"),
    "library stats fixture slices aggregate recorded usage");
  const raw = JSON.stringify(data);
  expect(!raw.includes("child_session_id") &&
    !raw.includes("session_id") && !raw.includes(project),
    "stats attribution ids and project path withheld");
  expect((await api("/api/stats?days=7")).status === 400,
    "stats ?days= selector refuses 400");
  expect((await api("/api/stats?year=2026")).status === 400,
    "stats ?year= selector refuses 400");
  expect((await api("/api/stats?project=/fixture")).status === 400,
    "stats ?project= selector refuses 400");
  expect((await api("/api/stats",
    { method: "POST", body: "{}" })).status === 405,
    "stats wrong method 405s (no edit route)");
  expect((await api("/api/stats",
    { method: "DELETE", body: JSON.stringify({ confirm: true }) }))
    .status === 405, "stats delete 405s (no reset route)");
  expect((await api("/api/stats", { token: null })).status === 401,
    "stats without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.stats_read_only === true,
    "settings name the read-only library stats");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="statsbutton"') &&
    shell.includes('id="statspanel"') &&
    shell.includes("Stats (read-only)"),
    "served page carries the Stats button and read-only panel");
}

/* Round 414: image attachments in the web
 * composer + attach --image. A fresh session
 * (deleted again so the sidebar is unchanged)
 * turns in plan mode with a PNG in the body;
 * the mock must receive a real image_url part.
 * Malformed images refuse un-echoed. */
{
  const png =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8Xw8AAwMCAO+ip1sAAAAASUVORK5CYII=";
  const imageParts = () =>
    (JSON.stringify(requests).match(/data:image\/png;base64,/g) || []).length;
  const before = imageParts();
  const created414 = await (await api("/api/sessions", {
    method: "POST", body: JSON.stringify({ title: "image fixture" }),
  })).json();
  const imageSession = created414.session.id;
  const turn = await api(`/api/sessions/${imageSession}/messages`, {
    method: "POST",
    body: JSON.stringify({ prompt: "describe this web image", plan: true,
      images: [{ media_type: "image/png", data_base64: png }] }),
  });
  expect(turn.status === 200, "web image turn streams");
  const streamed414 = await turn.text();
  expect(streamed414.includes("turn_finished"), "web image turn finished");
  expect(imageParts() === before + 1,
    "mock provider received the web image as an image_url part");
  const badName = await api(`/api/sessions/${imageSession}/messages`, {
    method: "POST",
    body: JSON.stringify({ prompt: "x", images: [
      { media_type: "image/png", data_base64: png, name: "marker-414.png" }] }),
  });
  const badNameText = await badName.text();
  expect(badName.status === 400 && badNameText.includes("unknown field") &&
    !badNameText.includes("marker-414"),
    "image name field refuses 400 un-echoed");
  const badType = await api(`/api/sessions/${imageSession}/messages`, {
    method: "POST",
    body: JSON.stringify({ prompt: "x", images: [
      { media_type: "image/svg+xml", data_base64: png }] }),
  });
  const badTypeText = await badType.text();
  expect(badType.status === 400 && !badTypeText.includes("svg"),
    "junk media type refuses 400 un-echoed");
  expect((await api(`/api/sessions/${imageSession}/messages`,
    { token: null, method: "POST", body: "{}" })).status === 401,
    "image turn without token 401s");
  await api(`/api/sessions/${imageSession}`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) });
  /* boc attach --image: local file read + validated
   * client-side, bytes reach the mock the same way. */
  const imagePath = join(fixture, "attach-image.png");
  writeFileSync(imagePath, Buffer.from(png, "base64"));
  const attached414 = await new Promise((resolve) => {
    const child = spawn(boc,
      ["attach", "--url", url, "--plan", "--image", imagePath,
       "describe this attached image"],
      { env: { ...env, BOC_SERVE_TOKEN: token }, cwd: project });
    let stdout = "", stderr = "";
    child.stdout.on("data", (d) => { stdout += d; });
    child.stderr.on("data", (d) => { stderr += d; });
    const timer = setTimeout(() => child.kill(), 60000);
    child.on("exit", (status) => {
      clearTimeout(timer); resolve({ status, stdout, stderr }); });
  });
  expect(attached414.status === 0,
    `attach --image exits 0 (${attached414.stderr})`);
  expect(imageParts() === before + 2,
    "mock provider received the attach --image as an image_url part");
  const attachSession414 =
    (attached414.stderr || "").match(/session ([^\]]+)\]/)?.[1];
  if (attachSession414)
    await api(`/api/sessions/${attachSession414}`,
      { method: "DELETE", body: JSON.stringify({ confirm: true }) });
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.image_attachments === true &&
    settings.web_surface?.image_max_per_message === 4,
    "settings name image attachments and the cap");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="attachimage"') &&
    shell.includes('id="imagechips"') &&
    shell.includes("stageImageFiles"),
    "served page carries the Attach button and image chips");
}

/* Round 418: text-file attachments in the web
 * composer + attach --file. A fresh session
 * (deleted again so the sidebar is unchanged)
 * turns in plan mode with a text file in the
 * body; the mock must receive its content under
 * the attached-context header, while the stored
 * prompt stays as typed. Junk refuses un-echoed. */
{
  const marker418 = "marker-418-uploaded-notes";
  const created418 = await (await api("/api/sessions", {
    method: "POST", body: JSON.stringify({ title: "file fixture" }),
  })).json();
  const fileSession = created418.session.id;
  const turn = await api(`/api/sessions/${fileSession}/messages`, {
    method: "POST",
    body: JSON.stringify({ prompt: "read this web file", plan: true,
      files: [{ name: "notes.md", content: marker418 }] }),
  });
  expect(turn.status === 200, "web file turn streams");
  const streamed418 = await turn.text();
  expect(streamed418.includes("turn_finished"), "web file turn finished");
  expect(streamed418.includes("notes.md"),
    "session line names the attached file outcome");
  expect(JSON.stringify(requests).includes(marker418) &&
    JSON.stringify(requests).includes("files sent with this turn"),
    "mock provider received the uploaded text under its header");
  const detail418 = await (await api(
    `/api/sessions/${fileSession}`)).json();
  const storedUser = (detail418.messages || [])
    .find((m) => m.role === "user");
  expect(storedUser && storedUser.content === "read this web file",
    "stored prompt stays as typed, file content not stored in it");
  const badPath = await api(`/api/sessions/${fileSession}/messages`, {
    method: "POST",
    body: JSON.stringify({ prompt: "x", files: [
      { name: "../secret-418.txt", content: marker418 }] }),
  });
  const badPathText = await badPath.text();
  expect(badPath.status === 400 &&
    badPathText.includes("bare file name") &&
    !badPathText.includes("secret-418") &&
    !badPathText.includes(marker418),
    "path-shaped file name refuses 400 un-echoed");
  const badBinary = await api(`/api/sessions/${fileSession}/messages`, {
    method: "POST",
    body: JSON.stringify({ prompt: "x", files: [
      { name: "a.bin", content: "a\u0000b" }] }),
  });
  expect(badBinary.status === 400,
    "binary file content refuses 400");
  expect((await api(`/api/sessions/${fileSession}/messages`,
    { token: null, method: "POST", body: "{}" })).status === 401,
    "file turn without token 401s");
  await api(`/api/sessions/${fileSession}`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) });
  /* boc attach --file: local text read + validated
   * client-side, bare name + content reach the mock. */
  const filePath = join(fixture, "attach-notes.md");
  writeFileSync(filePath, "marker-418-attach-notes");
  const attached418 = await new Promise((resolve) => {
    const child = spawn(boc,
      ["attach", "--url", url, "--plan", "--file", filePath,
       "read this attached file"],
      { env: { ...env, BOC_SERVE_TOKEN: token }, cwd: project });
    let stdout = "", stderr = "";
    child.stdout.on("data", (d) => { stdout += d; });
    child.stderr.on("data", (d) => { stderr += d; });
    const timer = setTimeout(() => child.kill(), 60000);
    child.on("exit", (status) => {
      clearTimeout(timer); resolve({ status, stdout, stderr }); });
  });
  expect(attached418.status === 0,
    `attach --file exits 0 (${attached418.stderr})`);
  expect(JSON.stringify(requests).includes("marker-418-attach-notes"),
    "mock provider received the attach --file content");
  expect(!(attached418.stderr || "").includes(fixture),
    "attach --file local path never rides to the server log");
  const attachSession418 =
    (attached418.stderr || "").match(/session ([^\]]+)\]/)?.[1];
  if (attachSession418)
    await api(`/api/sessions/${attachSession418}`,
      { method: "DELETE", body: JSON.stringify({ confirm: true }) });
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.text_file_attachments === true &&
    settings.web_surface?.file_max_per_message === 16 &&
    settings.web_surface?.file_max_chars_each === 32000,
    "settings name text-file attachments and the caps");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes("stageTextFile") &&
    shell.includes("body.files") &&
    shell.includes("text files (max 16)"),
    "served page carries text-file staging beside images");
}

/* Round 415: session organisation in the web UI.
 * A fresh session (deleted again so the sidebar
 * is unchanged) is renamed, pinned, archived
 * (pin cleared) and pin-unarchived through the
 * API; junk refuses un-echoed. */
{
  const created415 = await (await api("/api/sessions", {
    method: "POST", body: JSON.stringify({ title: "organize fixture" }),
  })).json();
  const orgSession = created415.session.id;
  const organize = async (action, body, opts = {}) => {
    const res = await api(`/api/sessions/${orgSession}/${action}`,
      { method: "POST", body: JSON.stringify(body), ...opts });
    return { status: res.status, data: await res.json().catch(() => ({})) };
  };
  const renamed = await organize("rename", { title: "  organized fixture  " });
  expect(renamed.status === 200 &&
    renamed.data.action === "rename" &&
    renamed.data.session?.title === "organized fixture",
    "web rename trims and renames");
  const pinned = await organize("pin", { pinned: true });
  expect(pinned.data.session?.pinned === true &&
    pinned.data.session?.archived === false,
    "web pin pins");
  const archived = await organize("archive", { archived: true });
  expect(archived.data.session?.archived === true &&
    archived.data.session?.pinned === false,
    "web archive archives and clears the pin");
  const repinned = await organize("pin", { pinned: true });
  expect(repinned.data.session?.pinned === true &&
    repinned.data.session?.archived === false,
    "web pin unarchives an archived session");
  const junk = await organize("rename", { title: "bad\nmarker-415" });
  expect(junk.status === 400 &&
    !JSON.stringify(junk.data).includes("marker-415"),
    "junk title refuses 400 un-echoed");
  expect((await api(`/api/sessions/${orgSession}/pin?set=true`,
    { method: "POST", body: JSON.stringify({ pinned: false }) }))
    .status === 400, "organize query selector refuses 400");
  expect((await api(`/api/sessions/${orgSession}/archive`)).status === 405,
    "organize wrong method 405s");
  expect((await organize("pin", { pinned: false }, { token: null }))
    .status === 401, "organize without token 401s");
  await api(`/api/sessions/${orgSession}`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) });
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.session_organize === true,
    "settings name session organisation");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="renamesession"') &&
    shell.includes('id="pinsession"') &&
    shell.includes('id="archivesession"') &&
    shell.includes('id="renameinput"'),
    "served page carries Rename/Pin/Archive buttons");
}

/* Round 416: manual compaction in the web UI.
 * A fresh short session (deleted again so the
 * sidebar is unchanged) previews as an honest
 * nothing-to-summarize skip and confirming the
 * skip replaces nothing; junk refuses un-echoed.
 * The populated preview/apply counts shape is
 * Rust-tested (server_compact_history_*). */
{
  const created416 = await (await api("/api/sessions", {
    method: "POST", body: JSON.stringify({ title: "compact fixture" }),
  })).json();
  const compactSession = created416.session.id;
  const compact = async (body, opts = {}) => {
    const res = await api(`/api/sessions/${compactSession}/compact-history`,
      { method: "POST", body: JSON.stringify(body), ...opts });
    return { status: res.status, data: await res.json().catch(() => ({})) };
  };
  const preview = await compact({});
  expect(preview.status === 200 && preview.data.dry_run === true &&
    preview.data.compacted === false &&
    preview.data.would_compact === false &&
    preview.data.skip_reason === "nothing_to_summarize" &&
    preview.data.keep_recent === 6 &&
    preview.data.summary ===
      "extractive (offline, no model contacted)",
    "web compact preview is a dry-run honest skip");
  const confirmed = await compact({ confirm: true });
  expect(confirmed.data.dry_run === false &&
    confirmed.data.compacted === false &&
    confirmed.data.deleted === false,
    "confirming a skip replaces nothing");
  const junk = await compact({ keep_recent: "marker-416" });
  expect(junk.status === 400 &&
    !JSON.stringify(junk.data).includes("marker-416"),
    "junk keep_recent refuses 400 un-echoed");
  expect((await api(`/api/sessions/${compactSession}/compact-history?keep=0`,
    { method: "POST", body: "{}" })).status === 400,
    "compact query selector refuses 400");
  expect((await api(`/api/sessions/${compactSession}/compact-history`))
    .status === 405, "compact wrong method 405s");
  expect((await compact({}, { token: null })).status === 401,
    "compact without token 401s");
  await api(`/api/sessions/${compactSession}`,
    { method: "DELETE", body: JSON.stringify({ confirm: true }) });
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.session_compact_history === true &&
    settings.web_surface?.compact_keep_recent_default === 6,
    "settings name session compaction");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="compactsession"') &&
    shell.includes('id="compactrow"') &&
    shell.includes('id="compactconfirm"'),
    "served page carries Compact button and confirm row");
}

/* Round 417: library maintenance in the web UI.
 * Previews only here (apply shapes are Rust-tested):
 * compact-db and dedupe-archive dry runs change
 * nothing, junk refuses un-echoed. */
{
  const maint = async (body, opts = {}) => {
    const res = await api("/api/sessions/maintenance",
      { method: "POST", body: JSON.stringify(body), ...opts });
    return { status: res.status, data: await res.json().catch(() => ({})) };
  };
  const compactDb = await maint({ action: "compact-db" });
  expect(compactDb.status === 200 && compactDb.data.dry_run === true &&
    compactDb.data.reclaimed_bytes === null &&
    typeof compactDb.data.before?.database_bytes === "number",
    "web maintenance compact-db preview is a dry run");
  const dedupe = await maint({ action: "dedupe-archive" });
  expect(dedupe.status === 200 && dedupe.data.dry_run === true &&
    typeof dedupe.data.duplicate_groups === "number" &&
    Array.isArray(dedupe.data.candidates),
    "web maintenance dedupe preview is a dry run");
  const junk = await maint({ action: "marker-417" });
  expect(junk.status === 400 &&
    !JSON.stringify(junk.data).includes("marker-417"),
    "junk maintenance action refuses 400 un-echoed");
  const inapplicable = await maint({ action: "compact-db", days: 0 });
  expect(inapplicable.status === 400,
    "inapplicable maintenance days refuses 400");
  expect((await api("/api/sessions/maintenance?action=prune",
    { method: "POST", body: JSON.stringify({ action: "prune", days: 0 }) }))
    .status === 400, "maintenance query selector refuses 400");
  expect((await api("/api/sessions/maintenance")).status === 405,
    "maintenance wrong method 405s");
  expect((await maint({ action: "compact-db" }, { token: null }))
    .status === 401, "maintenance without token 401s");
  const settings = await (await api("/api/settings")).json();
  expect(settings.web_surface?.library_maintenance === true &&
    settings.web_surface?.maintenance_actions?.includes("prune"),
    "settings name library maintenance");
  const shell = await (await fetch(url + "/")).text();
  expect(shell.includes('id="maintenancebutton"') &&
    shell.includes('id="maintenancepanel"') &&
    shell.includes('id="maintenancepreview"') &&
    shell.includes('id="maintenanceconfirm"'),
    "served page carries Maintenance button and panel");
}

if (problems.length) {

  console.error("FAIL\n" + problems.map((p) => " - " + p).join("\n"));
  server.kill(); mock.close();
  process.exit(1);
}

/* Screenshot: the actual served web UI, token via fragment. */
const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(base)
      .filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells,
  "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean)
  .find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }

const out = join(root, "docs", "screenshots", "serve.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,900",
  "--virtual-time-budget=8000", "--screenshot=" + out,
  `${url}/#token=${token}`,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");

await api("/api/shutdown", { method: "POST", body: JSON.stringify({ confirm: true }) });
await new Promise((resolve) => server.on("exit", resolve));
mock.close();
console.log("ok   docs/screenshots/serve.png (" + Math.round(size / 1024) + " KiB)");
console.log("assertions: non-loopback refusal, 401s, loopback status, SSE turn +");
console.log("permission bridge, attach turn, run --attach --continue JSONL,");
console.log("run --attach --fork --variant high in the branch, fork/variant");
console.log("refusals, --file refusal, shell run untouched, ACP round trip +");
console.log("fresh-process session/load replay and prompt, ACP image block");
console.log("to the provider and replayed on load, ACP embedded resource");
console.log("inlined under its header, blob refusal, fresh-process");
console.log("session/resume with no replay and prompt, fresh-process");
console.log("session/list discovery with metadata only + strict refusals,");
console.log("session/close detach with the saved session kept + strict refusal,");
console.log("session/fork branch attached with no replay + prompt + strict refusal,");
console.log("read-only web diff (unstaged/staged/status, untracked contents");
console.log("withheld, ?path= refusal, 405/401, Diff button in the page),");
console.log("read-only web settings (allowlisted summary, key/base-URL");
console.log("withheld, ?section= refusal, 405/401, Settings button in the page),");
console.log("ACP additionalDirectories inside-folder accepted on new/resume,");
console.log("outside root + systemPrompt refused un-echoed/by name,");
console.log("read-only session search (body term + title phrase found,");
console.log("query-in-URL/unknown-field/bad-limit refusals, 405/401,");
console.log("search box in the page),");
console.log("read-only task list (honest empty, ?status=/edit-method/");
console.log("unknown-session refusals, 401, Tasks button in the page),");
console.log("read-only session usage (populated consistent totals,");
console.log("?model=/edit-method/unknown-session refusals, 401,");
console.log("Usage button in the page),");
console.log("read-only child list (stored @explore child as metadata only,");
console.log("project path/transcript withheld, ?agent=/edit-method/");
console.log("unknown-session refusals, 401, Children button in the page),");
console.log("read-only stored summary (honest empty, ?generate=/generate-");
console.log("method/unknown-session refusals, 401, Summary button in the page),");
console.log("read-only command list (fixture /review metadata only, body/path");
console.log("withheld, ?path=/edit-method/unknown-session refusals, 401,");
console.log("Commands button in the page),");
console.log("read-only tool list (fixture greet disabled metadata only,");
console.log("command/env/cwd/path withheld, ?enable=/run-method/");
console.log("unknown-session refusals, 401, Tools button in the page),");
console.log("read-only skill list (fixture release metadata only,");
console.log("body/resource/allowed-tools/path withheld, ?load=/load-method/");
console.log("unknown-session refusals, 401, Skills button in the page),");
console.log("session agent list (fixture reviewer metadata only,");
console.log("prompt/permission/path withheld, task flagged, default named,");
console.log("?prompt=/create-method/unknown-session refusals, 401,");
console.log("Agents button + picker refresh in the page),");
console.log("session MCP list (disabled fixture servers metadata only,");
console.log("url/command/env/header/denied withheld, ?connect=/connect-method/");
console.log("unknown-session refusals, 401, MCP button in the page),");
console.log("session LSP list (disabled/configured/custom/incomplete fixture");
console.log("servers metadata only, command/env/initialization withheld,");
console.log("detected flagged, ?run=/run-method/unknown-session refusals,");
console.log("401, LSP button in the page),");
console.log("session formatter list (on-by-user/disabled/configured/custom/");
console.log("incomplete fixture entries metadata only, program/args/env");
console.log("withheld, ?run=/run-method/unknown-session refusals, 401,");
console.log("Formatters button in the page),");
console.log("session hook list (project hooks disabled metadata only,");
console.log("command/path/error withheld, ?run=/?enable=/run-method/");
console.log("unknown-session refusals, 401, Hooks button in the page),");
console.log("session instruction list (user/project/configured fixture");
console.log("files metadata only, body/path/entry/error withheld,");
console.log("?show=/show-method/unknown-session refusals, 401,");
console.log("Instructions button in the page),");
console.log("session permission list (persisted/config/policy fixture");
console.log("metadata only, pattern/resource/path withheld,");
console.log("?check=/?allow=/check-method/unknown-session refusals, 401,");
console.log("Permissions button in the page),");
console.log("session memory list (user/project root+topic fixture");
console.log("files metadata only, body/path/error withheld,");
console.log("?show=/?search=/?add=/show-method/unknown-session");
console.log("refusals, 401, Memory button in the page),");
console.log("session worktree list (main + locked managed linked fixture");
console.log("checkouts metadata only, path/lock/dirty-name withheld,");
console.log("?create=/?remove=/?prune=/create-method/unknown-session");
console.log("refusals, 401, Worktrees button in the page),");
console.log("session provider list (configured acme + presets metadata only,");
console.log("base-URL/header withheld, default/small flagged, disabled named,");
console.log("?set=/?enable=/?key=/set-method/unknown-session refusals,");
console.log("401, Providers button in the page),");
console.log("session variant list (declared acme deep metadata only,");
console.log("stop/header/body withheld, reasoning names named,");
console.log("?apply=/?set=/?edit=/apply-method/unknown-session refusals,");
console.log("401, Variants button in the page),");
console.log("session config summary (effective fixture sections metadata only,");
console.log("shell/watcher/worktree/policy/warming withheld,");
console.log("?set=/?edit=/?apply=/set-method/unknown-session refusals,");
console.log("401, Config button in the page),");
console.log("library stats (fixed UTC slices aggregate fixture usage,");
console.log("attribution/path withheld, ?days=/?year=/?project=/edit-method");
console.log("refusals, 401, Stats button in the page),");
console.log("image attachments (web turn + attach --image reach the mock");
console.log("as image_url parts, malformed refuse un-echoed, 401,");
console.log("Attach button/chips in the page),");
console.log("session organisation (rename/pin/archive invariants,");
console.log("junk title un-echoed, 405/401, Rename/Pin/Archive");
console.log("buttons in the page),");
console.log("manual compaction (dry-run preview honest skip,");
console.log("confirm-on-skip replaces nothing, junk keep");
console.log("un-echoed, 405/401, Compact button/row in the page),");
console.log("library maintenance (compact-db/dedupe dry-run previews,");
console.log("junk/inapplicable/query refusals un-echoed, 405/401,");
console.log("Maintenance button/panel in the page),");
console.log("text-file attachments (web turn + attach --file reach the");
console.log("mock under the attached-context header, stored prompt");
console.log("clean, junk/binary refuse un-echoed, 401, Attach staging");
console.log("for text files in the page)");
