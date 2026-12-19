/* Round 268 desktop Models.dev catalog browsing:
 * CLI browsing landed round 267, but the desktop
 * picker/modal had no catalog at all, so discovering
 * a provider/model outside the presets meant leaving
 * the app. Now a catalog modal (palette, /catalog)
 * browses read-only — opening/searching fetches
 * nothing, only the explicit Fetch button invokes
 * the shell, no key/config is sent, nothing is
 * installed or auto-configured. Parser, status,
 * runner and the DEMO mirror exercised for real
 * (stubbed DOM); wiring is static contract; the
 * DEMO scene exercises the real handler in
 * check-ui.mjs. Shell still uncompiled on this VM
 * (missing webkit2gtk/gtk) — core view is cargo-
 * tested. Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const html = read("ui/index.html");
const i18n = read("ui/i18n.js");
const shell = read("src-tauri/src/main.rs");
const core = read("crates/core/src/catalog.rs");

const helperSrc = app.slice(app.indexOf("const DEMO_CATALOG"),
  app.indexOf("/* The one way into the catalog modal"));

function harness() {
  const modal = { hidden: true };
  const toasts = [];
  const opened = [];
  const state = { modelsCatalog: null };
  const make = new Function("$", "toast", "DEMO", "state",
    "openModelsCatalog", "closeModal",
    helperSrc +
    "\nreturn { parseCatalogSlash, catalogStatusText, " +
    "runCatalogSlash, demoModelsCatalog };");
  const api = make(
    () => modal,
    (msg) => toasts.push(msg), true, state,
    (search) => { opened.push(search); modal.hidden = false; },
    () => { modal.hidden = true; });
  return { ...api, modal, toasts, opened, state };
}

test("bare/show open, status/hide are verbs, search fills only", () => {
  const h = harness();
  assert.deepEqual(h.parseCatalogSlash(""),
    { action: "open", search: null });
  assert.deepEqual(h.parseCatalogSlash("deepseek"),
    { action: "open", search: "deepseek" });
  assert.deepEqual(h.parseCatalogSlash("-- status"),
    { action: "open", search: "status" });
  assert.deepEqual(h.parseCatalogSlash("status please"),
    { action: "open", search: "status please" });
  for (const arg of ["status", "STATUS", "report"]) {
    assert.equal(h.parseCatalogSlash(arg).action, "status");
  }
  for (const arg of ["show", "open"]) {
    assert.equal(h.parseCatalogSlash(arg).action, "show");
  }
  for (const arg of ["hide", "close"]) {
    assert.equal(h.parseCatalogSlash(arg).action, "hide");
  }
});

test("invalid searches refuse unrepeated and open nothing", async () => {
  const h = harness();
  for (const arg of ["--", "---", "x".repeat(101)]) {
    assert.ok(h.parseCatalogSlash(arg).error, arg.slice(0, 12));
    assert.equal(await h.runCatalogSlash(arg), false);
  }
  assert.equal(h.modal.hidden, true);
  assert.deepEqual(h.opened, []);
  assert.ok(h.toasts.every((t) => t.toLowerCase().includes("nothing was")));
});

test("status reports never-fetched honestly, then the fetched view", async () => {
  const h = harness();
  await h.runCatalogSlash("status");
  assert.match(h.toasts.at(-1), /nothing has been fetched yet/);
  assert.match(h.toasts.at(-1), /not proof the catalog is empty/);
  assert.match(h.toasts.at(-1), /only the Fetch button/);
  h.state.modelsCatalog = h.demoModelsCatalog({ search: "deepseek" });
  await h.runCatalogSlash("status");
  assert.match(h.toasts.at(-1), /2 providers, 3 matching models/);
  assert.match(h.toasts.at(-1), /nothing was opened, closed, fetched/);
  assert.ok(!h.toasts.at(-1).includes("deepseek-chat"),
    "status repeats no model/search detail");
});

test("show/search open without fetching; hide changes nothing", async () => {
  const h = harness();
  await h.runCatalogSlash("deepseek");
  assert.deepEqual(h.opened, ["deepseek"]);
  assert.equal(h.state.modelsCatalog, null, "opening fetched nothing");
  assert.match(h.toasts.at(-1), /nothing was fetched yet/);
  await h.runCatalogSlash("hide");
  assert.equal(h.modal.hidden, true);
  assert.match(h.toasts.at(-1), /fetches and changes nothing/);
  await h.runCatalogSlash("hide");
  assert.match(h.toasts.at(-1), /already hidden/);
});

test("DEMO mirror: index, search, $0-only, configured/disabled marks", () => {
  const h = harness();
  const index = h.demoModelsCatalog({});
  assert.equal(index.shows_models, false);
  assert.equal(index.provider_count, 3);
  assert.ok(index.providers.every((p) => p.models.length === 0));
  const found = h.demoModelsCatalog({ search: "deepseek" });
  assert.equal(found.shows_models, true);
  assert.equal(found.total_models, 3);
  const free = h.demoModelsCatalog({ freeOnly: true });
  assert.equal(free.total_models, 2);
  assert.ok(free.providers.every((p) =>
    p.models.every((m) => m.catalog_free)));
  const exp = index.providers.find((p) => p.id === "experiential-labs");
  assert.equal(exp.configured_here, true);
  const disabled = index.providers.find((p) => p.id === "acme-disabled");
  assert.equal(disabled.enabled_here, false);
  assert.match(index.note, /nothing was fetched/);
});

test("modal copy states explicit fetch and no auto-configure", () => {
  assert.ok(html.includes('id="catalog-modal"'));
  assert.ok(html.includes('id="catalog-fetch"'));
  assert.ok(html.includes("Nothing is fetched until you press Fetch catalog"));
  assert.ok(html.includes("sends no API key and no config"));
  assert.ok(html.includes("installs and configures nothing"));
  assert.ok(html.includes("/catalog [status|show|hide|close|search]"));
  for (const key of ["catalogTitle", "catalogSub", "catalogFetch",
    "catalogSearchPh", "catalogFreeOnly"]) {
    assert.equal(i18n.split(key + ":").length - 1, 2, key + " en+ar");
  }
});

test("opening fetches nothing; only Fetch invokes the shell", () => {
  const open = app.slice(app.indexOf("function openModelsCatalog"),
    app.indexOf("/* The explicit fetch"));
  assert.ok(!open.includes("invoke("), "open must not fetch");
  assert.ok(!open.includes("fetchModelsCatalog()"));
  const fetch = app.slice(app.indexOf("async function fetchModelsCatalog"),
    app.indexOf("function catalogPriceText"));
  assert.ok(fetch.includes('invoke("browse_models_catalog"'));
  assert.ok(fetch.includes("already in progress"));
  assert.ok(fetch.includes("no Models.dev catalog"));
  assert.ok(app.includes('case "browse_models_catalog":'));
  assert.ok(app.includes('"catalog",'));
  assert.ok(app.includes("Browse Models.dev catalog"));
  assert.ok(app.includes('scene === "models-catalog"'));
  /* Remote strings render escaped, never raw. */
  const card = app.slice(app.indexOf("function catalogProviderCard"),
    app.indexOf("function renderModelsCatalog"));
  assert.ok(card.includes("esc(entry.name)"));
  assert.ok(card.includes("esc(m.id)"));
  assert.ok(!card.includes("+ entry.name +"));
});

test("shell validates before fetch and marks merged config", () => {
  const cmd = shell.slice(shell.indexOf("async fn browse_models_catalog"),
    shell.indexOf("// ------------------------------------------------------------------ sessions"));
  assert.ok(cmd.indexOf("validate_catalog_query") <
    cmd.indexOf("fetch_catalog()"), "validate before network");
  assert.ok(cmd.includes("effective_merged"));
  assert.ok(cmd.includes("resolved_providers(&merged.config)"));
  assert.ok(cmd.includes("provider_enabled(&entry.id)"));
  assert.ok(shell.includes("browse_models_catalog,\n"));
  assert.ok(core.includes("pub fn catalog_view("));
  assert.ok(core.includes("MAX_CATALOG_VIEW_MODELS"));
  assert.ok(core.includes("nothing was installed or configured"));
});
