/* Round 157 provider key status by typing: /connect
 * could open a provider's key field but not report
 * presence — asking which providers already have a
 * usable key meant opening Settings (which reloads
 * every section and rebuilds the key fields, discarding
 * typed-but-unsaved keys) and reading saved badges by
 * eye, and mid-turn it refused to queue. Now /connect
 * status (also report) asks the local backend for key
 * presence only (list_api_key_status provider ids, plus
 * get_custom_provider booleans for the custom endpoint
 * the named list does not cover) and reports provider
 * names, opening/contacting/changing nothing; a key
 * value is never returned, typed-but-unsaved fields are
 * counted by presence only and left in place, presence
 * is not proof a provider will accept the key, and an
 * older shell reports unavailable, not no key saved.
 * Status acts immediately mid-turn; bare and a
 * provider/mcp name wait. Parser, status text and
 * runner exercised for real (stubbed backend); wiring
 * is static contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM — missing
 * webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const html = read("ui/index.html");
const shots = read("scripts/screenshots.mjs");

/* Provider table + parser + status + runner (the harness
 * stubs invoke/openConnectProvider and the state the
 * runner reads). */
const providersSrc = app.slice(
  app.indexOf("const PROVIDERS_FOR_KEYS"),
  app.indexOf("function esc("));
const helperSrc = app.slice(
  app.indexOf("function parseConnectSlash"),
  app.indexOf("/* Open the field /connect named"));

function harness(opts = {}) {
  const state = { caps: {} };
  const toasts = [];
  const calls = [];
  let opened = 0;
  const invoke = async (cmd) => {
    calls.push(cmd);
    if (cmd === "list_api_key_status") {
      if (opts.listError) throw opts.listError;
      return opts.configured ?? ["inferway", "experiential-labs"];
    }
    if (cmd === "get_custom_provider") {
      if (opts.customError) throw opts.customError;
      return opts.custom ?? {
        configured: true, has_api_key: true,
        base_url: "https://example.invalid/v1",
        model: "mock-model",
      };
    }
    throw new Error("unexpected invoke " + cmd);
  };
  const make = new Function("toast", "DEMO", "state", "invoke",
    "unsavedKeyFieldCount", "openConnectProvider",
    "isUnknownCommand", "errText",
    providersSrc + helperSrc +
    "\nreturn { parseConnectSlash, connectStatusText," +
    " runConnectSlash };");
  const api = make(
    (msg) => toasts.push(msg), false, state, invoke,
    () => opts.unsaved ?? 0,
    async () => { opened++; },
    (err, cmd) => String(err && err.message || err)
      .toLowerCase().includes(cmd),
    (err) => err && err.message ? err.message : String(err));
  return { ...api, state, toasts, calls,
    opened: () => opened };
}

test("status/report are verbs; providers still resolve", () => {
  const h = harness();
  for (const arg of ["status", "STATUS", "report"]) {
    assert.equal(h.parseConnectSlash(arg).action, "status", arg);
  }
  assert.equal(h.parseConnectSlash("").provider, null);
  assert.equal(h.parseConnectSlash("experiential labs").provider,
    "experiential-labs");
  assert.equal(h.parseConnectSlash("mcp").provider, "mcp");
  assert.equal(h.parseConnectSlash("custom").provider, "custom");
});

test("unknown word refuses unrepeated, checks/opens nothing", async () => {
  const h = harness();
  for (const arg of ["nope-provider", "status please",
                     "sk-fakefakefake"]) {
    const err = h.parseConnectSlash(arg).error;
    assert.match(err, /does not know that provider/);
    assert.match(err, /\[status\|opencode-zen\|/);
    assert.match(err, /Nothing was opened, checked or sent/);
    assert.ok(!err.includes(arg),
      "argument must not be echoed: " + arg);
  }
  assert.equal(await h.runConnectSlash("nope-provider"), false);
  assert.deepEqual(h.calls, []);
  assert.equal(h.opened(), 0);
});

test("status text: presence by name, custom, unsaved, scope", () => {
  const h = harness();
  const text = h.connectStatusText({
    configured: ["inferway", "experiential-labs"],
    custom: { configured: true, hasKey: true },
    unsavedKeys: 1, demo: true,
  });
  assert.match(text,
    /^Providers: 2 of 5 named providers have a usable key \(Inferway, Experiential Labs\)/);
  assert.match(text,
    /no usable key found for OpenCode Zen, UncensoredLabs, OpenRouter/);
  assert.match(text,
    /Custom endpoint: configured, with a usable key/);
  assert.match(text, /named list does not cover the custom/);
  assert.match(text,
    /1 API-key field holds typed-but-unsaved text \(counted by presence only, never repeated\)/);
  assert.match(text, /not a usable key until Save keys/);
  assert.match(text, /left it exactly where it is/);
  assert.match(text, /no key value was read back or repeated/);
  assert.match(text, /not proof the provider will accept it/);
  assert.match(text,
    /it opened nothing, contacted no provider and changed nothing/);
  assert.match(text, /DEMO: mock key presence, nothing persists/);
  const all = h.connectStatusText({
    configured: ["opencode-zen", "inferway", "uncensoredlabs",
      "experiential-labs", "openrouter"],
    custom: { configured: false, hasKey: false },
    unsavedKeys: 0, demo: false,
  });
  assert.match(all, /5 of 5 named providers/);
  assert.match(all, /every named provider has one/);
  assert.match(all, /Custom endpoint: not configured\./);
  assert.match(all, /No API-key field holds typed-but-unsaved/);
});

test("unavailable/failed are not no-key-saved", () => {
  const h = harness();
  const unavailable = h.connectStatusText({
    configured: null, unavailable: true,
    custom: null, customUnavailable: true,
    unsavedKeys: 0, demo: false,
  });
  assert.match(unavailable, /no list_api_key_status command/);
  assert.match(unavailable, /not proof no key is saved/);
  assert.match(unavailable, /no get_custom_provider command/);
  assert.match(unavailable,
    /not proof no endpoint or key is saved/);
  const failed = h.connectStatusText({
    configured: null, unavailable: false,
    custom: null, customUnavailable: false,
    unsavedKeys: 0, demo: false,
  });
  assert.match(failed, /could not be checked just now/);
  assert.match(failed, /not proof no key is saved/);
  const savedNoEndpoint = h.connectStatusText({
    configured: [],
    custom: { configured: false, hasKey: true },
    unsavedKeys: 0, demo: false,
  });
  assert.match(savedNoEndpoint, /0 of 5 named providers/);
  assert.match(savedNoEndpoint,
    /a key is saved, but no endpoint is set/);
});

test("runner: status queries presence only, opens nothing", async () => {
  const h = harness({ unsaved: 1 });
  assert.equal(await h.runConnectSlash("status"), true);
  assert.deepEqual(h.calls,
    ["list_api_key_status", "get_custom_provider"]);
  assert.equal(h.opened(), 0);
  assert.equal(h.state.caps.apiKeyStatus, true);
  assert.equal(h.state.caps.customProvider, true);
  assert.match(h.toasts.at(-1), /^Providers: 2 of 5/);
  /* The custom DTO's URL/model are never report inputs. */
  assert.ok(!h.toasts.at(-1).includes("example.invalid"));
  assert.ok(!h.toasts.at(-1).includes("mock-model"));
  assert.equal(await h.runConnectSlash("report"), true);
  assert.match(h.toasts.at(-1), /^Providers: 2 of 5/);
});

test("runner: older shell unavailable; provider form opens", async () => {
  const h = harness({
    listError: new Error("unknown command list_api_key_status"),
    customError: new Error("unknown command get_custom_provider"),
  });
  assert.equal(await h.runConnectSlash("status"), true);
  assert.equal(h.state.caps.apiKeyStatus, false);
  assert.equal(h.state.caps.customProvider, false);
  assert.match(h.toasts.at(-1), /no list_api_key_status command/);
  assert.match(h.toasts.at(-1), /not proof no key is saved/);
  assert.equal(h.opened(), 0);
  const h2 = harness();
  assert.equal(await h2.runConnectSlash("inferway"), true);
  assert.equal(h2.opened(), 1);
  assert.deepEqual(h2.calls, []);
  assert.equal(await h2.runConnectSlash(""), true);
  assert.equal(h2.opened(), 2);
});

test("mid-turn, palette, autocomplete, shortcuts, DEMO wiring", () => {
  assert.match(app,
    /Round 157: \/connect status acts immediately mid-turn/);
  assert.match(app, /const connectMatch =/);
  assert.match(app,
    /runConnectSlash\(connectMatch\[2\] \|\| ""\)/);
  /* Custom Markdown /connect wins and queues verbatim. */
  assert.match(app,
    /cmd\.name\.toLowerCase\(\) === "connect"\)\) \{/);
  assert.match(app, /opens " \+\s*\(parsed\.provider === "mcp"/);
  assert.match(app,
    /connect: "Connect a provider \\u2014 status, or a provider name \(or mcp; status works mid-turn\)"/);
  assert.match(app,
    /add\("action", "Provider key status \(presence only\)",\s*"\/connect status", \(\) => runConnectSlash\("status"\)/);
  assert.match(app, /case "connect": \{/);
  assert.match(app, /runConnectSlash\(rest\)/);
  assert.match(html,
    /<kbd>\/connect \[status\|provider\]<\/kbd>/);
  assert.match(html, /key presence only<\/strong>/);
  assert.match(html, /not proof<\/strong> the provider/);
  assert.match(html,
    /immediately mid-turn<\/strong> like <kbd>\/usage status<\/kbd>/);
  assert.match(html, /\/connect status, \/model status\/switch and \/variant status\/level and \/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
  assert.match(app, /scene === "connect-status"/);
  assert.match(app, /queueSubmit\("\/connect status"\)/);
  assert.match(app, /queueSubmit\("\/connect inferway"\)/);
  assert.match(shots,
    /"settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
