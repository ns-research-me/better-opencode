/* UI tests that need no browser: the shipped i18n dictionaries,
 * index.html's data-i18n coverage, accessibility hooks, and theme
 * contrast ratios. Run: node --test tests/ui/i18n.test.mjs
 * (Headless-browser behaviour is scripts/check-ui.mjs.) */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const require = createRequire(import.meta.url);
const i18n = require(join(root, "ui", "i18n.js"));
const html = readFileSync(join(root, "ui", "index.html"), "utf8");
const css = readFileSync(join(root, "ui", "styles.css"), "utf8");
const app = readFileSync(join(root, "ui", "app.js"), "utf8");
const themeInit = readFileSync(join(root, "ui", "theme-init.js"), "utf8");

test("en/ar dictionaries have identical, non-empty keys", () => {
  const en = Object.keys(i18n.STRINGS.en).sort();
  const ar = Object.keys(i18n.STRINGS.ar).sort();
  assert.deepEqual(ar, en);
  assert.ok(en.length >= 100, `expected a real chrome dictionary, got ${en.length}`);
  for (const locale of i18n.LOCALES) {
    for (const [key, value] of Object.entries(i18n.STRINGS[locale])) {
      assert.equal(typeof value, "string", `${locale}.${key}`);
      assert.ok(value.trim().length > 0, `${locale}.${key} is empty`);
    }
  }
});

test("Arabic strings actually contain Arabic (no English placeholders)", () => {
  /* Brand/technical tokens may stay Latin inside a string, but a
   * value with no Arabic script at all is an untranslated stub.
   * The one deliberate exception is the language's own name. */
  for (const [key, value] of Object.entries(i18n.STRINGS.ar)) {
    if (key === "english") continue;
    assert.match(value, /[\u0600-\u06FF]/, `ar.${key} has no Arabic: ${value}`);
  }
});

test("t() interpolates, falls back to English, then to the key", () => {
  assert.equal(i18n.t("en", "obStepOf", { n: 2, total: 4 }), "Step 2 of 4");
  assert.match(i18n.t("ar", "obStepOf", { n: 2, total: 4 }), /2.*4/);
  assert.equal(i18n.t("xx", "send"), "Send");
  assert.equal(i18n.t("ar", "no-such-key"), "no-such-key");
  assert.equal(i18n.dirFor("ar"), "rtl");
  assert.equal(i18n.dirFor("en"), "ltr");
  assert.ok(i18n.isLocale("ar") && !i18n.isLocale("fr"));
});

test("every data-i18n key in index.html exists in both dictionaries", () => {
  const keys = new Set();
  for (const m of html.matchAll(/data-i18n="([^"]+)"/g)) keys.add(m[1]);
  for (const m of html.matchAll(/data-i18n-attr="([^"]+)"/g)) {
    for (const pair of m[1].split(";")) keys.add(pair.split(":")[1].trim());
  }
  assert.ok(keys.size >= 100, `only ${keys.size} annotated keys`);
  for (const key of keys) {
    assert.ok(key in i18n.STRINGS.en, `missing en.${key}`);
    assert.ok(key in i18n.STRINGS.ar, `missing ar.${key}`);
  }
  /* And every t("...") call in app.js resolves too. */
  for (const m of app.matchAll(/\bt\("([A-Za-z0-9]+)"/g)) {
    assert.ok(m[1] in i18n.STRINGS.en, `app.js t("${m[1]}") missing`);
  }
});

test("locale is resolved before first paint (lang + dir)", () => {
  assert.match(themeInit, /boc\.locale/);
  assert.match(themeInit, /documentElement\.lang/);
  assert.match(themeInit, /documentElement\.dir/);
  assert.match(html, /<script src="i18n\.js"><\/script>/);
});

test("accessibility hooks: skip link, announcer, modal stack, trap", () => {
  assert.match(html, /class="skip-link" href="#composer-input"/);
  assert.match(html, /id="sr-announcer"[^>]*aria-live="polite"/);
  /* Streaming transcript must not flood a screen reader. */
  assert.match(html, /id="messages" role="log" aria-live="off"/);
  assert.match(app, /function openModal\(/);
  assert.match(app, /function closeModal\(/);
  assert.match(app, /modalStack/);
  assert.match(app, /app\.inert = modalStack\.length > 0/);
  /* Composer combobox wiring for the @file listbox. */
  assert.match(html, /aria-haspopup="listbox" aria-expanded="false" aria-controls="mention-menu"/);
  assert.match(app, /aria-activedescendant/);
  /* Icon-only buttons carry an accessible name. */
  for (const m of html.matchAll(/<button[^>]*>×<\/button>/g)) {
    assert.match(m[0], /aria-label=/, m[0]);
  }
  /* The old malformed attribute must not come back. */
  assert.doesNotMatch(html, /hiddentitle/);
});

test("onboarding wizard markup: 4 steps, labelled dialog, real actions", () => {
  assert.match(html, /id="onboarding-modal"/);
  assert.equal((html.match(/data-ob-step="/g) || []).length, 4);
  assert.match(html, /role="dialog" aria-modal="true" aria-labelledby="onboarding-title"/);
  for (const id of ["onboarding-back", "onboarding-next", "onboarding-skip",
                    "ob-save-key", "ob-pick-project", "ob-finish", "ob-finish-mcp"]) {
    assert.ok(html.includes(`id="${id}"`), `missing #${id}`);
  }
  /* Key saving goes through the backend command, never storage. */
  assert.match(app, /invoke\("set_api_key",\s*\n?\s*\{ provider: \$\("ob-provider"\)\.value, key \}\)/);
  assert.match(app, /boc\.onboarded/);
});

test("RTL: logical properties, code surfaces pinned LTR", () => {
  assert.doesNotMatch(css, /margin-left:|margin-right:|border-left:|border-right:/);
  assert.match(css, /\.diff-body, #terminal-outputs/);
  assert.match(css, /direction: ltr/);
  assert.match(css, /\[dir="rtl"\] \.tool-card/);
  assert.match(css, /prefers-reduced-motion: reduce/);
  assert.match(css, /forced-colors: active/);
});

/* WCAG contrast for the text/background pairs the chrome actually
 * uses, in both themes. 4.5:1 for normal text. */
function vars(block) {
  const out = {};
  for (const m of block.matchAll(/(--[\w-]+):\s*(#[0-9a-fA-F]{6});/g)) out[m[1]] = m[2];
  return out;
}
function luminance(hex) {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
}
function ratio(a, b) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}
test("theme text contrast >= 4.5:1 (both themes)", () => {
  const dark = vars(css.split(':root[data-theme="light"]')[0]);
  const light = { ...dark, ...vars(css.split(':root[data-theme="light"]')[1].split("}")[0]) };
  const pairs = [
    ["--text", "--bg"], ["--text", "--panel"], ["--text", "--panel-2"],
    ["--muted", "--bg"], ["--muted", "--panel"], ["--muted", "--panel-2"],
    ["--faint", "--panel"], ["--accent", "--panel"],
    ["--green", "--panel"], ["--red", "--panel"], ["--amber", "--panel"],
    /* Round 197: primary actions carry the single blue accent
     * (near-black in light theme). */
    ["--primary-text", "--primary-bg"], ["--on-accent", "--accent"],
    ["--demo-text", "--demo-bg"],
    ["--error-text", "--panel"], ["--line-number", "--panel"],
  ];
  for (const [name, theme] of [["dark", dark], ["light", light]]) {
    for (const [fg, bg] of pairs) {
      const r = ratio(theme[fg], theme[bg]);
      assert.ok(r >= 4.5, `${name} ${fg} on ${bg} is ${r.toFixed(2)}:1`);
    }
  }
});
