#!/usr/bin/env node
/* Regenerate docs/screenshots/help.png from REAL `boc help`
 * output. Round 48: the full usage text passed 400 lines and
 * `boc sessions --help` was an error. Now `boc help <command>
 * [<subcommand>]` and exact-position `--help`/`-h`/`help`
 * after a command/subcommand render an excerpt of that same
 * usage text; a help word inside a prompt/title/query stays
 * literal, unknown topics refuse by name with a did-you-mean,
 * and shell completions offer the help words and topics.
 * This script asserts the shapes, the literal-tail rule, the
 * refusals, and that the bash completion really completes
 * help topics (sourced, COMP_WORDS simulated).
 * Usage: node scripts/screenshot-help.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-help-shot-"));
const lines = [];
const run = (label, args, expectFail, show = true) => {
  const r = spawnSync(boc, args, { encoding: "utf8", cwd: fixture });
  const out = ((r.stdout || "") + (r.stderr || "")).trim();
  if (show) lines.push(`$ boc ${args.join(" ")}`, out, `[exit ${r.status}]`, "");
  if (expectFail && r.status === 0) throw new Error(`${label}: expected refusal, got exit 0`);
  if (!expectFail && r.status !== 0) throw new Error(`${label}: expected success, got ${r.status}: ${out}`);
  return { out, stdout: r.stdout || "" };
};

/* Full text vs one topic: the size problem, measured. */
const full = run("full", ["--help"], false, false).stdout;
const sessions = run("sessions", ["help", "sessions"], false, false).stdout;
lines.push(`$ boc --help | wc -l`, `${full.trim().split("\n").length} lines`, "");
lines.push(`$ boc help sessions | wc -l`, `${sessions.trim().split("\n").length} lines`, "");
if (!sessions.includes("Subcommands:") || !sessions.includes("archive-stale")
    || sessions.includes("DRY RUN by default: shows exactly"))
  throw new Error("sessions help must index subcommands, not dump every form");
if (full.includes("{{")) throw new Error("format escapes leaked into usage text");

/* One subcommand in full, safety notes included; all three
 * spellings agree byte for byte. */
const del = run("delete", ["sessions", "delete", "--help"], false).stdout;
for (const form of [["help", "sessions", "delete"], ["sessions", "delete", "-h"]]) {
  if (run("delete-alt", form, false, false).stdout !== del)
    throw new Error(`${form.join(" ")} must render the same help`);
}
if (!del.includes("DRY RUN") || !del.includes("compact"))
  throw new Error("delete help must carry its safety notes");

/* Chat help carries the flag list and the verbatim rule. */
const chat = run("chat", ["chat", "--help"], false, false).stdout;
if (!chat.includes("[--yes]") || !chat.includes("verbatim"))
  throw new Error("chat help must carry flags + verbatim rule");
lines.push("$ boc chat --help  (flag list asserted, elided)",
           chat.trim().split("\n").slice(0, 4).join("\n"), "  ...", "");

/* Round 380: tui help names @ autocomplete. */
const tuiHelp = run("tui", ["help", "tui"], false, false).stdout;
if (!tuiHelp.includes("@ file/agent autocomplete"))
  throw new Error("tui help must name @ autocomplete");
/* Round 391: tui help names the attach picker. */
if (!tuiHelp.includes("/attach file picker"))
  throw new Error("tui help must name the attach picker");
/* Round 392: tui help names the MCP resource picker and
 * the explicit boc mcp resources listing. */
if (!tuiHelp.includes("Ctrl+R") || !tuiHelp.includes("/resources MCP resource"))
  throw new Error("tui help must name the MCP resource picker");
const mcpHelp = run("mcp", ["help", "mcp"], false, false).stdout;
if (!mcpHelp.includes("boc mcp resources [--json]"))
  throw new Error("mcp help must name boc mcp resources");

/* Round 382: tools show help names invocation context.
 * Round 389: it also names directory/worktree. */
const toolsHelp = run("tools", ["help", "tools", "show"], false, false).stdout;
if (!toolsHelp.includes("directory/worktree/")
    || !toolsHelp.includes("sessionID/messageID/callID")
    || !toolsHelp.includes("agent/abort")
    || !toolsHelp.includes("outside a worktree"))
  throw new Error("tools show help must name invocation context");

/* Round 383: acp help names session/resume. Round 384:
 * it also names session/list discovery. Round 385: it
 * also names session/close detach. Round 386: it also
 * names session/fork branching. Round 390: it also
 * names additionalDirectories inside the session
 * folder only. */
const acpHelp = run("acp", ["help", "acp"], false, false).stdout;
if (!acpHelp.includes("session/resume (reattach")
    || !acpHelp.includes("without replay")
    || !acpHelp.includes("session/list (discover")
    || !acpHelp.includes("stored sessions")
    || !acpHelp.includes("session/close (detach,")
    || !acpHelp.includes("saved session kept")
    || !acpHelp.includes("session/fork (branch a")
    || !acpHelp.includes("unchanged, no replay")
    || !acpHelp.includes("additionalDirectories")
    || !acpHelp.includes("inside the session")
    || !acpHelp.includes("folder only"))
  throw new Error("acp help must name session/resume + session/list + session/close + session/fork + additionalDirectories");
/* Round 387: webui help names the read-only Diff review;
 * round 388: and the read-only Settings view. */
const webuiHelp = run("webui", ["help", "webui"], false, false).stdout;
if (!webuiHelp.includes("read-only Diff review"))
  throw new Error("webui help must name the read-only Diff review");
if (!webuiHelp.includes("read-only Settings view"))
  throw new Error("webui help must name the read-only Settings view");
if (!webuiHelp.includes("sessions, search, chat, Fork"))
  throw new Error("webui help must name session search (round 393)");
if (!webuiHelp.includes("read-only Tasks list"))
  throw new Error("webui help must name the read-only Tasks list (round 394)");
if (!webuiHelp.includes("read-only Usage view"))
  throw new Error("webui help must name the read-only Usage view (round 395)");
if (!webuiHelp.includes("read-only Children list"))
  throw new Error("webui help must name the read-only Children list (round 396)");
if (!webuiHelp.includes("read-only Summary view"))
  throw new Error("webui help must name the read-only Summary view (round 397)");
if (!webuiHelp.includes("read-only Commands list"))
  throw new Error("webui help must name the read-only Commands list (round 398)");
if (!webuiHelp.includes("read-only Tools list"))
  throw new Error("webui help must name the read-only Tools list (round 399)");
if (!webuiHelp.includes("read-only Skills list"))
  throw new Error("webui help must name the read-only Skills list (round 400)");
if (!webuiHelp.includes("read-only Agents list"))
  throw new Error("webui help must name the read-only Agents list (round 401)");
if (!webuiHelp.includes("read-only MCP list"))
  throw new Error("webui help must name the read-only MCP list (round 402)");
if (!webuiHelp.includes("read-only LSP list"))
  throw new Error("webui help must name the read-only LSP list (round 403)");
if (!webuiHelp.includes("read-only Formatters list"))
  throw new Error("webui help must name the read-only Formatters list (round 404)");
if (!webuiHelp.includes("read-only Hooks list"))
  throw new Error("webui help must name the read-only Hooks list (round 405)");
if (!webuiHelp.includes("read-only Instructions list"))
  throw new Error("webui help must name the read-only Instructions list (round 406)");
if (!webuiHelp.includes("read-only Permissions list"))
  throw new Error("webui help must name the read-only Permissions list (round 407)");
if (!webuiHelp.includes("read-only Memory list"))
  throw new Error("webui help must name the read-only Memory list (round 408)");
if (!webuiHelp.includes("read-only Worktrees list"))
  throw new Error("webui help must name the read-only Worktrees list (round 409)");
if (!webuiHelp.includes("text-file attachments"))
  throw new Error("webui help must name text-file attachments (round 418)");
const attachHelp = run("attach", ["help", "attach"], false, false).stdout;
if (!attachHelp.includes("[--file <path>]...") ||
    !attachHelp.includes("--file\n") && !attachHelp.includes("attaches a local text file"))
  throw new Error("attach help must name --file text attachments (round 418)");

/* A help word in a literal tail is not help: this dispatches
 * to chat and refuses on the unknown preset, prompt intact. */
const literal = run("literal", ["chat", "nope-preset", "some-model", "explain", "--help"], true);
if (literal.out.includes("boc chat —")) throw new Error("prompt --help must stay literal");

/* Unknown topics refuse by name, with a did-you-mean. */
run("typo-topic", ["help", "sesions"], true);
run("typo-sub", ["help", "sessions", "delet"], true);
run("no-subs", ["help", "chat", "bogus"], true);

/* Bash completion knows the help words and topics. */
const bashScript = join(fixture, "boc.bash");
writeFileSync(bashScript, run("bash-script", ["completions", "bash"], false, false).stdout);
const sim = spawnSync("bash", ["-c", `
source ${JSON.stringify(bashScript)}
COMP_WORDS=(boc help ses); COMP_CWORD=2; _boc; echo "boc help ses<TAB> -> \${COMPREPLY[*]}"
COMP_WORDS=(boc help sessions de); COMP_CWORD=3; _boc; echo "boc help sessions de<TAB> -> \${COMPREPLY[*]}"
COMP_WORDS=(boc sessions delete --h); COMP_CWORD=3; _boc; echo "boc sessions delete --h<TAB> -> \${COMPREPLY[*]}"
`], { encoding: "utf8" });
if (sim.status !== 0) throw new Error("bash completion simulation failed: " + sim.stderr);
for (const needle of ["boc help ses<TAB> -> sessions",
                      "boc help sessions de<TAB> -> delete dedupe",
                      "boc sessions delete --h<TAB> -> --help"]) {
  if (!sim.stdout.includes(needle)) throw new Error(`simulation missing ${needle}:\n${sim.stdout}`);
}
lines.push("# bash script sourced, Tab simulated (asserted):", sim.stdout.trim(), "");

const shown = lines.join("\n");
for (const needle of ["lines", "DRY RUN", "did you mean `boc help sessions`",
                      "has no subcommands", "boc help ses<TAB> -> sessions"]) {
  if (!shown.includes(needle)) { console.error(`missing ${JSON.stringify(needle)}\n${shown}`); process.exit(1); }
}
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Per-command help (boc help)</h1>
<p>Real CLI output: boc help &lt;command&gt; [&lt;subcommand&gt;] and exact-position --help after a command/subcommand excerpt the same usage text boc --help prints — one source, every topic pinned by a unit test. A --help inside a chat prompt stays literal; unknown topics refuse by name. Bash completion offers the help topics, simulated below.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "help.html");
writeFileSync(page, html);
const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(base).filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells, "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "help.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1900",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/help.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
