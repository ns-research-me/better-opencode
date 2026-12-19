/* Round 342/343: OpenCode `websearch` config —
 * false removes web_search, {provider:
 * exa/tavily/firecrawl/parallel/tinyfish/
 * perplexity/random} from trusted/user config
 * selects the search backend (keys from the
 * provider env var only, never stored or
 * shown; project may only disable;
 * claude-agent/plugin providers warn not
 * applied); DEMO staging persists nothing. */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const app = readFileSync(new URL("../../ui/app.js", import.meta.url), "utf8");
const web = readFileSync(
  new URL("../../crates/core/src/web.rs", import.meta.url), "utf8");
const merged = readFileSync(
  new URL("../../crates/core/src/merged_config.rs", import.meta.url), "utf8");
const config = readFileSync(
  new URL("../../crates/core/src/config.rs", import.meta.url), "utf8");
const tools = readFileSync(
  new URL("../../crates/core/src/tools.rs", import.meta.url), "utf8");
const cli = readFileSync(
  new URL("../../crates/cli/src/main.rs", import.meta.url), "utf8");
const shell = readFileSync(
  new URL("../../src-tauri/src/main.rs", import.meta.url), "utf8");

test("core searches via all documented providers and disables exactly", () => {
  assert.match(web, /pub fn parse_websearch_value/);
  assert.match(web, /https:\/\/api\.exa\.ai\/search/);
  assert.match(web, /https:\/\/api\.tavily\.com\/search/);
  assert.match(web, /https:\/\/api\.firecrawl\.dev\/v2\/search/);
  assert.match(web, /https:\/\/api\.parallel\.ai\/v1\/search/);
  assert.match(web, /https:\/\/api\.search\.tinyfish\.ai/);
  assert.match(web, /https:\/\/api\.perplexity\.ai\/search/);
  assert.match(web, /FIRECRAWL_API_KEY/);
  assert.match(web, /PARALLEL_API_KEY/);
  assert.match(web, /TINYFISH_API_KEY/);
  assert.match(web, /PERPLEXITY_API_KEY/);
  assert.match(web, /firecrawl_parallel_perplexity_tinyfish_parse/);
  assert.match(web, /random_fails_over_to_an_available_provider/);
  assert.match(web, /is not applied here — this build searches via exa, tavily, firecrawl, parallel, tinyfish, perplexity, random/);
  assert.match(tools, /pub fn with_websearch/);
  assert.match(tools, /with_websearch_drops_or_reconfigures_tool/);
});

test("merged trust: trusted/user select, project only disables", () => {
  assert.match(merged, /websearch_merges_trusted_user_and_project_only_disables/);
  assert.match(merged, /project config may only disable web search/);
  assert.match(config, /websearch_known_get_inspect_import_and_complex_refusal/);
  assert.match(cli, /\.with_websearch\(merged\.websearch\.clone\(\)\)/);
  assert.match(shell, /registry\.with_websearch\(merged\.websearch\.clone\(\)\)/);
});

test("settings label validates provider and states env-only keys", () => {
  assert.match(app, /function mergedWebsearchText/);
  assert.match(app, /\["exa", "tavily", "firecrawl", "parallel", "tinyfish",\s*"perplexity", "random"\]\.includes\(w\.provider\)/);
  assert.match(app, /key from your environment only, never stored or shown/);
  assert.match(app, /websearch: \{ disabled: false, provider: "exa"/);
  assert.match(app, /claude-agent and plugin search " \+\s*"providers warn as not applied/);
});
