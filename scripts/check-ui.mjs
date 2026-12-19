#!/usr/bin/env node
/* Headless-browser smoke check for the DEMO UI (no backend): loads
 * ui/index.html in Chromium with ?scene= deep links and asserts the
 * rendered DOM — onboarding auto-open, Arabic RTL, scene isolation.
 * Usage: node scripts/check-ui.mjs   (CHROME_BIN overrides the binary)
 * Exits non-zero on the first failed assertion. This checks the
 * browser/DEMO path only; the Tauri shell is not exercised here. */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
/* Playwright's headless shell (if installed) is the most reliable
 * headless binary; then whatever Chromium is on PATH. */
const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(base)
      .filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const candidates = [process.env.CHROME_BIN, ...playwrightShells,
  "google-chrome", "chromium", "chromium-browser"].filter(Boolean);
const chrome = candidates.find((c) => c.includes("/") ? existsSync(c) : true);
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }

function dumpDom(query) {
  const profile = mkdtempSync(join(tmpdir(), "boc-check-"));
  const url = "file://" + join(root, "ui", "index.html") + query;
  return execFileSync(chrome, [
    "--headless=new", "--disable-gpu", "--no-sandbox",
    "--user-data-dir=" + profile,
    "--virtual-time-budget=6000", "--dump-dom", url,
  ], { encoding: "utf8", timeout: 60000 });
}
let failures = 0;
function check(name, dom, needle, shouldContain = true) {
  const ok = dom.includes(needle) === shouldContain;
  console.log((ok ? "ok   " : "FAIL ") + name);
  if (!ok) { failures++; console.log("     expected " + (shouldContain ? "" : "absence of ") + JSON.stringify(needle)); }
}

/* First run (fresh profile, no scene): wizard auto-opens. */
let dom = dumpDom("");
check("first run opens onboarding", dom, 'id="onboarding-modal"');
check("onboarding visible (no hidden attr)", dom, 'id="onboarding-modal" hidden', false);
check("onboarding step label", dom, "Step 1 of 4");
check("skip link present", dom, "Skip to the message box");

/* A screenshot scene must not be blocked by the wizard. */
dom = dumpDom("?scene=chat");
check("scene suppresses onboarding", dom, 'id="onboarding-modal" hidden');
check("chat scene is DEMO-labelled", dom, "DEMO");

/* Round 84 design audit: model + Plan/Build under the prompt,
 * Ctrl+P documented, short hint (DEMO scene, rendered DOM). */
check("composer placeholder is short", dom, "Ask anything");
check("hint documents Ctrl+P", dom, "Ctrl+P palette");
check("hint documents !shell (round 86)", dom, "!shell");
check("model picker after composer input",
  String(dom.indexOf('id="composer-input"') < dom.indexOf('id="model-select"')), "true");
check("sessions before worktrees in sidebar",
  String(dom.indexOf('id="session-list"') < dom.indexOf('id="worktree-box"')), "true");

dom = dumpDom("?scene=onboarding");
check("onboarding scene step 1", dom, "Step 1 of 4");
check("onboarding welcome", dom, "Welcome");

dom = dumpDom("?scene=arabic");
check("arabic sets lang", dom, 'lang="ar"');
check("arabic sets dir=rtl", dom, 'dir="rtl"');
check("arabic chrome translated", dom, "جلسة جديدة");
check("arabic send button", dom, "إرسال");

dom = dumpDom("?scene=arabic-onboarding");
check("arabic onboarding rtl", dom, 'dir="rtl"');
check("arabic onboarding welcome", dom, "مرحبًا");
check("arabic onboarding step label", dom, "الخطوة 1 من 4");

/* Round 15: voice stub + desktop settings, honestly labelled. */
dom = dumpDom("?scene=voice");
check("voice stub button labelled", dom, "Voice (stub)");
check("voice stub toast is honest", dom, "no microphone is accessed");

dom = dumpDom("?scene=desktop");
check("desktop settings heading", dom, "Desktop: notifications, tray");
check("notify opt-in present", dom, 'id="notify-turn-complete"');
check("close-to-tray toggle present", dom, 'id="close-to-tray"');
check("desktop DEMO tray honesty", dom, "no tray icon in a browser tab");
check("voice stub explained in settings", dom, "Voice input is a stub");

/* Round 22: session fork scene (DEMO-simulated, labelled). */
dom = dumpDom("?scene=fork");
check("fork scene shows forked session", dom, "Parser test fix (fork)");
check("fork scene keeps original", dom, ">Parser test fix<");
check("fork toast is honest DEMO", dom, "DEMO: forked (simulated");
check("fork button labelled", dom, "Fork session Parser test fix");

/* Round 24: permission-rules scene (DEMO-simulated, labelled). */
dom = dumpDom("?scene=permissions");
check("permissions heading", dom, "Permission rules");
check("custom rule shown", dom, "cargo test");
check("custom count badge", dom, "2 custom (DEMO)");
check("remove buttons labelled", dom, "Remove rule allow bash");
check("demo honesty", dom, "DEMO: simulated, nothing is persisted");

/* Round 28: pin/archive scene (DEMO-simulated, labelled). */
dom = dumpDom("?scene=pin-archive");
check("pin-archive shows pinned badge", dom, "pinned");
check("pin-archive shows archived badge", dom, "archived");
check("archived toggle expanded with count", dom, "Hide archived (1)");
check("pin button labelled", dom, "Unpin session Add MCP one-click connect");
check("archive button labelled", dom, "Unarchive session parser experiment");
check("pin-archive toast is honest DEMO", dom, "DEMO: archived (simulated");

/* Round 87: thinking scene (DEMO mock reasoning, labelled). */
dom = dumpDom("?scene=thinking");
check("thinking scene is DEMO-labelled", dom, "DEMO");
check("thinking block rendered", dom, "thinking-block");
check("thinking summary present", dom, ">Thinking<");
check("thinking body is the mock reasoning", dom, "Candidates: the lexer");
check("thinking reply still renders", dom, "strict trailing-comma check");

/* Round 88: prompt-history scene — the real recall handler ran
 * twice from a stashed draft, so the indicator shows 2/3 and the
 * composer holds the recalled entry (DEMO mock prompts). */
dom = dumpDom("?scene=history");
check("history scene is DEMO-labelled", dom, "DEMO");
check("history indicator shows position", dom, "History 2/3");
check("history indicator notes draft kept", dom, "draft kept");
check("history recalled entry in composer", dom,
  "Add a regression test for the trailing-comma case");
check("history hint documents recall", dom, "\u2191 history");
check("history limits stated", dom, "in-memory");

/* Round 89: slash-autocomplete scene — /re typed in the
 * composer, the real menu open over DEMO mock commands. */
dom = dumpDom("?scene=slash");
check("slash scene is DEMO-labelled", dom, "DEMO");
check("slash menu rendered", dom, 'id="slash-menu"');
check("slash menu items rendered", dom, "slash-item");
check("slash custom command listed", dom, "/review");
check("slash custom description shown", dom, "Review a file for bugs");
check("slash built-in listed with label", dom, "built-in");
check("slash composer holds the query", dom, "/re");
check("slash menu expanded for AT", dom, 'aria-expanded="true"');
check("slash fill-never-run stated", dom, "never runs");

/* Round 90: stop scene — a staged in-flight turn (DEMO-simulated,
 * labelled): partial reply, running tool card, Stop button visible
 * beside Queue (round 91: the composer queues instead of locking). */
dom = dumpDom("?scene=stop");
check("stop scene is DEMO-labelled", dom, "DEMO");
check("stop button rendered", dom, 'id="stop-btn"');
check("stop button visible while in flight", dom, 'id="stop-btn" class="btn btn-danger" hidden', false);
check("stop button labelled", dom, ">Stop<");
check("composer queues mid-turn, not locked", dom, 'dir="auto" disabled=""', false);
check("send reads Queue mid-turn", dom, ">Queue<");
check("queue hint shown mid-turn", dom, "Enter queues your next prompt");
check("running tool card shown", dom, "cargo test");
check("activity shows working", dom, "Agent working");
check("scene honesty stated", dom, "simulated in-flight turn, no model is running");
check("permission modal carries stop-turn", dom, 'id="perm-stop"');

/* Round 91: queue scene — staged in-flight turn (DEMO-simulated,
 * labelled) with two prompts queued through the real queuePrompt
 * path, a third draft in the composer, Send reading Queue. */
dom = dumpDom("?scene=queue");
check("queue scene is DEMO-labelled", dom, "DEMO");
check("queue panel rendered", dom, 'id="queue-panel"');
check("queue panel visible", dom, 'id="queue-panel" hidden', false);
check("queue title counts entries", dom, "Queued prompts (2)");
check("first queued prompt listed", dom,
  "Then update the changelog for the parser change");
check("second queued prompt listed", dom,
  "check @src/parser.rs for the same pattern");
check("queue note says when they send", dom,
  "Sending one by one when the current turn finishes");
check("queued entries removable", dom, "queue-remove");
check("queued entries editable", dom, "queue-edit");
check("queue clear offered", dom, 'id="queue-clear"');
check("send reads Queue while busy", dom, ">Queue<");
check("stop still beside Queue", dom, ">Stop<");
check("draft stays in composer", dom,
  "Also summarise what changed for the release notes");
check("queue honesty stated", dom, "queued prompts below will not send");

/* Round 92: compact-history scene — /compact preview + confirm
 * over a staged long mock history (DEMO-simulated backend,
 * labelled in the dialog itself). */
dom = dumpDom("?scene=compact-history");
check("compact-history scene is DEMO-labelled", dom, "DEMO");
check("confirm dialog rendered", dom, 'id="confirm-modal"');
check("confirm dialog visible", dom, 'id="confirm-modal" hidden', false);
check("confirm title names compaction", dom, "Compact this session's history?");
check("preview counts older messages", dom, "older message(s) will be replaced");
check("preview keeps recent verbatim", dom, "most recent");
check("preview says no model contacted", dom, "no model is contacted");
check("preview shows token estimate", dom, "estimated tokens");
check("confirm button labelled Compact", dom, ">Compact<");
check("composer shows /compact", dom, "/compact");
check("staged history rendered", dom, "Old question 1 about the parser");
check("demo honesty in dialog", dom, "simulated on the mock transcript");

/* Round 93: slash-actions scene — /rename, /fork and /theme light
 * ran through the real runBuiltinSlash over DEMO mocks (simulated,
 * labelled), then /re lists /retry + /rename in the real menu. */
dom = dumpDom("?scene=slash-actions");
check("slash-actions scene is DEMO-labelled", dom, "DEMO");
check("rename applied to the mock session", dom, "Parser test fix (renamed)");
check("fork branch listed", dom, "(fork)");
check("theme light applied", dom, 'data-theme="light"');
check("theme toast shown", dom, "Theme: light");
check("slash menu lists /retry", dom, "/retry");
check("slash menu lists /rename", dom, "/rename");
check("retry description shown", dom, "Retry latest prompt");
check("retry status description shown", dom, "status reports what would go");
check("rename description shown", dom, "Rename this session");
check("composer holds /re", dom, "/re");
check("slash menu expanded for AT", dom, 'aria-expanded="true"');

/* Round 94: details scene — three mock tool cards rendered
 * collapsed, then the real runBuiltinSlash("/details") expanded
 * every Arguments/Output section at once (DEMO, labelled). */
dom = dumpDom("?scene=details");
check("details scene is DEMO-labelled", dom, "DEMO");
check("details toast counts the cards", dom, "expanded on 3 card(s)");
check("details toast says new calls start expanded", dom, "new tool calls start expanded");
check("bash card expanded", dom, 'class="tool-card open" data-tool-name="bash"');
check("read_file card expanded", dom, 'class="tool-card open" data-tool-name="read_file"');
check("edit_file card expanded", dom, 'class="tool-card open" data-tool-name="edit_file"');
check("expanded heads report aria-expanded", dom, 'aria-expanded="true" title="Hide arguments and output"');
check("no tool body left hidden", dom, 'class="tool-body" hidden', false);
check("arguments section visible", dom, "Arguments");
check("output section visible", dom, "Output");
check("mock output shown", dom, "FAILED: expected Ok, got Err(TrailingComma)");
check("composer holds /details", dom, "/details");

/* Round 95: find scene — /find trailing over a staged mock
 * transcript (DEMO, labelled): six hits highlighted, stepped to
 * the last (in the tool output), which expanded the card. */
dom = dumpDom("?scene=find");
check("find scene is DEMO-labelled", dom, "DEMO");
check("find bar rendered", dom, 'id="find-bar"');
check("find bar visible", dom, 'id="find-bar" hidden', false);
check("find input holds the query", dom, 'value="trailing"');
check("find count stepped to last hit", dom, "6 of 6");
check("find highlights rendered", dom, 'class="find-hit"');
check("current hit marked, case preserved", dom,
  'class="find-hit current">Trailing</mark>');
check("stepping into tool output expanded the card", dom,
  'class="tool-card open" data-tool-name="bash"');
check("no tool body left hidden", dom, 'class="tool-body" hidden', false);
check("prev/next labelled", dom, 'aria-label="Previous match"');
check("close labelled", dom, 'aria-label="Close find"');
check("scope honesty stated", dom,
  "Find highlights this session only");
check("composer holds /find", dom, "/find trailing");

/* Round 96: drafts scene — a draft typed in demo-1, switch to
 * demo-2 (blank), its own draft typed there, switch back through
 * the real selectSession swap (DEMO mocks, labelled): demo-1's
 * draft restored in the composer, demo-2 keeps the sidebar
 * draft badge, in-memory-only stated. */
dom = dumpDom("?scene=drafts");
check("drafts scene is DEMO-labelled", dom, "DEMO");
check("demo-1 draft restored in composer", dom,
  "Draft for this session: also check the trailing-comma");
check("demo-2 draft not in composer", dom,
  "Draft for the MCP session", false);
check("sidebar draft badge shown", dom, 'class="draft-badge">draft</span>');
check("badge on the other session only", dom.split('class="draft-badge"').length - 1 === 1 ? "one" : "many", "one");
check("switch left other composer blank stated", dom,
  "left the other session's composer blank");
check("in-memory only stated", dom, "in-memory only");
check("never stored stated", dom, "never stored, gone on restart");

/* Round 97: latest scene — long mock transcript read at the
 * top, then new activity appended below through the real
 * render paths (DEMO, labelled): scroll stays at the top and
 * the pill announces it instead of yanking to the bottom. */
dom = dumpDom("?scene=latest");
check("latest scene is DEMO-labelled", dom, "DEMO");
check("reader stays at the top", dom, "Question 1 about the parser");
check("new activity rendered below", dom, "New activity arrived below");
check("never overridden stated", dom, "Scrolling up is never overridden");
check("pill visible with new-activity label", dom, ">New activity \u25bc</button>");
check("pill carries has-new accent", dom, 'class="has-new"');
check("pill not hidden", dom, 'id="jump-latest" hidden', false);
check("activity row shown", dom, "Agent working");
check("mock tool card below", dom, 'data-tool-name="bash"');

/* Round 98: copy-message scene — an earlier reply and its
 * prompt carry Copy (raw Markdown / exact text titles), a later
 * exchange exists so the first reply is not the last, and the
 * reasoning-only step's Copy is hidden (reasoning never copied). */
dom = dumpDom("?scene=copy-message");
check("copy-message scene is DEMO-labelled", dom, "DEMO");
check("earlier reply rendered", dom, "not the last reply");
check("reply Copy title is raw Markdown, reasoning excluded", dom,
  'title="Copy this reply as raw Markdown (reasoning not included)"');
check("prompt Copy title is exact text, images excluded", dom,
  'title="Copy this prompt exactly as typed (attached images not included)"');
check("later exchange rendered", dom, "And where is that check?");
check("reasoning-only step rendered", dom, "offers no Copy");
check("five Copy buttons staged (2 prompts, 2 replies, 1 hidden)", dom,
  dom.split('class="msg-act msg-copy-btn"').length - 1 === 5 ? "Copy this reply" : "copy-count-wrong");
check("exactly one Copy hidden (the reasoning-only step)", dom,
  (dom.match(/msg-copy-btn"[^>]* hidden/g) || []).length === 1 ? "Copy this prompt" : "hidden-count-wrong");
check("shown actions on prompt and earlier reply", dom,
  dom.split("show-actions").length - 1 >= 3 ? "show-actions" : "actions-not-shown");

/* Round 99: prompt-nav scene — six mock exchanges, four real
 * jumpToPrompt(1) steps from the top land on prompt 4 of 6,
 * outlined exactly once, later prompts still rendered below. */
dom = dumpDom("?scene=prompt-nav");
check("prompt-nav scene is DEMO-labelled", dom, "DEMO");
check("landed prompt explains the keys", dom, "step between prompts");
check("exactly one prompt outlined", dom,
  dom.split("prompt-target").length - 1 === 1 ? "prompt-target" : "target-count-wrong");
check("outlined prompt is prompt 4", dom,
  dom.slice(dom.indexOf("prompt-target")).includes("Prompt 4 about the parser")
    ? "Prompt 4 about the parser" : "wrong-prompt-outlined");
check("later prompts rendered below", dom, "Prompt 6 about the parser");
check("earlier prompts rendered above", dom, "Prompt 1 about the parser");
check("position announced for screen readers", dom, "Prompt 4 of 6");
check("no wrap/end toast staged", dom, "No earlier prompt", false);
check("latest pill offered from mid-transcript", dom,
  'id="jump-latest" hidden', false);

/* Round 100: session-nav scene — a draft typed in demo-1, real
 * cycleSession steps down to demo-2 (blank composer), back up
 * (draft restored), down again to demo-2: session 2 of 3 active,
 * draft badge left on demo-1, position announced (DEMO, labelled). */
dom = dumpDom("?scene=session-nav");
check("session-nav scene is DEMO-labelled", dom, "DEMO");
check("landed on the MCP session transcript", dom, "Make MCP connect one click");
check("parser transcript not shown", dom, "Why is parser_test failing", false);
check("cycling keys explained", dom, "step to the previous / next session in sidebar order");
check("wrap stated", dom, "wrap at either end");
check("blank composer on cycle stated", dom, "cycling away left this composer blank");
check("draft restored on cycle back stated", dom, "restored the other session's draft verbatim");
check("draft badge left on the other session", dom, 'class="draft-badge">draft</span>');
check("position announced for screen readers", dom,
  "Add MCP one-click connect \u2014 session 2 of 3");

/* Round 101: pin-archive-slash scene — /pin pins demo-1, a
 * second /pin does not toggle it off, /archive archives it and
 * switches to demo-2, /pin pins demo-2: pinned badge on top,
 * archived badge below with the section expanded (DEMO). */
dom = dumpDom("?scene=pin-archive-slash");
check("pin-archive-slash scene is DEMO-labelled", dom, "DEMO");
check("landed on the MCP session after archiving", dom, "Make MCP connect one click");
check("parser transcript not shown", dom, "Why is parser_test failing", false);
check("organise by typing explained", dom, "organise this session from the composer");
check("second /pin did not toggle off", dom, "instead of toggling it off");
check("archive switched and deleted nothing", dom, "nothing was deleted");
check("current session pinned stated", dom, "pinned this session to the top");
check("pinned badge in sidebar", dom, 'class="pin-badge">pinned</span>');
check("archived badge in sidebar", dom, 'class="arch-badge">archived</span>');
check("archived section expanded", dom, "Hide archived (1)");

/* Round 102: delete-slash scene — a queued prompt staged for
 * demo-3, /delete's real confirm names it and the worktree that
 * stays, Cancel keeps both, confirming deletes demo-3, drops the
 * queued prompt and lands on demo-1 (DEMO, labelled). */
dom = dumpDom("?scene=delete-slash");
check("delete-slash scene is DEMO-labelled", dom, "DEMO");
check("landed on the parser session after deleting", dom,
  "Why is parser_test failing");
check("deleted experiment session gone from sidebar", dom,
  '<span class="title">parser experiment</span>', false);
check("delete by typing explained", dom,
  "deletes this session from the");
check("confirm named the queued prompt", dom,
  "confirm named the 1 queued");
check("worktree staying on disk stated", dom, "stay on disk");
check("cancelling kept session and queue", dom,
  "cancelling kept the session and");
check("confirming deleted and landed here", dom,
  "confirming deleted it and");
check("queued prompt dropped with it", dom,
  "dropping the queued prompt with it");
check("archive is the reversible way", dom,
  "reversible way to put a session away");
check("queue panel hidden after the drop", dom,
  'id="queue-panel" aria-label="Queued prompts" ' +
  'data-i18n-attr="aria-label:queuedPrompts" hidden=""');

/* Round 103: stop-slash scene — a staged in-flight turn with one
 * prompt queued through the real queuePrompt path, then /stop
 * through the real queueSubmit: it acted immediately instead of
 * refusing to queue, the DEMO stop finished the staged turn, and
 * the queued prompt is held, not auto-sent (DEMO, labelled). */
dom = dumpDom("?scene=stop-slash");
check("stop-slash scene is DEMO-labelled", dom, "DEMO");
check("stop by typing explained", dom,
  "one built-in that acts immediately mid-turn");
check("staged turn ended at once stated", dom,
  "ended the staged turn");
check("queued prompt held stated", dom,
  "holding the queued prompt instead of");
check("status-only rule stated", dom, "/stop takes only status/report");
check("custom command precedence stated", dom,
  "custom Markdown /stop");
check("no rollback honesty stated", dom,
  "completed tool effects are not rolled back");
check("queue panel visible with held prompt", dom,
  'id="queue-panel" hidden', false);
check("queued prompt listed", dom,
  "Then update the changelog for the parser change");
check("queue note says held", dom, "Held \u2014");
check("composer holds /stop", dom, "/stop");
check("send no longer reads Queue", dom, ">Queue<", false);
check("staged tool card flipped to stopped", dom, ">stopped<");
check("stop button hidden after the stop", dom,
  'data-i18n-attr="title:stopTitle" hidden=""');

/* Round 104, emptied round 121: slash-strict scene — /undo
 * typo and /redo draft words through the real
 * runBuiltinSlash each refuse (unrepeated) and change
 * nothing (same session, undo stack untouched,
 * diff/terminal/settings closed), exact /diff still
 * toggles open and back (DEMO, labelled). Every older
 * built-in now takes a validated argument. */
dom = dumpDom("?scene=slash-strict");
check("slash-strict scene is DEMO-labelled", dom, "DEMO");
check("silent-ignore problem explained", dom, "used to ignore");
check("undo typo named", dom, "/undo typo undid the edit anyway");
check("each refusal stated", dom, "were each refused, unrepeated");
check("nothing changed stated", dom, "nothing changed");
check("stack untouched stated", dom, "undo stack untouched");
check("panels stayed closed stated", dom,
  "diff, terminal and settings stayed closed");
check("nothing exported or undone stated", dom,
  "nothing exported or undone");
check("exact diff still toggles stated", dom,
  "exact /diff");
check("validated argument stated", dom,
  "now takes a validated argument");
check("last built-ins stated", dom, "/undo and /redo were the last");
check("custom precedence stated", dom, "custom Markdown command still");
check("composer holds /undo typo", dom, "/undo typo");
check("last refusal toast visible", dom,
  "/redo does not know that argument");
check("settings modal still hidden", dom,
  'id="settings-modal" hidden=""');
check("terminal panel still hidden", dom,
  'id="terminal-panel" aria-label="Terminal" hidden=""');

/* Round 105: slash-typo scene — /modles, /delet, /archve and
 * /reveiw through the real composer submit each refuse locally
 * with the right did-you-mean and keep the text; /stopx through
 * the real queue path points at /stop without queueing; exact,
 * far, path and //literal names untouched (DEMO, labelled). */
dom = dumpDom("?scene=slash-typo");
check("slash-typo scene is DEMO-labelled", dom, "DEMO");
check("backend-failure problem explained", dom,
  "fail at the backend as an unknown command");
check("four refusals stated", dom,
  "/modles, /delet, /archve and /reveiw were each refused locally");
check("suggestions named", dom,
  "did-you-mean (/models, /delete, /archive, /review)");
check("text stayed stated", dom,
  "the text stayed in the composer to fix");
check("stopx queue refusal stated", dom,
  "/stopx through the queue path pointed at /stop instead of queueing");
check("nothing sent stated", dom,
  "nothing was sent and no session changed");
check("far unknown untouched stated", dom, "/frobnicate");
check("path untouched stated", dom, "/usr/bin");
check("literal escape untouched stated", dom, "//literal escape");
check("composer holds /modles", dom, "/modles</textarea>");
check("last refusal toast visible", dom,
  "Unknown command /modles");
check("toast suggestion visible", dom, "did you mean /models?");
check("toast nothing-sent visible", dom, "Nothing was sent");
check("toast literal escape visible", dom,
  "//modles sends it as a literal prompt");

/* Round 106: remember-slash scene — /remember project note,
 * duplicate, --user note, unknown flag and bare /remember
 * through the real slash handler (DEMO mock memory, labelled):
 * saved/deduped/refused as stated, --locked kept as note text,
 * nothing queued, no model contacted. */
dom = dumpDom("?scene=remember-slash");
check("remember-slash scene is DEMO-labelled", dom, "DEMO");
check("settings-or-model problem explained", dom,
  "hoping it called the gated remember tool");
check("plan-mode impossibility stated", dom,
  "impossible in Plan mode");
check("project save stated", dom,
  "saved to project memory (simulated)");
check("flag word kept stated", dom,
  "the --locked kept as note text");
check("dedupe stated", dom, "not duplicated");
check("user scope stated", dom,
  "saved to user memory for all projects");
check("refusals stated", dom,
  "/remember --bogus and a bare /remember were refused by name");
check("nothing written stated", dom, "nothing written");
check("no model stated", dom, "no model was contacted");
check("agent tool still gated stated", dom,
  "remember tool still asks first");
check("composer holds /remember --user", dom,
  "/remember --user </textarea>");
check("last refusal toast visible", dom,
  "/remember does not know --bogus");
check("toast nothing-written visible", dom, "Nothing was written");


/* Round 107: connect-slash scene — an unrecognised argument
 * (fake key-shaped token) refuses without being repeated and
 * opens nothing; /connect experiential labs opens Settings
 * focused on the empty password field, connecting nothing
 * (DEMO mock settings, labelled). */
dom = dumpDom("?scene=connect-slash");
check("connect-slash scene is DEMO-labelled", dom, "DEMO");
check("buried-fields problem explained", dom,
  "key fields sat buried in Settings");
check("refusal without repetition stated", dom,
  "refused without being repeated");
check("pasted-key reason stated", dom, "in case it was a");
check("nothing opened stated", dom, "nothing was opened or sent");
check("focused empty field stated", dom,
  "focused on the empty");
check("provider named", dom, "Experiential Labs password field");
check("connects-nothing stated", dom,
  "Opening the field connects nothing by");
check("keyring/env route stated", dom, "EXPERIENTIAL_LABS_API_KEY");
check("demo discard stated", dom, "in DEMO keys are discarded");
check("settings modal open (not hidden)", dom,
  'id="settings-modal" hidden', false);
check("experiential key field rendered", dom,
  'id="key-experiential-labs"');
check("toast honest limit visible", dom,
  "Opening this field connects nothing by itself");
check("toast demo discard visible", dom,
  "DEMO: keys typed here are discarded");
check("fake key never rendered", dom, "sk-demo-not-a-real-key", false);


/* Round 108: variant scene — /variant medium sets the picker
 * on the Inferway model, switching to Experiential Labs
 * resets it to Default with a toast (low/high/max only,
 * minimal/medium disabled), /variant medium refuses by name,
 * /variant max sets the picker (DEMO mock models, labelled). */
dom = dumpDom("?scene=variant");
check("variant scene is DEMO-labelled", dom, "DEMO");
check("config-only problem explained", dom,
  "config.json or boc chat --reasoning-effort only");
check("medium set stated", dom,
  "/variant medium set the picker on the Inferway model");
check("reset on switch stated", dom,
  "switching to Experiential Labs reset it to Default with a toast");
check("low/high/max only stated", dom, "low/high/max only");
check("disabled options stated", dom,
  "minimal/medium are disabled in the picker");
check("medium refusal stated", dom,
  "/variant medium then refused by name, never mapped");
check("max set stated", dom,
  "/variant max set the Reasoning picker beside the model");
check("default honesty stated", dom,
  "Default sends no UI choice, so config reasoning_effort");
check("demo simulated stated", dom, "in DEMO it is simulated");
check("picker rendered", dom, 'id="reasoning-effort-select"');
check("max option present (selected via value, not serialized)", dom,
  '<option value="max">max</option>');
check("medium option disabled", dom,
  '<option value="medium" disabled="">medium</option>');
check("composer holds /variant max", dom, "/variant max</textarea>");
check("last toast is the max set", dom, "Reasoning effort: max");
check("toast demo honesty visible", dom,
  "DEMO: simulated \u2014 no model is contacted");

/* Round 109: language scene — bare /language reports English
 * + chrome-only scope, /language fr refuses (only en/ar),
 * /language العربية flips chrome to Arabic RTL, /language ar
 * says already; the explanation stays English (content is
 * not translated), DEMO-labelled. */
dom = dumpDom("?scene=language");
check("language scene is DEMO-labelled", dom, "DEMO");
check("report stated", dom,
  "bare /language reported English and the chrome-only scope");
check("fr refusal stated", dom,
  "/language fr refused, because only English and Arabic exist");
check("arabic flip stated", dom,
  "flipped the chrome to Arabic, right-to-left");
check("already stated", dom,
  "/language ar said it is already Arabic instead of toggling back");
check("content honesty stated", dom,
  "replies, tool output and session titles are content, not chrome");
check("code LTR stated", dom,
  "code, diffs and the terminal stay left-to-right");
check("switch back stated", dom, "/language en switches back");
check("html flipped to arabic rtl", dom, 'dir="rtl"');
check("html lang is arabic", dom, 'lang="ar"');
check("arabic chrome rendered", dom, "جلسة جديدة");
check("composer holds /language ar", dom, "/language ar</textarea>");
check("already toast visible", dom, "Interface language is already");
check("already toast names the switch", dom, "/language en switches");
check("explanation stays english", dom,
  "This message stays English on purpose");


/* Round 110: settings-section scene — /settings nope-section
 * refuses without repeating the argument and opens nothing,
 * /permissions bash refuses (not a filter), /permissions then
 * opens Settings at the permission rules (mock custom rules),
 * toast honest that opening changes nothing, DEMO-labelled. */
dom = dumpDom("?scene=settings-section");
check("settings-section scene is DEMO-labelled", dom, "DEMO");
check("unknown section refusal stated", dom,
  "/settings nope-section refused without repeating the argument and opened nothing");
check("argument refusal stated", dom,
  "/permissions bash refused, because the argument is not a filter");
check("permissions opened stated", dom,
  "/permissions then opened Settings at the permission rules, custom rules and all");
check("scroll-only honesty stated", dom,
  "Opening a section changes nothing by itself");
check("other sections named", dom,
  "/settings keys|context|commands|desktop|updates|shortcuts scrolls the same way");
check("settings modal open", dom, 'id="settings-modal" hidden', false);
check("permission rules heading present", dom, 'id="permission-rules-heading"');
check("custom count badge", dom, "2 custom (DEMO)");
check("custom rule shown", dom, "cargo test");
check("composer holds /permissions", dom, "/permissions</textarea>");
check("open toast visible", dom, "Settings \u2014 Permission rules");
check("toast scroll-only honesty", dom, "changes nothing by itself");
check("toast demo honesty", dom, "DEMO: simulated, nothing is persisted");
check("refused argument not echoed in toast", dom,
  "does not know that section", false);


/* Round 111: tasks-slash scene — /tasks add … refuses
 * (agent-maintained, read-only, argument unrepeated),
 * /tasks hide hides the mock panel changing nothing stored,
 * /tasks show brings it back at 2 of 4 done, DEMO-labelled. */
dom = dumpDom("?scene=tasks-slash");
check("tasks-slash scene is DEMO-labelled", dom, "DEMO");
check("edit refusal stated", dom,
  "/tasks add \u2026 refused, because the list is agent-maintained and read-only here");
check("hide stated", dom,
  "/tasks hide then hid the panel, changing nothing in the stored list");
check("show stated", dom, "/tasks show brought it back at 2 of 4 done");
check("toggle + alias stated", dom, "Bare /tasks toggles (alias /todos)");
check("todo_write route stated", dom, "it updates it with todo_write");
check("task panel visible", dom, 'id="todo-panel" hidden', false);
check("progress rendered", dom, "2 of 4 done");
check("mock task rendered", dom, "Apply the fix in src/main.rs");
check("composer holds /tasks show", dom, "/tasks show</textarea>");
check("shown toast visible", dom, "Task list shown");
check("toast progress", dom, "2 of 4 done (agent-maintained, read-only here");
check("toast demo honesty", dom, "DEMO: mock tasks, nothing is stored");
check("refused argument not echoed", dom, "ship it", false);

/* Round 112: model-slash scene — /model qwen refuses as
 * ambiguous, an unknown name refuses unrepeated, /model
 * openrouter refuses the add-a-key placeholder, then
 * /model deepseek switches to Experiential Labs and resets
 * reasoning medium to Default, DEMO-labelled. */
dom = dumpDom("?scene=model-slash");
check("model-slash scene is DEMO-labelled", dom, "DEMO");
check("picker-only problem explained", dom,
  "switching meant the footer picker or palette search");
check("ambiguous refusal stated", dom,
  "/model qwen refused as ambiguous, listing the 3 matches and changing nothing");
check("unknown refusal stated", dom,
  "an unknown name refused without being repeated, in case it was a key");
check("placeholder refusal stated", dom,
  "/model openrouter refused the add-a-key placeholder instead of selecting a non-model");
check("switch stated", dom,
  "/model deepseek then switched to Experiential Labs for the next turn, checking no key");
check("variant reset stated", dom,
  "resetting reasoning medium to Default because its variants are low/high/max only");
check("listed-only scope stated", dom,
  "/model only picks from models already listed");
check("fetches nothing stated", dom,
  "it fetches nothing and adds no provider");
check("composer holds /model deepseek", dom, "/model deepseek</textarea>");
check("switch toast visible", dom,
  "Model: Experiential Labs DeepSeek V4.1 Flash 1214 Abliterated");
check("toast next-turn honesty", dom, "applies to the next turn");
check("toast no-key-check honesty", dom, "checks no key");
check("toast reset honesty", dom, "Reasoning effort reset to Default");
check("toast demo honesty", dom, "DEMO: mock models, no model is contacted");
check("unknown argument not echoed", dom, "nope-not-a-model", false);

/* Round 113: search-slash scene — sidebar hidden first,
 * /search "" refuses (no searchable term, nothing changed),
 * /search "trailing commas" unhides the sidebar, puts the
 * query in the box verbatim, focuses it and renders the
 * mock hits, DEMO-labelled. */
dom = dumpDom("?scene=search-slash");
check("search-slash scene is DEMO-labelled", dom, "DEMO");
check("sidebar-box problem explained", dom,
  "full-text session search was the sidebar box and a palette entry only");
check("term-less refusal stated", dom,
  "have no searchable term");
check("search stated", dom,
  "unhid the sidebar, put the query in the search box verbatim and rendered the hits");
check("bare behaviour stated", dom,
  "Bare /search focuses the box with the old query selected");
check("AND/phrase scope stated", dom,
  "terms are ANDed across a session and quoted phrases stay together");
check("archived scope stated", dom, "archived sessions included");
check("find distinction stated", dom,
  "/find stays the in-this-session finder");
check("sidebar visible again", dom, "sidebar-hidden", false);
check("query named in the search toast", dom,
  '\u201c"trailing commas"\u201d');
check("hit rendered", dom, "Fix the failing parser test");
check("results DEMO-labelled", dom, "in titles &amp; messages (DEMO)");
check("composer holds the command", dom,
  '/search "trailing commas"</textarea>');
check("search toast visible", dom, "Searching every session for");
check("child search labelled stated", dom,
  "child-only phrase also found");
check("child search parent stated", dom,
  "labelled with its parent, while the top-level list");
check("toast archived honesty", dom, "archived sessions included");
check("toast demo honesty", dom, "DEMO: mock transcripts");


/* Round 114: export-format scene — /export pdf refuses
 * unrepeated and exports nothing, the fallback JSON envelope
 * is the core shape (messages + task list verbatim, pin/
 * archive timestamps null), then /export json downloads it
 * with the fallback limit named (DEMO, labelled). */
dom = dumpDom("?scene=export-format");
check("export-format scene is DEMO-labelled", dom, "DEMO");
check("hardcoded-Markdown problem explained", dom,
  "the app hardcoded Markdown");
check("unknown format refusal stated", dom,
  "/export pdf refused without repeating the argument");
check("nothing exported stated", dom, "exported nothing");
check("envelope shape stated", dom, "better-opencode-session v1");
check("verbatim contents stated", dom,
  "messages and task list verbatim");
check("no fabricated timestamps stated", dom,
  "pin/archive timestamps null, never fabricated");
check("download stated", dom, "/export json then downloaded it");
check("bare default stated", dom, "Bare /export stays Markdown");
check("restore path stated", dom,
  "boc sessions import restores");
check("native exactness stated", dom,
  "native save dialog");
check("summary travels stated", dom,
  "stored session summary included");
check("summary restored stated", dom,
  "restored on import");
check("fork summary rule stated", dom,
  "a truncated fork does not");
check("composer holds /export json", dom, "/export json</textarea>");
check("export toast visible", dom, "as JSON (DEMO mock transcript");
check("toast restore honesty", dom, "boc sessions import reads it");
check("toast fallback honesty", dom,
  "Pin/archive state is not carried by this fallback export");
check("exported title in toast", dom,
  "Exported \u201cFix the failing parser test\u201d as JSON");
check("pinned badge shown", dom, "pinned");

/* Round 361: export-sanitize-desktop scene — --sanitize
 * parses either side of the format, a duplicate refuses,
 * DEMO refuses the sanitized export downloading nothing
 * (core redaction is native-only, no unsanitized
 * fallback), status states the limit (DEMO, labelled). */
dom = dumpDom("?scene=export-sanitize-desktop");
check("export-sanitize-desktop scene is DEMO-labelled", dom, "DEMO");
check("desktop gap explained", dom,
  "the desktop export had no");
check("either-side parse stated", dom,
  "--sanitize parses on either");
check("duplicate refusal stated", dom,
  "a duplicate refuses by name");
check("demo refusal stated", dom,
  "DEMO then refused the sanitized");
check("nothing downloaded stated", dom,
  "downloaded nothing, because core's");
check("no unsanitized fallback stated", dom,
  "an unsanitized");
check("status limit stated", dom,
  "/export status states too");
check("native core stated", dom,
  "core's exact redaction (structure only");
check("redacted filename stated", dom,
  "name from the redacted title");
check("import refusal stated", dom,
  "import refuses it");
check("composer holds sanitized form", dom,
  "/export json --sanitize</textarea>");
check("refusal toast visible", dom,
  "Sanitized export refused in DEMO");
check("toast nothing downloaded", dom,
  "nothing was downloaded rather than");
check("toast cli route named", dom,
  "boc sessions export --sanitize");

/* Round 115: new-title scene — an over-200 title refuses and
 * creates nothing, then /new Parser regression hunt opens an
 * empty session already carrying that title, no prompt sent
 * (DEMO, labelled). */
dom = dumpDom("?scene=new-title");
check("new-title scene is DEMO-labelled", dom, "DEMO");
check("create-then-rename problem explained", dom,
  "create-then-rename in the sidebar");
check("over-long refusal stated", dom,
  "an over-200-character title refused first");
check("nothing created stated", dom, "created nothing");
check("named session stated", dom,
  "/new Parser regression hunt then opened");
check("title carried stated", dom,
  "already carrying that title, empty");
check("bare behaviour stated", dom,
  "Bare /new (and /clear) still start untitled");
check("validation stated", dom, "200 characters max");
check("refused not truncated stated", dom, "refused not truncated");
check("no prompt stated", dom, "no prompt is");
check("sidebar title rendered", dom, "Parser regression hunt");
check("composer holds the command", dom,
  "/new Parser regression hunt</textarea>");
check("new-session toast visible", dom,
  "New session \u201cParser regression hunt\u201d");
check("toast no-prompt honesty", dom, "no prompt was sent");
check("toast demo honesty", dom, "mock session, nothing persists");
check("mock persistence honesty", dom, "nothing persists");

/* Round 116: resume-slash scene — /resume parser is
 * ambiguous over the three mock sessions and an unknown
 * name refuses unrepeated, switching nothing; then
 * /resume parser experiment switches to the staged
 * archived session, still archived (DEMO, labelled). */
dom = dumpDom("?scene=resume-slash");
check("resume-slash scene is DEMO-labelled", dom, "DEMO");
check("sidebar-only problem explained", dom,
  "switching to a session you can name meant");
check("refused-name problem explained", dom,
  "/resume with a");
check("ambiguous refusal stated", dom,
  "/resume parser matched all three listed");
check("unknown refusal stated", dom,
  "an unknown name refused");
check("unrepeated stated", dom, "without being repeated");
check("nothing switched stated", dom, "nothing switched");
check("switch stated", dom,
  "/resume parser experiment then switched to");
check("still archived stated", dom, "still archived with the archived");
check("bare behaviour stated", dom,
  "Bare /resume (and /sessions) still open session");
check("listed-only scope stated", dom,
  "matches only titles, project");
check("message-body scope stated", dom,
  "message");
check("search distinction stated", dom,
  "bodies are /search's job");
check("no-prompt stated", dom, "switching sends no");
check("composer holds the command", dom,
  "/resume parser experiment</textarea>");
check("resume toast visible", dom,
  "Resumed \u201cparser experiment\u201d");
check("toast archived honesty", dom, "it is still archived");
check("toast unarchive path", dom,
  "/unarchive brings it back");
check("toast no-prompt honesty", dom, "Switching sends no prompt");
check("toast demo honesty", dom, "mock sessions, nothing persists");
check("archived section shown", dom, "Hide archived (1)");

/* Round 117: mcp-slash scene — punctuation-only and
 * over-100-character filters refuse and open/change nothing,
 * then /mcp google-drive opens the mock catalog filtered to
 * that one card by id, connecting nothing (DEMO, labelled). */
dom = dumpDom("?scene=mcp-slash");
check("mcp-slash scene is DEMO-labelled", dom, "DEMO");
check("open-first problem explained", dom,
  "finding a server meant opening the catalog");
check("refused-argument problem explained", dom,
  "/mcp " );
check("term-less refusal stated", dom,
  "a punctuation-only filter and an");
check("over-long refusal stated", dom,
  "over-100-character one refused first and opened");
check("nothing opened stated", dom, "nothing, leaving the staged filter untouched");
check("filtered open stated", dom,
  "/mcp google-drive then opened the catalog");
check("one card stated", dom, "already filtered to that one card");
check("id match stated", dom, "matched by");
check("bare behaviour stated", dom,
  "Bare /mcp still opens the catalog with the filter");
check("match scope stated", dom, "matches id, name");
check("never-flags stated", dom, "is text never flags");
check("connects-nothing stated", dom, "filtering");
check("connect act stated", dom, "Connect on a card is still");
check("composer holds the command", dom,
  "/mcp google-drive</textarea>");
check("mcp modal open", dom, 'id="mcp-modal" hidden', false);
check("google drive card rendered", dom, "Google Drive");
check("github card filtered out", dom, "Repositories, issues", false);
check("filter toast visible", dom,
  "MCP servers filtered to \u201cgoogle-drive\u201d");
check("toast connects-nothing honesty", dom, "connects nothing");
check("toast demo honesty", dom, "mock catalog, nothing connects");

/* Round 118: diff-slash scene — ambiguous and unknown file
 * names refuse and open nothing, /diff hide on a hidden pane
 * says so, a chip click jumps, then /diff src/parser.rs
 * opens the pane at that file, marked (DEMO, labelled). */
dom = dumpDom("?scene=diff-slash");
check("diff-slash scene is DEMO-labelled", dom, "DEMO");
check("scroll-by-eye problem explained", dom,
  "finding one file in a multi-file diff");
check("refused-argument problem explained", dom,
  "/diff ");
check("inert chips explained", dom, "file chips were inert");
check("ambiguous refusal stated", dom,
  "an ambiguous name and an unknown one");
check("nothing opened stated", dom,
  "refused first and opened nothing");
check("hide honesty stated", dom,
  "/diff hide");
check("chip jump stated", dom,
  "clicking the tests/parser_test.rs chip then");
check("typed jump stated", dom,
  "/diff src/parser.rs opened the pane at");
check("bare behaviour stated", dom,
  "Bare /diff still toggles");
check("shown-only scope stated", dom,
  "files in the diff already shown");
check("display-only stated", dom, "display only");
check("composer holds the command", dom,
  "/diff src/parser.rs</textarea>");
check("diff pane open", dom, 'id="diff-pane" aria-label="Diff" hidden', false);
check("parser head marked", dom,
  'data-diff-file="src/parser.rs" class="diff-line diff-file-head diff-jump-target"');
check("three file chips rendered", dom, "tests/parser_test.rs");
check("jump toast visible", dom,
  "Diff \u2014 src/parser.rs (file 2 of 3)");
check("toast display-only honesty", dom, "Display only");
check("toast demo honesty", dom, "mock diff");

/* Round 119: terminal-slash scene — ambiguous and unknown
 * tab names and /terminal close refuse and open nothing,
 * /terminal hide on a hidden panel says so, /terminal tests
 * opens on that tab, /terminal clear empties its output,
 * /terminal new logs spawns a titled fourth tab (DEMO,
 * labelled). */
dom = dumpDom("?scene=terminal-slash");
check("terminal-slash scene is DEMO-labelled", dom, "DEMO");
check("mouse-only problem explained", dom,
  "going to a named tab, opening a");
check("refused-argument problem explained", dom,
  "/terminal refused every argument");
check("ambiguous refusal stated", dom,
  "an ambiguous name, an unknown one and");
check("close ambiguity stated", dom,
  "/terminal close refused first and opened");
check("close neither stated", dom,
  "could mean hide the panel");
check("hide honesty stated", dom,
  "/terminal hide on a hidden panel said so");
check("typed select stated", dom,
  "/terminal tests then opened the panel on");
check("clear stated", dom,
  "/terminal clear emptied its output");
check("clear scope stated", dom, "shell");
check("new titled stated", dom,
  "/terminal new logs spawned a titled");
check("bare behaviour stated", dom,
  "Bare /terminal still toggles");
check("hide kills nothing stated", dom,
  "hiding kills nothing");
check("existing-tab scope stated", dom,
  "selects only a tab that already exists");
check("exact-title stated", dom,
  "an exact title wins over the keywords");
check("composer holds the command", dom,
  "/terminal new logs</textarea>");
check("terminal panel open", dom,
  'id="terminal-panel" aria-label="Terminal" hidden', false);
check("logs tab rendered", dom, "logs");
check("tests tab rendered", dom, "tests");
check("spawn toast visible", dom,
  "New terminal tab \u201clogs\u201d (tab 4 of 4)");
check("toast own-shell honesty", dom, "its own shell");
check("toast demo honesty", dom, "DEMO: echo only");

/* Round 120: help-slash scene — punctuation-only and
 * over-100 filters refuse and open nothing, /help reasoning
 * opens the palette filtered by description (finding
 * /variant), /help terminal opens it filtered to the
 * terminal commands (DEMO, labelled). */
dom = dumpDom("?scene=help-slash");
check("help-slash scene is DEMO-labelled", dom, "DEMO");
check("open-first problem explained", dom,
  "opening the palette first and typing in its box");
check("refused-argument problem explained", dom,
  "/help refused every argument");
check("refusals stated", dom,
  "a punctuation-only filter and an");
check("opened nothing stated", dom,
  "refused first and opened");
check("description match stated", dom,
  "/help reasoning then opened the palette");
check("variant found stated", dom, "finding /variant");
check("typed filter stated", dom,
  "/help terminal opened it filtered to the");
check("bare behaviour stated", dom,
  "Bare /help still opens the whole palette");
check("names and descriptions stated", dom,
  "filter matches command names and descriptions");
check("never flags stated", dom, "is text never flags");
check("runs nothing stated", dom, "filtering runs nothing");
check("picking is the act stated", dom,
  "picking an entry is still the act");
check("composer holds the command", dom,
  "/help terminal</textarea>");
check("palette open", dom,
  'id="palette-modal" class="modal-backdrop" hidden', false);
check("palette box holds filter", dom, 'value="terminal"');
check("terminal command listed", dom, "/terminal");
check("go to tab listed", dom, "Go to terminal tab");
check("description hint listed", dom,
  "Terminal panel \u2014 bare toggles; status, show, hide, toggle, new [title], clear, or a tab name/number (works mid-turn)");
check("filter toast visible", dom,
  "command palette filtered");
check("toast runs-nothing honesty", dom,
  "Nothing has run yet");


/* Round 121: undo-slash scene — unknown argument and
 * over-depth count refuse whole, status reports changing
 * nothing, /undo 2 undoes two newest-first through the
 * real handler over a mock stack of three (DEMO, labelled). */
dom = dumpDom("?scene=undo-slash");
check("undo-slash scene is DEMO-labelled", dom, "DEMO");
check("click-per-edit problem explained", dom,
  "clicking Undo once per edit");
check("refused-argument problem explained", dom,
  "/undo refused");
check("refusals stated", dom,
  "an unknown argument and /undo 9 against a");
check("refused whole stated", dom, "refused first, whole");
check("undid nothing stated", dom, "undid");
check("status stated", dom, "/undo status then reported the stack");
check("status next stated", dom, "next src/main.rs");
check("status changes nothing stated", dom, "changing nothing");
check("multi undo stated", dom,
  "/undo 2 undid src/main.rs and src/parser.rs");
check("newest-first stated", dom, "newest-first in one go");
check("remaining stated", dom, "leaving one to undo and");
check("bare behaviour stated", dom,
  "Bare /undo still undoes one edit");
check("force dialog stated", dom, "asks before");
check("never forces stated", dom, "a multi undo never forces");
check("stop-at-refusal stated", dom, "stops at the first refusal");
check("composer holds the command", dom, "/undo 2</textarea>");
check("multi toast visible", dom, "Undid 2 edits");
check("toast paths visible", dom, "src/main.rs, src/parser.rs");
check("toast stack visible", dom, "1 edit(s) to undo");
check("toast demo honesty", dom, "DEMO: simulated");
check("redo button shown", dom, 'id="redo-edit" class="btn"');
check("diff pane open with last diff", dom,
  'id="diff-pane" aria-label="Diff" hidden', false);

/* Round 123: sidebar-slash scene — unknown argument
 * refuses unrepeated, /sidebar hide is explicit (twice
 * stays hidden), the toggle button shares the switch,
 * /sidebar show reports already shown (DEMO, labelled). */
dom = dumpDom("?scene=sidebar-slash");
check("sidebar-slash scene is DEMO-labelled", dom, "DEMO");
check("button-only problem explained", dom,
  "meant the \u2630 button, Ctrl+B or");
check("model problem explained", dom,
  "typing /sidebar went to the model");
check("refusal stated", dom,
  "an unknown argument refused without being");
check("refusal unrepeated stated", dom, "repeated and changed nothing");
check("hide stated", dom, "/sidebar hide hid it");
check("aria stated", dom, "aria-pressed following");
check("already hidden stated", dom,
  "second /sidebar hide said already hidden");
check("no toggle back stated", dom, "instead of toggling it back");
check("button shares switch stated", dom,
  "button brought it back through the");
check("already shown stated", dom,
  "/sidebar show then said already");
check("bare toggles stated", dom,
  "Bare /sidebar toggles like Ctrl+B");
check("resize stated", dom,
  "survives");
check("untouched stated", dom,
  "search and worktrees are never touched");
check("composer holds the command", dom, "/sidebar show</textarea>");
check("show toast visible", dom, "Sidebar is already shown");
check("toast display-only honesty", dom,
  "nothing is changed or stored");
check("toast demo honesty", dom, "DEMO: mock sessions");
check("sidebar visible at end", dom, "sidebar-hidden", false);
check("toggle aria pressed", dom, 'id="toggle-sidebar" class="btn btn-icon" aria-label="Toggle sidebar (Ctrl+B)" aria-pressed="true"');


/* Round 124: project-slash scene — a typed path refuses
 * unrepeated, /project pick says the picker needs the
 * desktop backend, bare /project reports the mock binding
 * (DEMO, labelled). */
dom = dumpDom("?scene=project-slash");
check("project-slash scene is DEMO-labelled", dom, "DEMO");
check("button-only problem explained", dom,
  "sidebar Change\u2026 button and a palette");
check("model problem explained", dom,
  "typing /project went to the model");
check("typed path refusal stated", dom,
  "a typed path refused without being");
check("picker-is-the-way stated", dom,
  "picker is how a folder is");
check("refusal unchanged stated", dom, "changed nothing");
check("pick refusal stated", dom,
  "/project pick said plainly that the picker");
check("no silent nothing stated", dom,
  "instead of silently");
check("report stated", dom,
  "bare /project reported the mock binding");
check("mock path stated", dom, "~/projects/parser");
check("retarget stated", dom, "retargets");
check("transcript stays stated", dom, "transcript");
check("no files move stated", dom, "no files");
check("worktree clearing stated", dom,
  "worktree binding clears with its checkout");
check("waits for turn stated", dom, "waits for a running");
check("composer holds the command", dom, "/project</textarea>");
check("report toast visible", dom,
  "Project folder: ~/projects/parser");
check("toast retarget honesty", dom, "retargets this session");
check("toast demo honesty", dom, "DEMO: mock path");
check("secret path never rendered", dom, "secret/path", false);


/* Round 125: worktree-slash scene — unknown verb and typed
 * --force refuse unrepeated, ambiguous name switches
 * nothing, bare list reports, open by spaced name switches
 * (DEMO mock checkouts, labelled). */
dom = dumpDom("?scene=worktree-slash");
check("worktree-slash scene is DEMO-labelled", dom, "DEMO");
check("panel-only problem explained", dom,
  "worktree sessions were the sidebar");
check("model problem explained", dom,
  "typing /worktree went to the model");
check("verb refusal stated", dom,
  "an unknown verb refused without being");
check("verb unrepeated stated", dom, "repeated and changed nothing");
check("secret verb never rendered", dom, "frobnicate", false);
check("typed force refusal stated", dom, "a typed --force refused");
check("force confirm stated", dom, "only ever the second confirm");
check("ambiguous stated", dom,
  "an ambiguous name listed its matches and");
check("ambiguous switches nothing stated", dom, "switched nothing");
check("list stated", dom,
  "bare /worktree listed the three mock");
check("list changes nothing stated", dom, "changing nothing");
check("open stated", dom, "/worktree open docs pass switched to");
check("new stated", dom, "/worktree new &lt;name&gt; [--base &lt;ref&gt;]");
check("slug branch stated", dom, "boc/&lt;slug&gt; branch and sibling checkout");
check("uncommitted stated", dom,
  "checkout changes are not carried over");
check("remove asks stated", dom, "/worktree remove &lt;name&gt; asks first");
check("main checkout stated", dom,
  "main");
check("composer holds the command", dom,
  "/worktree open docs pass</textarea>");
check("open toast visible", dom,
  "DEMO: opened a simulated session in boc/docs-pass");
check("toast honesty", dom, "no checkout was touched");
check("docs-pass session active", dom, "docs pass");

/* Round 126: queue-slash scene — send-next refuses for
 * another session and mid-turn, unknown verb unrepeated,
 * status without prompt text, remove/edit mid-turn
 * (DEMO mock queue, labelled). */
dom = dumpDom("?scene=queue-slash");
check("queue-slash scene is DEMO-labelled", dom, "DEMO");
check("panel-only problem explained", dom,
  "managing queued prompts was");
check("model problem explained", dom,
  "typing /queue went to the model");
check("other-session refusal stated", dom,
  "refused a head queued");
check("other transcript stated", dom,
  "landing it in");
check("verb refusal stated", dom, "an unknown verb and a mid-turn send-next");
check("text kept stated", dom, "refused with the text kept in the composer");
check("secret verb never rendered", dom, "frobnicate", false);
check("status stated", dom, "bare /queue reported the three held prompts");
check("status no text stated", dom, "without repeating");
check("remove stated", dom, "/queue remove 2 dropped one mid-turn");
check("edit stated", dom, "/queue edit 1 moved the first back into the");
check("one left stated", dom, "one left queued");
check("mid-turn stated", dom, "act ");
check("send-next waits stated", dom, "send-next waits");
check("in-memory stated", dom, "in-memory only, never stored");
check("composer holds edited prompt", dom,
  "Then update the changelog for the parser change</textarea>");
check("edit toast visible", dom, "back in the composer");
check("toast count", dom, "1 left in the queue");
check("queue panel shows remaining", dom, "Finally summarise what changed");
check("removed prompt gone from panel", dom,
  "And check the lexer for the same pattern", false);


/* Round 127: attach-slash scene — typed path refused
 * unrepeated, status/remove/clear through the real
 * handlers, picker opener intercepted, cap guard
 * (DEMO mock images, labelled). */
dom = dumpDom("?scene=attach-slash");
check("attach-slash scene is DEMO-labelled", dom, "DEMO");
check("button-only problem explained", dom,
  "staging was the Attach button");
check("model problem explained", dom,
  "typing /attach went to the model");
check("path refusal stated", dom,
  "a typed path refused without being");
check("path unrepeated stated", dom,
  "repeated and changed nothing");
check("secret path never rendered", dom,
  "secret-screenshot", false);
check("status stated", dom,
  "/attach status reported the three staged");
check("status fields stated", dom,
  "by number, name, type and size");
check("range refusal stated", dom,
  "/attach remove 9 refused past the end");
check("remove stated", dom,
  "/attach remove 2 dropped the settings page");
check("clear stated", dom,
  "/attach clear dropped the rest in one go");
check("re-staged stated", dom,
  "two mock images were then re-staged");
check("picker stated", dom,
  "bare /attach reached the same picker");
check("intercept stated", dom,
  "its click");
check("no dialog stated", dom, "no file dialog opened");
check("cap stated", dom, "at four staged the picker stayed shut");
check("draft stated", dom, "belong to this");
check("in-memory stated", dom, "in-memory only until sent");
check("vision stated", dom, "vision-capable model");
check("composer holds the command", dom,
  "/attach status</textarea>");
check("status toast visible", dom, "Staged images (2 of 4");
check("toast names first", dom, "1. error-dialog.png");
check("toast names second", dom, "2. settings-page.png");
check("strip shows first chip", dom, "error-dialog.png");
check("removed chip gone", dom, "lexer-output.png", false);


/* Round 128: history-slash scene — unknown verb refused
 * unrepeated, status without entry text, remove/clear
 * through the real handlers, mid-turn clear, valid
 * /history not recorded (DEMO mock entries, labelled). */
dom = dumpDom("?scene=history-slash");
check("history-slash scene is DEMO-labelled", dom, "DEMO");
check("no-clear problem explained", dom,
  "no way to inspect or clear it");
check("model problem explained", dom,
  "typing /history went to");
check("verb refusal stated", dom,
  "an unknown verb refused without being");
check("verb unrepeated stated", dom,
  "repeated and changed nothing");
check("secret verb never rendered", dom,
  "frobnicate-secret", false);
check("demo token never rendered", dom, "sk-demo", false);
check("status stated", dom,
  "/history status reported four entries");
check("status fields stated", dom,
  "newest-first by number, kind and size without");
check("range refusal stated", dom,
  "/history remove 9 refused past the end");
check("remove stated", dom,
  "/history remove 1 dropped the newest entry");
check("mid-turn clear stated", dom,
  "/history clear emptied the rest");
check("queue path stated", dom,
  "immediately through the mid-turn queue path");
check("re-seeded stated", dom,
  "three mock entries were then re-seeded");
check("valid not recorded stated", dom,
  "valid /history submit recorded nothing");
check("typo recorded stated", dom,
  "mistyped one was recorded so");
check("mid-turn stated", dom,
  "act immediately");
check("in-memory stated", dom,
  "in-memory only, never stored");
check("scope stated", dom,
  "leaves stored sessions, queued prompts and drafts");
check("composer holds the command", dom,
  "/history</textarea>");
check("status toast visible", dom, "Prompt history (3 of 50");
check("toast newest first", dom, "1. prompt,");
check("toast shell kind", dom, "!shell command");
check("toast no-repeat note", dom, "not repeated here");

/* Round 129: notify-slash scene \u2014 unknown verb refused
 * unrepeated, bare reports off, /notify on mid-turn through
 * the queue path syncing the checkbox, already-on instead
 * of toggling, shared simulated test, explicit off (DEMO,
 * labelled; no OS notification sent, nothing persisted). */
dom = dumpDom("?scene=notify-slash");
check("notify-slash scene is DEMO-labelled", dom, "DEMO");
check("no OS notification stated", dom,
  "no OS notification was sent and nothing persisted");
check("checkbox problem explained", dom,
  "was a Settings checkbox,");
check("model problem explained", dom,
  "typing /notify went to the model");
check("verb refusal stated", dom,
  "an unknown verb refused without being");
check("verb unrepeated stated", dom,
  "repeated and changed nothing");
check("secret verb never rendered", dom,
  "frobnicate-secret", false);
check("bare off stated", dom,
  "bare /notify reported it off (the default)");
check("mid-turn on stated", dom,
  "/notify on turned it on immediately through");
check("queue path stated", dom,
  "the mid-turn queue path and synced the Settings");
check("catch running turn stated", dom,
  "so it can catch the turn already");
check("already on stated", dom,
  "a second /notify on said already on instead");
check("no toggle stated", dom,
  "of toggling it back off");
check("test stated", dom,
  "/notify test ran the shared simulated test send");
check("explicit off stated", dom,
  "/notify off turned it off explicitly,");
check("already off stated", dom,
  "twice saying already off the second time");
check("default stated", dom, "In the app it is off by default");
check("hidden stated", dom,
  "while the window is hidden or");
check("generic stated", dom, "with fixed generic text");
check("privacy stated", dom,
  "reply text, titles and paths never leave the app");
check("composer holds the command", dom,
  "/notify</textarea>");
check("status toast visible", dom,
  "Turn-complete notification is on");
check("toast hidden rule", dom, "hidden or unfocused");
check("toast demo note", dom, "DEMO: simulated");


/* Round 130: tray-slash scene — unknown verb refused
 * unrepeated, bare reports off, /tray on mid-turn through
 * the queue path syncing the checkbox, already-on instead
 * of toggling, explicit off (DEMO, labelled; no tray icon
 * in a browser tab, nothing persisted). */
dom = dumpDom("?scene=tray-slash");
check("tray-slash scene is DEMO-labelled", dom, "DEMO");
check("no tray icon stated", dom,
  "no tray icon exists in a browser tab and nothing persisted");
check("checkbox problem explained", dom,
  "close-to-tray was a Settings checkbox only,");
check("model problem explained", dom,
  "typing /tray went to the model");
check("verb refusal stated", dom,
  "an unknown verb refused without being");
check("verb unrepeated stated", dom,
  "repeated and changed nothing");
check("secret verb never rendered", dom,
  "frobnicate-secret", false);
check("bare off stated", dom,
  "bare /tray reported it off (the default)");
check("mid-turn on stated", dom,
  "/tray on turned it on immediately through");
check("queue path stated", dom,
  "the mid-turn queue path and synced the Settings");
check("already on stated", dom,
  "a second /tray on said already on instead");
check("no toggle stated", dom,
  "of toggling it back off");
check("explicit off stated", dom,
  "/tray off turned it off explicitly,");
check("already off stated", dom,
  "twice saying already off the second time");
check("default stated", dom, "In the app it is off by default");
check("closing quits stated", dom, "so closing");
check("tray exists condition stated", dom,
  "only hides the window while a tray icon");
check("no-tray still quits stated", dom,
  "preference is saved but closing still quits");
check("no way back stated", dom,
  "never hidden with no way back");
check("composer holds the command", dom,
  "/tray</textarea>");
check("status toast visible", dom,
  "Close-to-tray is on");
check("toast demo note", dom, "DEMO: simulated");
check("toast nothing persisted", dom, "nothing is persisted");


/* Round 131: update-slash scene — unknown verb refused
 * unrepeated checking nothing, bare reports not-checked-yet
 * contacting nothing, second check while running invokes
 * nothing, /update check opens Settings to Updates caching
 * the not-configured verdict, bare then reports it (DEMO,
 * labelled; simulated verdict, nothing contacted, nothing
 * downloaded or installed). */
dom = dumpDom("?scene=update-slash");
check("update-slash scene is DEMO-labelled", dom, "DEMO");
check("simulated stated", dom,
  "simulated verdict, nothing was contacted and nothing downloaded or");
check("button problem explained", dom,
  "checking for updates was a Settings");
check("model problem explained", dom,
  "typing /update went to the model");
check("verb refusal stated", dom,
  "an unknown verb refused without being");
check("verb unrepeated stated", dom,
  "repeated and checked nothing");
check("secret verb never rendered", dom,
  "frobnicate-secret", false);
check("bare unchecked stated", dom,
  "bare /update reported not checked yet this");
check("bare contacts nothing stated", dom,
  "session and contacted nothing");
check("never up-to-date stated", dom,
  "never dressed as up to date");
check("second check stated", dom,
  "a second check while one was running said");
check("already running stated", dom,
  "already running and invoked nothing");
check("typed check stated", dom,
  "/update check opened Settings to Updates");
check("cached verdict stated", dom,
  "cached the not-configured verdict");
check("bare cached stated", dom,
  "bare /update then reported that cached");
check("still contacts nothing stated", dom,
  "verdict, still contacting nothing");
check("check only stated", dom, "In the app it is check only");
check("no endpoint stated", dom,
  "no endpoint is configured by default, so a check makes no");
check("not configured stated", dom,
  "request and says not configured instead of");
check("no install stated", dom,
  "nothing can download or install itself");
check("composer holds the command", dom,
  "/update</textarea>");
check("status toast visible", dom,
  "Update check: not configured");
check("toast latest caveat", dom,
  "does not say it is the latest version");
check("toast demo note", dom, "DEMO: simulated verdict");

/* Round 132: setup-slash scene — unknown step refused
 * unrepeated opening nothing, permission/turn guards,
 * /setup key opens at Model + API key, /setup folder jumps
 * the open wizard, /setup permissions lands last (DEMO,
 * labelled; keys discarded, folder needs the backend). */
dom = dumpDom("?scene=setup-slash");
check("setup-slash scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "keys discarded, folder picking needs the desktop backend");
check("button problem explained", dom,
  "re-running the wizard was a Settings button");
check("model problem explained", dom,
  "typing /setup went to the model");
check("step refusal stated", dom,
  "an unknown step refused without being");
check("step unrepeated stated", dom,
  "repeated and opened nothing");
check("secret step never rendered", dom,
  "frobnicate-secret", false);
check("permission guard stated", dom,
  "a waiting permission prompt refused first");
check("turn guard stated", dom,
  "a running turn refused because the key and");
check("typed key stated", dom,
  "/setup key opened the wizard at Model + API");
check("empty field stated", dom, "key with the field empty");
check("folder jump stated", dom,
  "/setup folder jumped the open wizard to the");
check("opening changes nothing stated", dom,
  "opening the wizard changes nothing");
check("only picks stated", dom,
  "only what you pick, save or choose");
check("keyring stated", dom,
  "the OS keyring and never browser storage");
check("done marking stated", dom,
  "Skip, Esc or finish mark it done so it stops");
check("wizard open at last step", dom, "Plan, Build, permissions");
check("step label", dom, "Step 4 of 4");
check("composer holds the command", dom,
  "/setup permissions</textarea>");
check("status toast visible", dom,
  "Setup wizard — step 4 of 4: Plan, Build, permissions");
check("toast opening caveat", dom,
  "Opening it changes nothing by itself");
check("toast demo note", dom,
  "DEMO: keys typed here are discarded");


/* Round 133: voice-slash scene — unknown word refused
 * unrepeated, /voice on refused naming the missing pieces,
 * /voice off says nothing running, bare reports mid-turn
 * (DEMO, labelled; no microphone accessed). */
dom = dumpDom("?scene=voice-slash");
check("voice-slash scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "simulated report; no microphone was accessed");
check("button problem explained", dom,
  "voice input was the composer stub button");
check("model problem explained", dom,
  "typing /voice went to the model");
check("word refusal stated", dom,
  "an unknown word refused without being");
check("word unrepeated stated", dom,
  "repeated and accessed nothing");
check("secret word never rendered", dom,
  "frobnicate-secret", false);
check("on refusal stated", dom,
  "/voice on refused naming the missing");
check("provider choice stated", dom,
  "transcription provider choice instead of pretending to listen");
check("off refusal stated", dom,
  "/voice off said nothing is running");
check("mid-turn stated", dom,
  "bare /voice reported the stub mid-turn");
check("queue path stated", dom, "through the queue path");
check("no mic stated", dom,
  "no microphone is accessed, nothing");
check("nothing recorded stated", dom,
  "is recorded, transcribed or sent");
check("not built stated", dom,
  "choice that are not built yet, so type instead");
check("composer holds the command", dom,
  "/voice status</textarea>");
check("status toast visible", dom,
  "Voice input is a stub — no microphone is accessed");
check("toast demo note", dom,
  "DEMO: this report is simulated too");

/* Round 134: status-slash scene — unknown word refused
 * unrepeated, bare reports the mock session/project/mode/
 * model mid-turn, nothing contacted (DEMO, labelled). */
dom = dumpDom("?scene=status-slash");
check("status-slash scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "simulated report over mock state; nothing was contacted");
check("scattered problem explained", dom,
  "sat in the sidebar, composer");
check("model problem explained", dom,
  "typing /status went");
check("billed prompt stated", dom, "to the model as a billed prompt");
check("word refusal stated", dom,
  "an unknown word refused without being");
check("word unrepeated stated", dom,
  "repeated and contacted nothing");
check("secret word never rendered", dom,
  "frobnicate-secret", false);
check("mid-turn stated", dom,
  "bare /status reported the mock session,");
check("queue path stated", dom, "through the queue path");
check("already-loaded stated", dom,
  "assembled only from");
check("already-loaded state stated", dom, "already-loaded UI state");
check("no check stated", dom,
  "no key, provider");
check("mcp not checked stated", dom,
  "or MCP server is checked, no usage is fetched");
check("copy stated", dom,
  "/status copy puts the");
check("doctor stated", dom,
  "diagnostics stay boc doctor in a terminal");
check("composer holds the command", dom,
  "/status show</textarea>");
check("status toast visible", dom,
  "Status — session “Fix the failing parser test” (demo-1)");
check("toast project", dom, "project ~/projects/parser");
check("toast honesty", dom,
  "nothing was contacted, no key, provider or MCP server was");
check("toast demo note", dom,
  "DEMO: mock session and model, simulated");

/* Round 135: mode-slash scene — unknown word refused
 * unrepeated changing nothing, /mode plan explicit and
 * already-on-repeat, /mode build mid-turn through the
 * queue path with a queued prompt keeping Plan (DEMO). */
dom = dumpDom("?scene=mode-slash");
check("mode-slash scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "simulated mode over mock state; nothing was sent to a model");
check("footer problem explained", dom,
  "Build was the footer buttons, Shift+Tab and a");
check("switch-and-send stated", dom,
  "palette toggle only, /plan and /build switch-and-");
check("billed prompt stated", dom, "billed prompt");
check("word refusal stated", dom,
  "an unknown word refused without being");
check("word unrepeated stated", dom,
  "repeated and changed nothing");
check("secret word never rendered", dom,
  "frobnicate-secret", false);
check("plan set stated", dom,
  "/mode plan set Plan (read-only) explicitly");
check("already stated", dom,
  "repeating it said already instead of");
check("no toggle back stated", dom, "toggling back to Build");
check("mid-turn stated", dom,
  "/mode build switched the next turn");
check("queue path stated", dom, "mid-turn through the queue path");
check("queued keeps mode stated", dom,
  "already-queued prompt kept Plan");
check("backend enforcement stated", dom,
  "enforcement is the backend's");
check("plan tools stated", dom,
  "Plan: read/search/git tools only, mutating calls");
check("no mcp stated", dom, "refused, no MCP tools; Build: full toolset gated");
check("composer holds the command", dom,
  "/mode status</textarea>");
check("mode toast visible", dom,
  "Mode \u2014 Build: the next turn offers the full toolset");
check("toast queued caveat", dom,
  "1 already-queued prompt keeps the mode it was queued under");
check("toast demo note", dom,
  "DEMO: simulated mode over mock state");

/* Round 136: context-slash scene — unknown word refused
 * unrepeated, open mid-turn waits with text kept, bare
 * reports the mock listing mid-turn (DEMO, labelled). */
dom = dumpDom("?scene=context-slash");
check("context-slash scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "mock listing; nothing was read from disk and no hook runs");
check("settings problem explained", dom,
  "commands are in force was a Settings section only");
check("billed prompt stated", dom,
  "typing /context went to the model as a billed");
check("word refusal stated", dom,
  "an unknown word refused without being");
check("word unrepeated stated", dom,
  "repeated and opened nothing");
check("secret word never rendered", dom,
  "frobnicate-secret", false);
check("open waits stated", dom,
  "/context open mid-turn waited with its text kept");
check("mid-turn stated", dom,
  "bare /context reported the mock listing");
check("queue path stated", dom, "mid-turn through the queue path");
check("listing only stated", dom,
  "it is a listing only");
check("no model stated", dom, "no model is");
check("no hook stated", dom, "contacted, no hook runs and nothing is changed");
check("bodies not repeated stated", dom,
  "bodies and hook commands are not repeated in the");
check("refresh stated", dom, "/context refresh re-discovers");
check("open stated", dom,
  "open shows paths and previews in Settings");
check("rediscover stated", dom,
  "next turn re-discovers context itself");
check("composer holds the command", dom,
  "/context refresh</textarea>");
check("context toast visible", dom,
  "Refreshed. Project context for ~/projects/parser (DEMO)");
check("toast counts", dom,
  "2 instruction files, 2 memory files, 3 skills (review, release-notes, team-review)");
check("toast hooks and commands", dom,
  "1/2 hooks active (project hooks disabled), 1/3 custom tools enabled (project tools disabled), 4 custom commands");
check("toast honesty", dom,
  "no model was contacted, no hook ran");
check("toast demo note", dom, "DEMO: mock listing");

/* Round 137: drafts-slash scene — unknown verb refused
 * unrepeated, open mid-turn waits with text kept, bare lists
 * the other session's draft mid-turn without its text, then
 * open 1 switches with the draft back unsent (DEMO). */
dom = dumpDom("?scene=drafts-slash");
check("drafts-slash scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "mock sessions, in-memory only, nothing persists");
check("badge problem explained", dom,
  "composer drafts were a sidebar badge only");
check("billed prompt stated", dom,
  "typing /drafts went to the model as a billed prompt");
check("verb refusal stated", dom,
  "an unknown verb refused without being");
check("verb unrepeated stated", dom,
  "repeated and changed nothing");
check("secret verb never rendered", dom,
  "frobnicate-secret", false);
check("draft text never rendered", dom,
  "marker-secret", false);
check("swap stated", dom,
  "switching sessions kept each draft with its");
check("open waits stated", dom,
  "/drafts open mid-turn waited with its text kept");
check("mid-turn stated", dom,
  "bare /drafts listed the other session's");
check("queue path stated", dom, "mid-turn through the queue path");
check("no text repeated stated", dom,
  "without repeating its text");
check("opened stated", dom,
  "then /drafts open 1 switched here with the");
check("unsent stated", dom, "draft back in the composer, unsent");
check("remove stated", dom, "drops one draft");
check("clear stated", dom, "/drafts clear drops them all");
check("no recovery stated", dom,
  "draft cannot be recovered (never stored, not in");
check("current composer stated", dom,
  "current composer is never counted or cleared");
check("composer holds the command", dom,
  "/drafts open 1</textarea>");
check("open toast visible", dom,
  "Opened \u201cAdd MCP one-click connect\u201d");
check("toast unsent", dom, "back in the composer, unsent");
check("toast no prompt sent", dom, "Switching sent no prompt");
check("toast demo note", dom,
  "DEMO: mock sessions, nothing persists");
check("opened session listed in sidebar", dom, "Add MCP one-click connect");

/* Round 138: jump-slash scene — unknown word and out-of-range
 * prompt refused scrolling nothing, prompt 6 mid-turn through
 * the queue path, top, status, next/prev stepping, then
 * prompt 2 landed outlined (DEMO). */
dom = dumpDom("?scene=jump-slash");
check("jump-slash scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "mock transcript, nothing");
check("pill problem explained", dom,
  "moving around a long transcript was the Latest");
check("billed prompt stated", dom,
  "typing /jump went to the model as a billed prompt");
check("verb refusal stated", dom,
  "an unknown word refused without being");
check("verb unrepeated stated", dom,
  "repeated and scrolled nothing");
check("secret verb never rendered", dom,
  "frobnicate-secret", false);
check("range refusal stated", dom,
  "/jump prompt 99 refused naming the 6 prompts");
check("mid-turn stated", dom,
  "/jump prompt 6 mid-turn landed on prompt 6");
check("queue path stated", dom, "of 6 through the queue path");
check("top stated", dom, "/jump top reached the very top");
check("status stated", dom,
  "/jump status counted the prompts");
check("bare latest stated", dom,
  "bare /jump is the Latest pill");
check("verbs stated", dom,
  "/jump first|last|next and /jump prompt");
check("mid-turn rule stated", dom,
  "every verb acts");
check("display only stated", dom,
  "it sends nothing,");
check("nothing stored stated", dom,
  "fetches nothing and changes nothing stored");
check("composer holds the command", dom,
  "/jump prompt 2</textarea>");
check("jump toast visible", dom, "Prompt 2 of 6");
check("toast display only", dom,
  "display only, nothing was sent or changed");
check("toast demo tail stated", dom,
  "nothing was sent or changed. DEMO: mock transcript");
check("toast demo note", dom,
  "DEMO: mock transcript, nothing ran");
check("landed prompt outlined", dom, "prompt-target");
check("final landing did not fail", dom,
  "did not land as staged", false);

/* Round 139: archived-slash scene — unknown word refused
 * unrepeated, hide-when-hidden, show mid-turn through the
 * queue path bringing the sidebar back, second show,
 * status, hide, then bare /archived shown again (DEMO). */
dom = dumpDom("?scene=archived-slash");
check("archived-slash scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "mock sessions, nothing");
check("toggle problem explained", dom,
  "sat behind the");
check("sidebar toggle named", dom,
  "sidebar's Archived (n) toggle only");
check("billed prompt stated", dom,
  "typing /archived went to the model as a billed prompt");
check("hidden start stated", dom,
  "two mock sessions started hidden behind");
check("verb refusal stated", dom,
  "an unknown word refused without being");
check("verb unrepeated stated", dom,
  "repeated and changed nothing");
check("secret verb never rendered", dom,
  "frobnicate-secret", false);
check("already hidden stated", dom,
  "/archived hide said already hidden instead of");
check("mid-turn stated", dom,
  "/archived show mid-turn through the queue");
check("sidebar back stated", dom,
  "expanded the section and brought the hidden");
check("second show stated", dom,
  "a second show said already shown");
check("status stated", dom,
  "/archived status counted them");
check("hide stated", dom,
  "/archived hide put the section away again");
check("bare show stated", dom, "Bare /archived shows them");
check("display only stated", dom,
  "showing or hiding archives, unarchives and deletes");
check("nothing stored stated", dom,
  "the choice is not stored");
check("switch waits stated", dom,
  "switching to one still waits for a running turn");
check("composer holds the command", dom,
  "/archived</textarea>");
check("archived toast visible", dom,
  "Archived sessions shown (2)");
check("toast display only", dom,
  "Display only: nothing was archived,");
check("toast demo note", dom,
  "DEMO: mock sessions, nothing persists");
check("archived section expanded", dom, "Hide archived (2)");
check("archived session listed", dom,
  "Add MCP one-click connect");
check("final show did not fail", dom,
  "did not show as staged", false);

/* Round 140: pinned-slash scene — unknown word refused
 * unrepeated, open 9 refused naming the count, bare
 * /pinned listing mid-turn through the queue path, open
 * waiting mid-turn with text kept, then open 2 switching
 * still pinned, bare /pinned listing again (DEMO). */
dom = dumpDom("?scene=pinned-slash");
check("pinned-slash scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "mock sessions, nothing");
check("sidebar-top problem explained", dom,
  "sat at the top of the");
check("no typed list stated", dom,
  "sidebar with no typed way to list or jump to them");
check("billed prompt stated", dom,
  "typing /pinned went to the model as a billed");
check("pinned start stated", dom,
  "two mock sessions started pinned at the");
check("verb refusal stated", dom,
  "an unknown word refused without being");
check("verb unrepeated stated", dom,
  "repeated and changed nothing");
check("secret verb never rendered", dom,
  "frobnicate-secret", false);
check("past-end stated", dom,
  "/pinned open 9 refused naming the 2 pinned");
check("mid-turn list stated", dom,
  "bare /pinned mid-turn through the queue");
check("sidebar order stated", dom,
  "path listed them in sidebar order");
check("open waited stated", dom,
  "/pinned open 2 mid-turn waited with its text");
check("opened stated", dom,
  "/pinned open 2 then switched to that");
check("still pinned stated", dom,
  "session, still pinned");
check("bare list stated", dom, "Bare /pinned lists them");
check("top is 1 stated", dom, "top is 1, the open one");
check("listing only stated", dom,
  "nothing is fetched,");
check("no unpin-all stated", dom,
  "there is no");
check("unpin-all verb stated", dom, "unpin-all verb");
check("composer holds the command", dom,
  "/pinned</textarea>");
check("pinned toast visible", dom,
  "Pinned sessions (2, sidebar order, top is 1)");
check("toast marks open session", dom, "(open now");
check("toast listing only", dom,
  "Listing only — nothing is fetched,");
check("toast demo note", dom,
  "DEMO: mock sessions, nothing persists");
check("pinned badge in sidebar", dom,
  'class="pin-badge">pinned</span>');
check("final list did not fail", dom,
  "did not list as staged", false);

/* Round 141: fork-prompt scene — malformed prompt word
 * refused unrepeated, prompt 9 refused naming the 3,
 * mid-turn waiting with text kept, stranded branch point
 * refused, then /fork prompt 1 opening a fork with only
 * the first exchange (DEMO). */
dom = dumpDom("?scene=fork-prompt");
check("fork-prompt scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "mock sessions, nothing");
check("whole-transcript problem explained", dom,
  "could only fork the whole");
check("terminal detour stated", dom,
  "meant the terminal");
check("word refusal stated", dom,
  "a malformed prompt word refused without");
check("word unrepeated stated", dom,
  "being repeated and forked nothing");
check("secret word never rendered", dom,
  "frobnicate-secret", false);
check("past-end stated", dom,
  "/fork prompt 9 refused naming the 3 prompts");
check("mid-turn wait stated", dom,
  "mid-turn /fork prompt 1 waited with its text kept");
check("stranded refusal stated", dom,
  "a branch point stranding a tool call");
check("stranded result stated", dom,
  "without its result was refused");
check("branch stated", dom,
  "/fork prompt 1 Strict branch opened this");
check("first exchange stated", dom,
  "fork holding only the first exchange");
check("original keeps all stated", dom,
  "original keeps all ten messages");
check("later messages stated", dom,
  "Later messages stay only in the original");
check("no task list stated", dom,
  "a truncated fork carries no task list");
check("usage never copied stated", dom,
  "recorded usage is never copied");
check("composer holds the command", dom,
  "/fork prompt 1</textarea>");
check("fork toast visible", dom,
  "forked from prompt 1 of 3");
check("toast kept count", dom,
  "kept the first 6 of 10 messages");
check("toast task list", dom,
  "the task list was not carried");
check("toast demo note", dom,
  "simulated — nothing persists");
check("fork in sidebar", dom, "Strict branch");
check("original in sidebar", dom,
  "Fix the failing parser test");
check("later prompt not in fork transcript", dom,
  "Now make it lenient everywhere", false);
check("branch did not fail", dom,
  "did not land as staged", false);


/* Round 142: edit-slash scene — replacement words refused
 * unrepeated opening nothing, prompt 9 refused naming
 * the 3, mid-turn waiting with text kept, /edit prompt 1
 * opening that editor, a second /edit refusing to stack,
 * Cancel keeping the transcript, then bare /edit opening
 * the latest prompt's editor (DEMO). */
dom = dumpDom("?scene=edit-slash");
check("edit-slash scene is DEMO-labelled", dom, "DEMO");
check("demo limits stated", dom,
  "mock transcript, nothing");
check("hover-only problem explained", dom,
  "hover Edit button only");
check("billed prompt stated", dom,
  "went to the model as a billed prompt");
check("word refusal stated", dom,
  "replacement words after /edit refused");
check("word unrepeated stated", dom,
  "without being repeated and opened nothing");
check("secret word never rendered", dom,
  "frobnicate-secret", false);
check("past-end stated", dom,
  "/edit prompt 9 refused naming the 3 prompts");
check("mid-turn wait stated", dom,
  "mid-turn /edit prompt 1 waited with its");
check("first editor stated", dom,
  "/edit prompt 1 opened that prompt's");
check("no stacking stated", dom,
  "a second /edit refused instead of stacking");
check("cancel stated", dom,
  "Cancel kept the transcript exactly as");
check("bare latest stated", dom,
  "Bare /edit edits the latest prompt");
check("opening changes nothing stated", dom,
  "opening the editor changes nothing");
check("save discards stated", dom,
  "only Save &amp; re-run discards everything after");
check("editor open on latest prompt", dom,
  "Actually keep strict mode for files.</textarea>");
check("editor save button", dom, "Save &amp; re-run");
check("edit toast visible", dom, "Editing prompt 3 of 3");
check("toast honesty", dom,
  "opening the editor changed nothing");
check("toast demo note", dom,
  "DEMO: mock transcript, nothing persists");
check("composer holds the command", dom,
  "/edit</textarea>");
check("original prompt still in transcript", dom,
  "Why is parser_test failing?");
check("editor did not fail", dom,
  "did not open as staged", false);

/* Round 143: copy-slash scene — unknown words and a bare
 * number refused unrepeated copying nothing, reply/prompt 9
 * refused naming the 3 of each, status counting 3 replies
 * and 3 prompts (empty tool steps not replies), mid-turn
 * bare /copy waiting with text kept while /copy prompt 1
 * copied immediately, /copy reply 1 taking raw Markdown,
 * bare /copy still the last reply, then /copy prompt 1
 * again for the shot (DEMO; clipboard writes captured by
 * the scene, no system clipboard touched). */
dom = dumpDom("?scene=copy-slash");
check("copy-slash scene is DEMO-labelled", dom, "DEMO");
check("clipboard capture stated", dom,
  "scene captured the clipboard writes");
check("no system clipboard stated", dom,
  "no system clipboard was touched");
check("hover-only problem explained", dom,
  "hover Copy button");
check("last-reply limit explained", dom,
  "/copy reached just the last reply");
check("word refusal stated", dom,
  "unknown words after /copy refused");
check("word unrepeated stated", dom,
  "without being repeated and copied nothing");
check("secret word never rendered", dom,
  "frobnicate-secret", false);
check("bare number stated", dom,
  "a bare number refused as ambiguous");
check("past-end stated", dom,
  "/copy reply 9 and /copy prompt 9 refused");
check("status stated", dom,
  "/copy status counted 3 replies and 3 prompts");
check("empty steps not replies stated", dom,
  "the empty tool steps are not replies");
check("mid-turn wait stated", dom,
  "mid-turn bare /copy waited with its text kept");
check("prompt mid-turn stated", dom,
  "/copy prompt 1 copied that prompt");
check("reply one stated", dom,
  "/copy reply 1 took the first reply as");
check("raw markdown stated", dom,
  "raw Markdown, reasoning excluded");
check("bare last stated", dom,
  "bare /copy still takes the last reply");
check("copy toast visible", dom,
  "Prompt 1 of 3 to clipboard");
check("composer holds the command", dom,
  "/copy prompt 1</textarea>");
check("original prompt still in transcript", dom,
  "Why is parser_test failing?");
check("copy did not fail", dom,
  "did not land as staged", false);

/* Round 144: compact-keep scene — unknown words refused
 * unrepeated changing nothing, /compact preview keep 2
 * reporting exact counts with no dialog and no change,
 * mid-turn waiting with text kept, then /compact keep 2
 * opening the confirm naming the 2 kept, Cancel keeping
 * the transcript, and the confirm up again for the shot
 * (DEMO mock transcript). */
dom = dumpDom("?scene=compact-keep");
check("compact-keep scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom,
  "mock transcript, nothing");
check("fixed tail explained", dom,
  "kept tail was fixed at the 6");
check("terminal detour explained", dom,
  "a chosen tail meant the");
check("word refusal stated", dom,
  "unknown words after /compact refused");
check("word unrepeated stated", dom,
  "without being repeated and changed nothing");
check("secret word never rendered", dom,
  "frobnicate-secret", false);
check("preview stated", dom,
  "/compact preview keep 2 reported the exact");
check("preview no dialog stated", dom,
  "counts with no dialog and no change");
check("mid-turn wait stated", dom,
  "mid-turn /compact keep 2 waited with its text kept");
check("confirm stated", dom,
  "/compact keep 2 opened the confirm naming");
check("cancel stated", dom,
  "Cancel kept the transcript exactly as it was");
check("bare unchanged stated", dom,
  "Bare /compact still keeps 6 and asks first");
check("keep zero stated", dom,
  "keep 0 keeps none of the non-system history verbatim");
check("confirm dialog up", dom,
  "Compact this session's history?");
check("confirm names the tail", dom,
  "system messages and the 2 most recent");
check("confirm honesty", dom,
  "no model is contacted, nothing is billed");
check("confirm demo note", dom,
  "DEMO: simulated on the mock transcript");
check("composer holds the command", dom,
  "/compact keep 2</textarea>");
check("compact did not fail", dom,
  "did not open as staged", false);

/* Round 145: thinking-slash scene — unknown words refused
 * unrepeated changing nothing, status counting the rendered
 * blocks, hide twice not toggling back, show acting
 * mid-turn through queueSubmit, status toast up for the
 * shot (DEMO mock reasoning). */
dom = dumpDom("?scene=thinking-slash");
check("thinking-slash scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock reasoning,");
check("toggle-only explained", dom, "reasoning blocks were toggle-only");
check("word refusal stated", dom,
  "unknown words after /thinking refused");
check("word unrepeated stated", dom,
  "without being repeated and changed nothing");
check("secret word never rendered", dom, "frobnicate-secret", false);
check("status counted stated", dom,
  "/thinking status counted the 2 rendered blocks");
check("hide twice stated", dom,
  "hiding again said");
check("already hidden stated", dom,
  "already hidden instead of toggling back");
check("mid-turn show stated", dom,
  "/thinking show acted immediately mid-turn");
check("bare toggle stated", dom, "Bare /thinking still toggles");
check("display only stated", dom,
  "reasoning stays stored and is never sent back");
check("status toast visible", dom, "Thinking is shown");
check("toast counts blocks", dom, "2 reasoning block(s) rendered");
check("toast demo note", dom, "DEMO: mock reasoning, nothing persists");
check("thinking block rendered", dom, "thinking-block");
check("composer holds the command", dom, "/thinking status</textarea>");
check("thinking did not fail", dom, "did not land as staged", false);

/* Round 146: details-slash scene — unknown words refused
 * unrepeated changing nothing, status counting 0 of 3 then
 * 1 of 3 after a hand-opened card (preference hidden),
 * explicit hide re-collapsing it anyway, show acting
 * mid-turn through queueSubmit, status toast up for the
 * shot (DEMO mock tool calls). */
dom = dumpDom("?scene=details-slash");
check("details-slash scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock tool calls,");
check("no-status explained", dom, "tool-card details");
check("word refusal stated", dom,
  "unknown words after /details refused");
check("word unrepeated stated", dom,
  "without being repeated and changed nothing");
check("secret word never rendered", dom, "frobnicate-secret", false);
check("status counted stated", dom,
  "/details status counted 0 of 3 expanded");
check("override counted stated", dom,
  "a hand-opened card made status say 1 of 3");
check("preference honesty stated", dom,
  "while the preference stayed hidden");
check("re-apply stated", dom,
  "/details hide re-collapsed it anyway");
check("already-hidden gone stated", dom,
  "instead of saying already hidden");
check("mid-turn show stated", dom,
  "/details show acted immediately");
check("bare toggle stated", dom, "Bare /details still toggles");
check("display only stated", dom,
  "nothing is stored in the session");
check("status toast visible", dom, "Tool details are shown");
check("toast counts cards", dom,
  "3 of 3 expandable tool card(s)");
check("toast demo note", dom,
  "DEMO: mock tool calls, nothing persists");
check("tool card rendered", dom, "tool-card");
check("composer holds the command", dom,
  "/details status</textarea>");
check("details did not fail", dom,
  "did not land as staged", false);

/* Round 147: theme-slash scene — unknown words refused
 * unrepeated changing nothing, status reporting the pinned
 * dark preference, setting dark again saying already,
 * system following the OS, toggle acting mid-turn through
 * queueSubmit and pinning the opposite of the resolved
 * theme, nothing written to storage, light status toast up
 * for the shot (DEMO mock transcript). */
dom = dumpDom("?scene=theme-slash");
check("theme-slash scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock transcript,");
check("no-status explained", dom, "the theme had no status");
check("pinning cost stated", dom, "toggling and pinning it");
check("word refusal stated", dom,
  "unknown words after /theme refused");
check("word unrepeated stated", dom,
  "without being repeated and changed nothing");
check("secret word never rendered", dom, "frobnicate-secret", false);
check("status reported stated", dom,
  "/theme status reported the pinned dark");
check("terminal honesty stated", dom,
  "dark terminal panel");
check("already stated", dom,
  "setting dark again said already");
check("no toggle-back stated", dom, "instead of toggling back");
check("system stated", dom, "/theme system followed the OS live");
check("mid-turn toggle stated", dom,
  "/theme toggle acted immediately");
check("pin opposite stated", dom,
  "pinned the opposite of what system resolved to");
check("storage honesty stated", dom,
  "nothing was written to storage");
check("bare toggle stated", dom, "Bare /theme still toggles");
check("display only stated", dom, "display only");
check("status toast visible", dom, "Theme preference is light");
check("toast pinned stated", dom, "pinned explicitly");
check("toast demo note", dom, "DEMO: nothing persists");
check("light theme applied", dom, 'data-theme="light"');
check("composer holds the command", dom,
  "/theme status</textarea>");
check("theme did not fail", dom, "did not land as staged", false);

/* Round 148: tasks-status scene — edit-shaped words refused
 * unrepeated changing nothing, status counting by status
 * and naming shown/collapsed/hidden panel states, show
 * uncollapsing, hide twice saying already hidden, show and
 * /todos status acting mid-turn through queueSubmit, status
 * toast up for the shot (DEMO mock tasks). */
dom = dumpDom("?scene=tasks-status");
check("tasks-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock tasks,");
check("no-status explained", dom, "the task panel had no status");
check("toggle cost stated", dom,
  "toggling it and flipping it back");
check("word refusal stated", dom,
  "an edit-shaped word after /tasks refused");
check("word unrepeated stated", dom,
  "without being repeated and changed nothing");
check("secret word never rendered", dom, "ship it-secret", false);
check("status counts stated", dom,
  "/tasks status counted 2 of 4 done");
check("in-progress stated", dom, "1 in");
check("collapsed stated", dom,
  "named collapsed");
check("uncollapse stated", dom, "/tasks show uncollapsed it");
check("already-hidden stated", dom,
  "hiding twice said already hidden");
check("hidden status stated", dom,
  "status then named the hidden panel");
check("mid-turn stated", dom,
  "/tasks show and /todos status acted");
check("queue path stated", dom,
  "immediately mid-turn through the queue path");
check("bare toggle stated", dom, "Bare /tasks still toggles");
check("read-only stated", dom,
  "agent-maintained and read-only here");
check("status toast visible", dom, "Task list: 2 of 4 done");
check("toast counts stated", dom, "1 in progress, 1 pending");
check("toast panel stated", dom, "The panel is shown");
check("toast demo note", dom,
  "DEMO: mock tasks, nothing is stored");
check("task panel rendered", dom, "todo-panel");
check("composer holds the command", dom,
  "/tasks status</textarea>");
check("tasks status did not fail", dom,
  "did not land as staged", false);

/* Round 149: find-slash scene — closed status/next refuse
 * honestly, -- status searches the verb word itself, close
 * twice says already, status counts without repeating the
 * query, next/prev/first/last step with wrap, a phrase
 * containing a verb searches verbatim, next/status act
 * mid-turn through queueSubmit, status toast up for the
 * shot (DEMO mock transcript). */
dom = dumpDom("?scene=find-slash");
check("find-slash scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock transcript,");
check("buttons/keys explained", dom,
  "meant the find bar's buttons/keys");
check("queue refusal stated", dom,
  "mid-turn /find refused to queue");
check("closed stated", dom,
  "closed status reported honestly");
check("nothing to step stated", dom,
  "next refused with nothing to step through");
check("literal verb stated", dom,
  "/find -- status searched the verb word");
check("already closed stated", dom,
  "closing twice said already closed");
check("status counts stated", dom,
  "/find status counted match 1 of");
check("query unrepeated stated", dom,
  "without repeating the query");
check("stepping stated", dom,
  "next/prev/first/last stepped with");
check("wrap stated", dom, "wrap-around");
check("phrase stated", dom,
  "a phrase containing a verb still searched");
check("no matches stated", dom, "reported no matches");
check("mid-turn stated", dom,
  "/find next and /find status acted");
check("queue path stated", dom,
  "immediately mid-turn through the queue path");
check("invalid kept stated", dom,
  "an invalid /find -- kept its text");
check("bare opens stated", dom,
  "Bare /find still opens the bar");
check("display only stated", dom, "nothing is stored");
check("status toast visible", dom, "Find: match 2 of");
check("toast scope stated", dom,
  "this session's rendered transcript only");
check("toast demo note", dom,
  "DEMO: mock transcript, nothing ran");
check("find bar rendered", dom, "find-bar");
check("highlights rendered", dom, "find-hit");
check("composer holds the command", dom,
  "/find status</textarea>");
check("find verbs did not fail", dom,
  "did not land as staged", false);

/* Round 150: sidebar-status scene — unknown word refuses
 * unrepeated changing nothing, status reports shown then
 * hidden naming the width default, hide twice says
 * already, show/toggle/status act mid-turn through
 * queueSubmit, invalid word keeps its text, status toast
 * up for the shot (DEMO mock sessions). */
dom = dumpDom("?scene=sidebar-status");
check("sidebar-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock");
check("toggle-back problem explained", dom,
  "meant toggling it");
check("queue refusal stated", dom,
  "mid-turn /sidebar refused");
check("refusal stated", dom,
  "an unknown word refused without being");
check("refusal unchanged stated", dom,
  "repeated and changed nothing");
check("shown status stated", dom,
  "/sidebar status reported it shown");
check("width default stated", dom,
  "width default in force");
check("hide stated", dom, "/sidebar hide hid it");
check("already hidden stated", dom,
  "hiding twice said");
check("hidden status stated", dom,
  "status then reported it");
check("put away stated", dom, "put away, not changed");
check("mid-turn stated", dom,
  "/sidebar show, toggle and status acted");
check("queue path stated", dom,
  "immediately mid-turn through the queue path");
check("invalid kept stated", dom,
  "an invalid word kept its text there");
check("bare toggles stated", dom,
  "Bare /sidebar still toggles like Ctrl+B");
check("not stored stated", dom, "choice is not stored");
check("status toast visible", dom, "Sidebar: shown");
check("toast default stated", dom, "by default");
check("toast demo note", dom, "DEMO: mock sessions");
check("composer holds the command", dom,
  "/sidebar status</textarea>");
check("sidebar visible at end", dom, "sidebar-hidden", false);
check("toggle aria pressed", dom, 'id="toggle-sidebar" class="btn btn-icon" aria-label="Toggle sidebar (Ctrl+B)" aria-pressed="true"');
check("sidebar verbs did not fail", dom,
  "did not land as staged", false);

/* Round 151: diff-status scene — unknown name refuses
 * unrepeated opening nothing, status counts files/+/-
 * and the review open then hidden, hide twice says
 * already, show/toggle/jump/status act mid-turn through
 * queueSubmit, unknown name keeps its text, status toast
 * up for the shot (DEMO mock diff + mock review). */
dom = dumpDom("?scene=diff-status");
check("diff-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock diff and");
check("mock review stated", dom, "mock review, display only");
check("eye problem explained", dom, "opening it and reading by eye");
check("queue refusal stated", dom, "mid-turn /diff");
check("refusal stated", dom,
  "an unknown name refused without being");
check("refusal unchanged stated", dom,
  "repeated and opened nothing");
check("open status stated", dom, "/diff status counted 3 files");
check("plus-minus stated", dom, "lines and the latest-edit review's");
check("review stated", dom, "2 hunks, 1 rejected");
check("hide stated", dom, "/diff hide hid it");
check("already hidden stated", dom, "hiding twice said already");
check("hidden status stated", dom, "status then reported it hidden");
check("put away stated", dom, "put away, not changed");
check("mid-turn stated", dom,
  "/diff show, toggle, a file jump and");
check("queue path stated", dom,
  "immediately mid-turn through the queue path");
check("invalid kept stated", dom,
  "an unknown name kept its text there");
check("bare toggles stated", dom, "Bare /diff still toggles");
check("applies nothing stated", dom,
  "status applies no");
check("apply waits stated", dom,
  "it waits for a running turn");
check("status toast visible", dom, "Diff: open");
check("toast files stated", dom, "3 files (+3");
check("toast review stated", dom,
  "Latest-edit review loaded: src/main.rs");
check("toast demo note", dom, "DEMO: mock diff");
check("diff pane rendered", dom, "diff-pane");
check("jump target marked", dom, "diff-jump-target");
check("composer holds the command", dom,
  "/diff status</textarea>");
check("diff verbs did not fail", dom,
  "did not land as staged", false);

/* Round 152: terminal-status scene — unknown name refuses
 * unrepeated opening nothing, status lists tabs/active/
 * exited hidden then open, hide twice says already,
 * show/toggle/select/new/status act mid-turn through
 * queueSubmit, unknown name keeps its text, status toast
 * up for the shot (DEMO mock tabs, echo only). */
dom = dumpDom("?scene=terminal-status");
check("terminal-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock tabs,");
check("echo only stated", dom, "echo only, nothing was run");
check("eye problem explained", dom,
  "reading the tab strip by eye");
check("queue refusal stated", dom, "mid-turn /terminal refused");
check("refusal stated", dom,
  "an unknown name refused without being");
check("refusal unchanged stated", dom,
  "repeated and opened nothing");
check("hidden status stated", dom,
  "/terminal status listed 3 tabs hidden");
check("active stated", dom, "tests active");
check("exited stated", dom, "server shell exited");
check("put away stated", dom, "put away, not killed");
check("already hidden stated", dom,
  "hiding twice said already hidden");
check("mid-turn stated", dom,
  "/terminal show, toggle, a tab select,");
check("new mid-turn stated", dom, "new logs and status acted");
check("queue path stated", dom,
  "immediately mid-turn through the queue path");
check("invalid kept stated", dom,
  "an unknown name kept its text there");
check("bare toggles stated", dom, "Bare /terminal still toggles");
check("status scope stated", dom, "status opens,");
check("no command stated", dom, "sends no");
check("no output stated", dom, "repeats no output");
check("status toast visible", dom, "Terminal: open");
check("toast tabs stated", dom, "4 tabs, active tab 4 of 4");
check("toast logs stated", dom, "logs");
check("toast exited stated", dom, "3. server (exited)");
check("toast demo note", dom, "DEMO: mock tabs, echo only");
check("terminal panel rendered", dom, "terminal-panel");
check("composer holds the command", dom,
  "/terminal status</textarea>");
check("terminal verbs did not fail", dom,
  "did not land as staged", false);

/* Round 153: mcp-status scene — status before load says
 * not loaded (not proof none connected), invalid filter
 * refuses unrepeated opening nothing, status counts the
 * connected mock server hidden (put away, not
 * disconnected), hide twice says already, status/hide act
 * mid-turn through queueSubmit while show/filter wait
 * with text kept, status toast up over the open catalog
 * for the shot (DEMO mock catalog, nothing connects). */
dom = dumpDom("?scene=mcp-status");
check("mcp-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock catalog,");
check("nothing connects stated", dom, "nothing connects");
check("eye problem explained", dom,
  "reading the cards by eye");
check("queue refusal stated", dom, "mid-turn /mcp refused");
check("not loaded stated", dom, "has not loaded yet");
check("not proof stated", dom,
  "not proof nothing is connected");
check("refusal stated", dom,
  "an over-100-character filter refused without");
check("refusal unchanged stated", dom,
  "being repeated and opened nothing");
check("connected count stated", dom,
  "status counted 1 connected");
check("catalog size stated", dom, "of 11 servers (catalog + installed)");
check("put away stated", dom, "put away, not disconnected");
check("already hidden stated", dom,
  "hiding twice said already hidden");
check("mid-turn stated", dom,
  "status and hide acted immediately");
check("queue path stated", dom,
  "mid-turn through the queue path");
check("waits stated", dom,
  "show and a filter waited with their");
check("text kept stated", dom, "text kept");
check("bare opens stated", dom, "Bare /mcp still opens");
check("status scope stated", dom,
  "status only reports the");
check("no contact stated", dom,
  "contacts, connects and disconnects nothing");
check("no filter repeat stated", dom,
  "repeats no filter text");
check("status toast visible", dom, "MCP: catalog open");
check("toast connected stated", dom,
  "1 connected (Filesystem (3 tools))");
check("toast size stated", dom, "of 11 servers (catalog + installed)");
check("toast demo note", dom,
  "DEMO: mock catalog, nothing connects");
check("catalog rendered", dom, "mcp-modal");
check("composer holds the command", dom,
  "/mcp status</textarea>");
check("mcp verbs did not fail", dom,
  "did not land as staged", false);

/* Round 154: permissions-status scene — status before
 * load says not loaded (not proof no custom rule exists),
 * a tool name refuses unrepeated opening nothing, status
 * counts the mock rules hidden (put away, not changed)
 * without repeating the pattern, hide twice says already,
 * status/hide act mid-turn through queueSubmit while
 * show/bare wait with text kept, status toast up over
 * Settings at the rules for the shot (DEMO mock rules,
 * nothing persists). */
dom = dumpDom("?scene=permissions-status");
check("permissions-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock");
check("nothing persists stated", dom, "nothing persists");
check("eye problem explained", dom,
  "reading the list by eye");
check("queue refusal stated", dom,
  "mid-turn /permissions refused");
check("not loaded stated", dom, "have not loaded yet");
check("not proof stated", dom,
  "not proof no custom rule exists");
check("refusal stated", dom,
  "a tool name refused without being repeated");
check("refusal unchanged stated", dom,
  "and opened nothing");
check("rule count stated", dom,
  "status counted 21 rules already loaded");
check("decision counts stated", dom,
  "11 allow, 10 ask, 0 deny");
check("custom allows stated", dom, "2 custom allows");
check("pattern scope stated", dom,
  "1 pattern-scoped, pattern not repeated");
check("put away stated", dom, "put away, not changed");
check("already hidden stated", dom,
  "hiding twice said already hidden");
check("mid-turn stated", dom,
  "status and hide acted immediately");
check("queue path stated", dom,
  "mid-turn through the queue path");
check("waits stated", dom,
  "show and bare waited with their text kept");
check("bare opens stated", dom,
  "Bare /permissions still opens");
check("status scope stated", dom,
  "status only reports the rules already");
check("no reload stated", dom,
  "it opens, reloads and changes nothing");
check("no pattern repeat stated", dom,
  "repeats no rule pattern");
check("status toast visible", dom,
  "Permissions: Settings open");
check("toast counts stated", dom,
  "21 rules already loaded: 11 allow, 10 ask, 0 deny");
check("toast demo note", dom,
  "DEMO: mock rules, nothing persists");
check("settings rendered", dom, "settings-modal");
check("composer holds the command", dom,
  "/permissions status</textarea>");
check("permissions verbs did not fail", dom,
  "did not land as staged", false);

/* Round 155: settings-status scene — status reports
 * hidden + 11 sections, an unknown section refuses
 * unrepeated opening nothing, a typed-but-unsaved mock
 * key is counted by presence only (value never
 * repeated), hide changes no setting and names the
 * discard-on-reopen, hide twice says already,
 * status/hide act mid-turn through queueSubmit while
 * show, a section and bare wait with text kept, status
 * toast up over Settings for the shot (DEMO mock
 * settings, nothing persists). */
dom = dumpDom("?scene=settings-status");
check("settings-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock");
check("nothing persists stated", dom, "nothing persists");
check("report gap explained", dom,
  "could open Settings but not report");
check("queue refusal stated", dom,
  "mid-turn /settings refused");
check("hidden status stated", dom,
  "reported Settings hidden with its 11 sections");
check("no unsaved stated", dom,
  "no typed-but-unsaved key fields");
check("refusal stated", dom,
  "an unknown section refused without being repeated");
check("refusal unchanged stated", dom,
  "and opened nothing");
check("unsaved count stated", dom,
  "counted 1 typed-but-unsaved API-key field");
check("presence only stated", dom, "by presence only");
check("value never repeated stated", dom,
  "its value never repeated");
check("mock key value absent", dom, "demo-unsaved-key", false);
check("hide scope stated", dom, "hiding changed no setting");
check("discard stated", dom, "named the discard-on-reopen");
check("already hidden stated", dom,
  "hiding twice said already hidden");
check("mid-turn stated", dom,
  "status and hide acted immediately");
check("queue path stated", dom,
  "mid-turn through the queue path");
check("waits stated", dom,
  "show, a section and bare waited with their text kept");
check("bare opens stated", dom,
  "Bare /settings still opens it as left");
check("section opens stated", dom,
  "a section still opens scrolled there");
check("status scope stated", dom,
  "status only reports the modal and form state");
check("no reload stated", dom,
  "it opens, reloads and changes nothing");
check("no key repeat stated", dom, "repeats no key value");
check("status toast visible", dom, "Settings: open");
check("toast sections stated", dom, "11 sections (appearance");
check("toast demo note", dom,
  "DEMO: mock settings, nothing persists");
check("settings rendered", dom, "settings-modal");
check("composer holds the command", dom,
  "/settings status</textarea>");
check("settings verbs did not fail", dom,
  "did not land as staged", false);

/* Round 156: usage-status scene — status before any
 * load says not loaded (not proof no usage recorded),
 * an unknown word refuses unrepeated opening nothing,
 * status after a load reports the mock totals hidden
 * (put away, not changed) with unknown pricing
 * counted never guessed, /cost status answers, hide
 * twice says already, status/hide act mid-turn
 * through queueSubmit while show and bare wait with
 * text kept, status toast up over the panel for the
 * shot (DEMO mock usage, nothing persists). */
dom = dumpDom("?scene=usage-status");
check("usage-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock");
check("nothing persists stated", dom, "nothing persists");
check("argument refusal gap explained", dom,
  "every argument refused");
check("queue refusal stated", dom,
  "mid-turn /usage refused");
check("not-loaded stated", dom,
  "no summary has loaded yet");
check("not-proof stated", dom,
  "not proof no usage is recorded");
check("refusal stated", dom,
  "an unknown word refused without being");
check("refusal unchanged stated", dom,
  "and opened nothing");
check("unknown word absent", dom, "nope-word", false);
check("session totals stated", dom,
  "9 session calls, 147,400 tokens");
check("all totals stated", dom,
  "14 calls, 221,500 tokens all sessions");
check("unknown pricing stated", dom,
  "3 unknown-pricing calls counted, never");
check("put away stated", dom, "put away, not changed");
check("alias stated", dom, "/cost status answered too");
check("already hidden stated", dom,
  "hiding twice said already hidden");
check("mid-turn stated", dom,
  "status and hide acted immediately");
check("queue path stated", dom,
  "mid-turn through the queue path");
check("waits stated", dom,
  "show and bare waited with their text kept");
check("bare opens stated", dom,
  "Bare /usage still opens the panel");
check("refresh stated", dom, "refreshes it");
check("status scope stated", dom,
  "status only reports the summary");
check("no refresh stated", dom,
  "it opens, refreshes and changes nothing");
check("running step stated", dom,
  "a step still running is not in the numbers");
check("status toast visible", dom, "Usage: open");
check("toast totals stated", dom,
  "loaded session totals: 9 calls");
check("toast demo note", dom,
  "DEMO: mock usage, nothing persists");
check("usage rendered", dom, "usage-modal");
/* Round 272: by-kind split + kinded recent rows
 * render from the DEMO mock (title/summary jobs
 * beside turn steps). */
check("usage by-kind split", dom, "By kind:");
check("usage summary job row", dom, "summary job");
check("usage title job row", dom, "title job");
check("usage subagent row", dom, "subagent \u00b7");
check("usage subagent kind split", dom, "subagent 2 calls");
/* Round 275: the mock subagent row is attributed
 * to demo-child-1 (parent-owned, counted once). */
check("usage child scope stated", dom,
  "subagent \u00b7 child session \u00b7");
check("composer holds the command", dom,
  "/usage status</textarea>");
check("usage verbs did not fail", dom,
  "did not land as staged", false);

/* Round 285: usage scene — the panel with a loaded
 * stats slice (last 7 days UTC, this project; DEMO
 * mock slice, labelled, nothing persists) beside the
 * all-time by-model table. */
dom = dumpDom("?scene=usage");
check("usage scene DEMO-labelled", dom, "DEMO");
check("stats slice heading", dom, "Stats slice");
check("stats window controls", dom, "Today (UTC)");
check("stats project toggle", dom, "This project only");
check("stats slice label", dom,
  "last 7 days (UTC) \u00b7 this project");
check("stats slice totals", dom, "104,500 tokens");
check("stats slice meta", dom, "active day(s) (UTC)");
check("stats mock labelled", dom,
  "DEMO: mock slice, nothing persists");
check("all-time table labelled", dom,
  "By model (all sessions, all time)");
/* Round 286: the slice's tool-outcome table (DEMO
 * mock rows for last-7-days this-project). */
check("stats tools heading", dom, "Tools in this slice");
check("stats tools table", dom, "usage-stats-tools-table");
check("stats tools top row", dom, "read_file");
check("stats tools error rate", dom, "25.0%");
check("stats tools recording stated", dom,
  "tool name + ok/error only");
check("stats tools denied stated", dom,
  "errors include denied/refused calls");
/* Round 287: cache/reasoning split on the cards
 * and slice (DEMO mock split, inside prompt/
 * completion, cost at the input rate). */
check("usage split card", dom, "usage-split");
check("usage split cache read", dom, "cache read 90,000");
check("usage split share", dom, "66.2% of reported prompt");
check("usage split reasoning", dom, "reasoning 12,100");
check("usage split slice", dom, "cache read 41,000");
check("usage split cost honesty", dom,
  "no cache price known here");
/* Round 288: This year (UTC) preset beside the
 * day windows, whole-calendar-year note stated. */
check("stats year preset", dom, "This year (UTC)");
check("stats year note", dom, "whole UTC calendar");

/* Round 157: connect-status scene — status reports the
 * mock key presence (2 of 5 named, custom separate)
 * with Settings hidden, an unknown word refuses
 * unrepeated checking/opening nothing, a typed-but-
 * unsaved mock key is counted by presence only and
 * left in place (value absent from the DOM after the
 * reopen discards it), status acts mid-turn through
 * queueSubmit while a provider and bare wait with text
 * kept, status toast up over Settings at the key field
 * for the shot (DEMO mock key presence, nothing
 * persists). */
dom = dumpDom("?scene=connect-status");
check("connect-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock key presence");
check("nothing persists stated", dom, "nothing persists");
check("open-first gap explained", dom,
  "could open a key field but not report presence");
check("badge-reading gap stated", dom,
  "reading saved badges by eye");
check("discard gap stated", dom,
  "discarding typed-but-unsaved keys");
check("queue refusal stated", dom,
  "mid-turn /connect refused");
check("presence count stated", dom,
  "2 of 5 named providers with a usable key");
check("have list stated", dom,
  "(Inferway, Experiential Labs)");
check("missing stated", dom, "the three without");
check("custom stated", dom,
  "custom endpoint configured with a usable key");
check("settings hidden stated", dom, "with Settings hidden");
check("refusal stated", dom,
  "an unknown word refused without being");
check("refusal scope stated", dom,
  "checked or opened nothing");
check("unknown word absent", dom, "nope-provider", false);
check("unsaved counted stated", dom,
  "counted 1 typed-but-unsaved");
check("presence only stated", dom, "by presence only");
check("value never repeated stated", dom,
  "its value never repeated");
check("mock key value absent", dom, "demo-unsaved-key", false);
check("left in place stated", dom,
  "left it exactly where it was");
check("mid-turn stated", dom,
  "status acted immediately mid-turn");
check("queue path stated", dom,
  "through the queue path");
check("waits stated", dom,
  "a provider name and bare waited with");
check("bare opens stated", dom,
  "Bare /connect still opens the API keys section");
check("provider opens stated", dom,
  "a provider name still opens its field");
check("status scope stated", dom,
  "status only asks the local backend for key");
check("no contact stated", dom,
  "it opens nothing, contacts no");
check("not proof stated", dom,
  "presence is not proof a provider will accept");
check("status toast visible", dom, "Providers: 2 of 5");
check("toast have list stated", dom,
  "have a usable key (Inferway, Experiential Labs)");
check("toast custom stated", dom,
  "Custom endpoint: configured, with a usable key");
check("toast demo note", dom,
  "DEMO: mock key presence, nothing persists");
check("settings rendered", dom, "settings-modal");
check("composer holds the command", dom,
  "/connect status</textarea>");
check("connect status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 158: model-status scene — status reports the
 * Inferway selection with limits not reported (never
 * guessed) and listed/placeholder counts, an unknown
 * name refuses unrepeated, the palette placeholder
 * refuses through the shared switch, Experiential Labs
 * status shows exact known limits after the medium
 * reset, status and a named switch act mid-turn through
 * queueSubmit (queued prompt captures no model) while
 * bare and an ambiguous name wait with text kept,
 * status toast up for the shot (DEMO mock models,
 * nothing persists). */
dom = dumpDom("?scene=model-status");
check("model-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock models");
check("nothing persists stated", dom, "nothing persists");
check("report gap explained", dom,
  "could switch by typing");
check("picker-reading gap stated", dom,
  "reading the footer picker by eye");
check("queue refusal stated", dom,
  "mid-turn /model refused");
check("selection stated", dom,
  "status reported the Inferway");
check("free stated", dom, "selection, free");
check("unknown limits stated", dom,
  "limits not reported and never guessed");
check("counts stated", dom, "6 listed models and 3");
check("placeholders stated", dom, "add-a-key placeholders");
check("refusal stated", dom,
  "an unknown name refused without being repeated");
check("unknown name absent", dom, "nope-not-a-model", false);
check("placeholder stated", dom,
  "palette placeholder entry refused");
check("shared switch stated", dom, "through the shared switch");
check("reset stated", dom, "reset medium to Default");
check("exact context stated", dom, "655,360 context");
check("exact output stated", dom, "128,000 max output");
check("mid-turn stated", dom,
  "status and a named switch acted");
check("queue path stated", dom,
  "immediately mid-turn through the queue path");
check("running model stated", dom,
  "the running turn keeps its model");
check("queued capture stated", dom,
  "queued prompt does not capture one");
check("waits stated", dom,
  "bare and an ambiguous name waited");
check("bare opens stated", dom,
  "Bare /model still opens the picker");
check("status scope stated", dom,
  "status only reports the selection");
check("no fetch stated", dom,
  "it fetches nothing, contacts no provider");
check("no key check stated", dom, "checks no key");
check("not proof stated", dom,
  "selection is not proof the model will answer");
check("status toast visible", dom, "Model: inferway/qwen3.8");
check("toast counts stated", dom, "6 listed models");
check("toast demo note", dom,
  "DEMO: mock models, nothing persists");
check("queued prompt rendered", dom, "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/model status</textarea>");
check("model status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 159: variant-status scene — status reports
 * Default without naming a config level it does not
 * read, an unknown word refuses unrepeated, medium
 * sets/reports, Experiential Labs resets it and status
 * shows low/high/max only with medium refused never
 * mapped, status and a level act mid-turn through
 * queueSubmit (queued prompt captures no effort) while
 * an unknown word and a refused level wait with text
 * kept, status toast up for the shot (DEMO mock
 * models, nothing persists). */
dom = dumpDom("?scene=variant-status");
check("variant-status scene is DEMO-labelled", dom, "DEMO");
check("mock limits stated", dom, "mock");
check("nothing persists stated", dom, "nothing persists");
check("report gap explained", dom, "no status verb");
check("echo gap stated", dom, "unknown word was echoed back");
check("queue refusal stated", dom,
  "mid-turn");
check("default stated", dom,
  "status reported Default");
check("config honesty stated", dom,
  "without naming a config level it does not read");
check("refusal stated", dom,
  "an unknown word refused without being repeated");
check("unknown word absent", dom, "sk-fakefakefake", false);
check("medium stated", dom,
  "medium set and reported as the UI choice");
check("reset stated", dom,
  "switch to Experiential Labs reset");
check("experiential levels stated", dom,
  "status showed low/high/max");
check("never mapped stated", dom, "never mapped");
check("mid-turn stated", dom,
  "status and a level acted immediately");
check("queue path stated", dom,
  "mid-turn through the queue path");
check("running effort stated", dom,
  "running turn keeps its effort");
check("queued capture stated", dom,
  "queued prompt does not capture one");
check("waits stated", dom,
  "unknown word and a refused level");
check("text kept stated", dom, "waited with their text kept");
check("status scope stated", dom,
  "Status only reports the choice already here");
check("no config read stated", dom,
  "it reads no config file, contacts no");
check("request stated", dom,
  "a level is a");
check("ignore stated", dom,
  "non-reasoning model may ignore or");
check("status toast visible", dom, "Reasoning effort: high");
check("toast experiential stated", dom,
  "low/high/max only");
check("toast demo note", dom,
  "DEMO: simulated");
check("queued prompt rendered", dom, "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/variant status</textarea>");
check("variant status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 160: language-status scene — status reports
 * English + chrome-only scope, an unknown word refuses
 * unrepeated, rtl refuses as a direction, Arabic flips
 * and reports, already says so, status and a switch act
 * mid-turn through queueSubmit (queued prompt not
 * translated) while an unknown word and rtl wait with
 * text kept, status toast up for the shot (DEMO mock
 * sessions, nothing persists beyond this page). */
dom = dumpDom("?scene=language-status");
check("language-status scene is DEMO-labelled", dom, "DEMO");
check("mock sessions stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists beyond this page");
check("report gap explained", dom, "no status verb");
check("echo gap stated", dom, "unknown word was echoed back");
check("queue refusal stated", dom, "mid-turn");
check("english stated", dom,
  "status reported English");
check("chrome scope stated", dom, "chrome-only scope");
check("refusal stated", dom,
  "an unknown word refused without being repeated");
check("unknown word absent", dom, "sk-fakefakefake", false);
check("direction stated", dom,
  "rtl refused because direction follows the");
check("flip stated", dom, "flipped the chrome to Arabic");
check("arabic status stated", dom, "status reported it");
check("already stated", dom,
  "said already instead of toggling");
check("mid-turn stated", dom,
  "status and a switch acted immediately");
check("queue path stated", dom,
  "mid-turn through the queue path");
check("running turn stated", dom,
  "running turn is unchanged");
check("queued untranslated stated", dom,
  "queued prompt is");
check("waits stated", dom,
  "unknown word and rtl waited with");
check("text kept stated", dom, "their text kept");
check("status scope stated", dom,
  "Status only reports the choice already here");
check("no config read stated", dom,
  "it reads no config file, contacts no");
check("no transcript stated", dom,
  "translates no transcript and changes");
check("content stated", dom,
  "session titles are content, not chrome");
check("status toast visible", dom,
  "Interface language: English (left-to-right)");
check("toast chrome stated", dom, "chrome only");
check("toast only-two stated", dom, "the only two");
check("toast queued stated", dom,
  "1 queued prompt is not translated");
check("queued prompt rendered", dom, "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/language status</textarea>");
check("language status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 161: project-status scene — status reports the
 * mock binding + checks-nothing scope, a typed path
 * refuses unrepeated, pick says the picker needs the
 * desktop backend, status and /folder report act
 * mid-turn through queueSubmit (queued prompt captures
 * no folder) while pick and a typed path wait with
 * text kept, status toast up for the shot (DEMO mock
 * sessions, picker disabled, nothing persists). */
dom = dumpDom("?scene=project-status");
check("project-status scene is DEMO-labelled", dom, "DEMO");
check("mock sessions stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists beyond this page");
check("queue gap explained", dom,
  "mid-turn every /project verb refused");
check("status stated", dom,
  "status reported the mock");
check("binding stated", dom, "~/projects/parser");
check("scope stated", dom, "checks-nothing-on-disk scope");
check("refusal stated", dom,
  "a typed path refused without being repeated");
check("typed path absent", dom, "secret/path", false);
check("picker stated", dom,
  "picker needs the desktop backend");
check("mid-turn stated", dom,
  "status and /folder report acted");
check("queue path stated", dom,
  "immediately mid-turn through the queue path");
check("running root stated", dom,
  "running turn keeps the folder its");
check("queued folder stated", dom,
  "queued prompt");
check("captures none stated", dom, "captures no folder");
check("waits stated", dom,
  "pick and a typed path waited with");
check("text kept stated", dom, "their text kept");
check("status scope stated", dom,
  "Status only reports the binding already here");
check("no disk check stated", dom,
  "it checks nothing on disk, contacts no");
check("retarget waits stated", dom,
  "retargeting");
check("status toast visible", dom,
  "Project folder: ~/projects/parser");
check("toast scope stated", dom,
  "Status only reports the binding already here");
check("toast disk stated", dom, "checks nothing on disk");
check("toast demo stated", dom, "DEMO: mock path");
check("queued prompt rendered", dom, "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/project status</textarea>");
check("project status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 162: worktree-status scene — status before any
 * listing says not listed yet, then reports the loaded
 * mock listing with the sidebar hidden and staying
 * hidden, an unknown verb refuses unrepeated, status
 * and /worktrees report act mid-turn through
 * queueSubmit (dirty counts as last listed, queued
 * prompt unaffected) while list and open wait with
 * text kept, status toast up for the shot (DEMO mock
 * checkouts, nothing persists). */
dom = dumpDom("?scene=worktree-status");
check("worktree-status scene is DEMO-labelled", dom, "DEMO");
check("mock checkouts stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists beyond this page");
check("queue gap explained", dom,
  "mid-turn every /worktree verb");
check("not listed stated", dom,
  "status before any listing said not");
check("not proof stated", dom, "not proof none exist");
check("loaded stated", dom,
  "reported the loaded mock listing");
check("counts stated", dom, "3 checkouts, current main");
check("dirty scope stated", dom,
  "dirty counts as");
check("sidebar stated", dom,
  "sidebar hidden and");
check("staying hidden stated", dom, "staying hidden");
check("refusal stated", dom,
  "an unknown verb refused without being");
check("unknown verb absent", dom, "frobnicate", false);
check("mid-turn stated", dom,
  "status and /worktrees report acted");
check("queue path stated", dom,
  "immediately mid-turn through the queue path");
check("queued stated", dom, "queued prompt unaffected");
check("waits stated", dom,
  "list and open waited with their text");
check("status scope stated", dom,
  "Status only reports the listing already");
check("no refresh stated", dom,
  "it refreshes nothing, re-reads no");
check("status toast visible", dom,
  "Worktree status for ~/projects/parser: 3 checkouts");
check("toast current stated", dom,
  "current is main (main checkout)");
check("toast dirty stated", dom,
  "as last listed, 2 checkouts had 3 changed files");
check("toast demo stated", dom, "DEMO: mock worktrees");
check("queued prompt rendered", dom, "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/worktree status</textarea>");
check("worktree status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 163: sessions-status scene — an empty loaded
 * list says not proof none are stored, then status
 * reports the loaded mock list with the sidebar hidden
 * and staying hidden, an unknown name refuses
 * unrepeated, status and /resume report act mid-turn
 * through queueSubmit (counts as loaded, queued prompt
 * unaffected) while bare, a name and an unknown name
 * wait with text kept, status toast up for the shot
 * (DEMO mock sessions, nothing persists). */
dom = dumpDom("?scene=sessions-status");
check("sessions-status scene is DEMO-labelled", dom, "DEMO");
check("mock sessions stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists beyond this page");
check("queue gap explained", dom,
  "mid-turn every form refused");
check("empty stated", dom,
  "an empty loaded list said not proof");
check("not proof stated", dom, "none are stored");
check("loaded stated", dom,
  "status reported the loaded mock list");
check("counts stated", dom,
  "3 loaded, 1 pinned, 1 archived hidden");
check("position stated", dom, "open session 1 of 2 visible");
check("sidebar stated", dom, "sidebar hidden and");
check("staying hidden stated", dom, "staying hidden");
check("refusal stated", dom,
  "an unknown name refused without being");
check("unknown name absent", dom, "frobnicate", false);
check("mid-turn stated", dom,
  "status and /resume report acted");
check("queue path stated", dom,
  "immediately mid-turn through the queue");
check("queued stated", dom, "queued prompt unaffected");
check("waits stated", dom,
  "bare, a name and an unknown name");
check("text kept stated", dom, "waited with their text kept");
check("status scope stated", dom,
  "Status only reports the sessions already");
check("no fetch stated", dom,
  "it fetches nothing, searches no");
check("status toast visible", dom,
  "Sessions: 3 loaded (2 active, 1 pinned, 1 archived");
check("toast open stated", dom,
  "1 of 2 visible in sidebar order");
check("toast demo stated", dom, "DEMO: mock sessions");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/sessions status</textarea>");
check("sessions status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 164: attach-status scene — status reports the
 * staged mock set, a typed path refuses unrepeated,
 * status/report/remove/clear act mid-turn through
 * queueSubmit (queued prompt unaffected, text only)
 * while bare and a typed path wait with text kept,
 * status toast up for the shot (DEMO mock images,
 * nothing attached or sent). */
dom = dumpDom("?scene=attach-status");
check("attach-status scene is DEMO-labelled", dom, "DEMO");
check("mock images stated", dom, "mock");
check("nothing sent stated", dom,
  "nothing attached or sent");
check("queue gap explained", dom,
  "mid-turn every verb");
check("refused to queue stated", dom,
  "refused to queue");
check("status stated", dom,
  "status reported the three staged mock");
check("status fields stated", dom,
  "by number, name, type and size");
check("path refusal stated", dom,
  "a typed path refused without being repeated");
check("secret path never rendered", dom,
  "secret-screenshot", false);
check("mid-turn stated", dom,
  "status and report acted immediately");
check("queue path stated", dom,
  "mid-turn through the queue path");
check("queued stated", dom,
  "the queued prompt unaffected, text only");
check("remove clear stated", dom,
  "remove and clear dropped the staged set");
check("empty stated", dom,
  "status then said none staged");
check("waits stated", dom,
  "bare and a typed path waited with");
check("text kept stated", dom, "their text kept");
check("later send stated", dom,
  "touch only images");
check("running turn stated", dom,
  "never the running");
check("picker waits stated", dom,
  "bare /attach (the picker) still waits");
check("text only stated", dom,
  "queued prompts are text only");
check("status toast visible", dom, "Staged images (2 of 4");
check("toast names first", dom, "1. error-dialog.png");
check("toast names second", dom, "2. settings-page.png");
check("strip shows first chip", dom, "error-dialog.png");
check("removed chip gone", dom, "lexer-output.png", false);
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/attach status</textarea>");
check("attach mid-turn verbs did not fail", dom,
  "did not land as staged", false);

/* Round 165: undo-status scene — status reports the
 * mock stack idle, an unknown argument refuses
 * unrepeated, status/report act mid-turn through
 * queueSubmit (snapshot wording, queued prompt
 * unaffected) while bare, a count, all and an unknown
 * argument wait with text kept and the stack
 * untouched, status toast up for the shot (DEMO mock
 * stack, no file touched). */
dom = dumpDom("?scene=undo-status");
check("undo-status scene is DEMO-labelled", dom, "DEMO");
check("mock stack stated", dom, "mock stack");
check("nothing touched stated", dom,
  "no file was touched");
check("queue gap explained", dom,
  "mid-turn every verb");
check("refused to queue stated", dom,
  "refused to queue");
check("status stated", dom,
  "status reported the mock stack");
check("status fields stated", dom,
  "three to undo, next src/main.rs, one to redo");
check("unknown refusal stated", dom,
  "an unknown argument refused without being");
check("secret argument never rendered", dom,
  "sk-secret-looking", false);
check("mid-turn stated", dom,
  "/undo status and /redo report acted");
check("queue path stated", dom,
  "immediately mid-turn through the queue path");
check("snapshot stated", dom,
  "a snapshot, the queued prompt unaffected");
check("waits stated", dom,
  "bare, a count, all and an unknown");
check("text kept stated", dom,
  "waited with their text kept and the");
check("stack untouched stated", dom,
  "stack untouched");
check("read only stated", dom,
  "Status only reads the captured-edit stack");
check("redo clear stated", dom,
  "a new edit clears redo");
check("fight stated", dom,
  "it would fight the running");
check("status toast visible", dom,
  "Undo stack: 3 edit(s) to undo");
check("toast names next", dom,
  "next: edit_file on src/main.rs");
check("toast names redo", dom,
  "1 to redo, next: src/util.rs");
check("toast demo stated", dom,
  "DEMO: simulated stack");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/undo status</textarea>");
check("undo status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 166: export-status scene — status reports the
 * open mock session idle, an unknown argument refuses
 * unrepeated, status/report act mid-turn through
 * queueSubmit (queued prompt unaffected, not in any
 * export) while bare, markdown, json and an unknown
 * argument wait with text kept, status toast up for
 * the shot (DEMO mock session, nothing written). */
dom = dumpDom("?scene=export-status");
check("export-status scene is DEMO-labelled", dom, "DEMO");
check("mock session stated", dom, "mock session");
check("nothing written stated", dom,
  "nothing was written");
check("queue gap explained", dom,
  "asking what an");
check("refused to queue stated", dom,
  "refused to queue");
check("status stated", dom,
  "status reported the open mock session");
check("route stated", dom,
  "the DEMO download route, no message count");
check("fallback limit stated", dom,
  "pin/archive fallback limit");
check("unknown refusal stated", dom,
  "an unknown argument refused without being");
check("secret argument never rendered", dom,
  "<redacted>", false);
check("mid-turn stated", dom,
  "/export status and /export report acted");
check("queue path stated", dom,
  "immediately mid-turn through the queue path");
check("queued stated", dom,
  "the queued prompt unaffected and not in");
check("waits stated", dom,
  "while bare, markdown, json and an unknown");
check("text kept stated", dom,
  "waited with their text kept");
check("writes nothing stated", dom,
  "Status writes nothing and opens no dialog");
check("streaming stated", dom,
  "capture the stored transcript while the reply");
check("status toast visible", dom,
  "Export status:");
check("toast demo route", dom,
  "DEMO: a browser download of the mock transcript");
check("toast no count claimed", dom,
  "claims no message count");
check("toast fallback limit", dom,
  "fallback JSON cannot carry pin/archive state");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/export status</textarea>");
check("export status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 370: share-slash scene — /share status
 * reports the local-first route and DEMO refusal, an
 * unknown argument refuses unrepeated, bare /share
 * refuses in DEMO rather than sharing unredacted,
 * status acts mid-turn while bare /share and
 * /unshare wait with text kept, status toast up
 * (DEMO mock session, nothing minted/uploaded). */
dom = dumpDom("?scene=share-slash");
check("share-slash scene is DEMO-labelled", dom, "DEMO");
check("mock session stated", dom, "mock session");
check("nothing minted stated", dom,
  "nothing was minted and nothing was uploaded");
check("hosted contrast stated", dom,
  "syncs to a hosted service");
check("status stated", dom,
  "status reported the open mock");
check("unknown refusal stated", dom,
  "an unknown argument refused without being");
check("secret argument never rendered", dom,
  "<redacted>", false);
check("demo refusal stated", dom,
  "bare /share refused in DEMO rather than");
check("mid-turn stated", dom,
  "/share status acted mid-turn");
check("waits stated", dom,
  "bare /share and /unshare waited");
check("unshare honesty stated", dom,
  "handed-out copies cannot be recalled");
check("status toast visible", dom, "Share status:");
check("toast demo refusal", dom, "DEMO refuses to mint");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/share status</textarea>");
check("share verbs did not fail", dom,
  "did not land as staged", false);

/* Round 167: remember-status scene — status reports
 * the loaded mock memory files idle (scopes and
 * characters, no note text repeated), a bare
 * /remember refuses with the usage, status/report
 * act mid-turn through queueSubmit (queued prompt
 * unaffected, not saved to memory) while a note and
 * a bare /remember wait with text kept, status
 * toast up for the shot (DEMO mock listing, nothing
 * read from disk or written). */
dom = dumpDom("?scene=remember-status");
check("remember-status scene is DEMO-labelled", dom, "DEMO");
check("mock listing stated", dom, "mock listing");
check("nothing read or written stated", dom,
  "nothing was read from disk or written");
check("queue gap explained", dom,
  "asking what memory is loaded");
check("refused to queue stated", dom,
  "refused to queue");
check("status stated", dom,
  "status reported the loaded mock files");
check("scope stated", dom,
  "by scope and characters, with no note text");
check("bare refusal stated", dom,
  "a bare /remember refused with the usage");
check("mid-turn stated", dom,
  "/remember status and /remember report");
check("queue path stated", dom,
  "acted immediately mid-turn through the queue");
check("queued stated", dom,
  "the queued prompt unaffected and not");
check("waits stated", dom,
  "while a note and a bare /remember waited");
check("text kept stated", dom,
  "with their text kept");
check("writes nothing stated", dom,
  "Status writes nothing and reads nothing from");
check("context stated", dom,
  "already-built context");
check("status toast visible", dom,
  "Memory status:");
check("toast files counted", dom,
  "2 memory files in the loaded listing (1 project, 1 user), 330 characters");
check("toast no note text", dom,
  "Note text, previews and paths are not repeated");
check("note text never rendered in toast scene", dom,
  "trailing commas; keep the strict check", false);
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/remember status</textarea>");
check("remember status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 168: compact-status scene — preview reports
 * the exact counts idle changing nothing, an unknown
 * word refuses unrepeated, preview/status/report act
 * mid-turn through queueSubmit as a labelled snapshot
 * (queued prompt unaffected, not in the counts) while
 * bare, keep-only and an unknown word wait with text
 * kept and the transcript untouched, snapshot toast
 * up for the shot (DEMO mock transcript, nothing
 * persists). */
dom = dumpDom("?scene=compact-status");
check("compact-status scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("queue gap explained", dom,
  "how much history a compaction would fold");
check("refused to queue stated", dom,
  "refused to queue");
check("preview idle stated", dom,
  "preview reported the exact counts");
check("changing nothing stated", dom,
  "idle, changing nothing");
check("unknown refusal stated", dom,
  "an unknown word refused without being");
check("mid-turn stated", dom,
  "/compact preview, /compact status");
check("report stated", dom,
  "and /compact report acted immediately");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom,
  "labelled snapshot");
check("queued stated", dom,
  "the queued prompt");
check("not in counts stated", dom,
  "unaffected and not in the counts");
check("waits stated", dom,
  "while bare, keep-only and an unknown");
check("text kept stated", dom,
  "word waited with their text kept and the");
check("transcript untouched stated", dom,
  "transcript untouched");
check("dry run stated", dom,
  "Preview is the backend's dry run and");
check("applying waits stated", dom,
  "applying itself still");
check("snapshot toast visible", dom,
  "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so these");
check("toast queued not counted", dom,
  "1 queued prompt is unaffected and not in these counts");
check("toast nothing changed", dom,
  "Nothing was changed");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/compact preview keep 2</textarea>");
check("compact preview verbs did not fail", dom,
  "did not land as staged", false);


/* Round 169: fork-status scene — status reports the
 * stored counts idle creating nothing, a bad prompt
 * word refuses unrepeated, status/report act mid-turn
 * through queueSubmit as a labelled snapshot (queued
 * prompt unaffected, not copied, stays bound here)
 * while bare, a title, prompt 1, -- status and a bad
 * prompt word wait with text kept and no fork
 * created, snapshot toast up for the shot (DEMO mock
 * transcript, nothing persists). */
dom = dumpDom("?scene=fork-status");
check("fork-status scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("queue gap explained", dom,
  "asking what a fork would");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "status reported the stored counts");
check("creating nothing stated", dom,
  "creating");
check("unknown refusal stated", dom,
  "a bad prompt word refused without being");
check("mid-turn stated", dom,
  "/fork status and /fork report acted");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom,
  "labelled snapshot");
check("queued stated", dom,
  "the queued");
check("not copied stated", dom,
  "prompt unaffected, not copied, and staying");
check("bound stated", dom,
  "bound to this session");
check("waits stated", dom,
  "while bare, a title, prompt 1, -- status");
check("text kept stated", dom,
  "text kept and no fork created");
check("read-only stated", dom,
  "Status only reads the stored messages and");
check("forking waits stated", dom,
  "forking itself still");
check("snapshot toast visible", dom,
  "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so these");
check("toast counts", dom,
  "would copy 8 stored messages across 2 prompts");
check("toast queued not copied", dom,
  "1 queued prompt is unaffected and not copied");
check("toast nothing created", dom,
  "no fork was created");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/fork status</textarea>");
check("fork status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 170: delete-status scene — status reports
 * the stored counts idle opening no confirm and
 * deleting nothing, a bad word refuses
 * unrepeated, status/report act mid-turn through
 * queueSubmit as a labelled snapshot (queued
 * prompt unaffected, not in the counts, stays
 * bound here) while bare /delete and a bad word
 * wait with text kept and nothing deleted,
 * snapshot toast up for the shot (DEMO mock
 * transcript, nothing persists). */
dom = dumpDom("?scene=delete-status");
check("delete-status scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("confirm gap explained", dom,
  "asking what a");
check("delete would remove stated", dom,
  "delete would remove meant opening the");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "status reported the stored counts");
check("no confirm stated", dom,
  "opening no confirm and");
check("deleting nothing stated", dom,
  "deleting nothing");
check("unknown refusal stated", dom,
  "a bad word refused without being");
check("mid-turn stated", dom,
  "/delete status and /delete report");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom,
  "labelled snapshot");
check("queued stated", dom,
  "the queued");
check("not in counts stated", dom,
  "prompt unaffected, not in the");
check("bound stated", dom,
  "bound to this session");
check("waits stated", dom,
  "while bare /delete and a bad word waited");
check("text kept stated", dom,
  "text kept and nothing deleted");
check("read-only stated", dom,
  "Status only reads the stored messages and");
check("deleting asks stated", dom,
  "deleting itself still");
check("snapshot toast visible", dom,
  "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so these");
check("toast counts", dom,
  "with its 6 stored messages across 1 prompt");
check("toast task list", dom,
  "its task list (4 loaded) and recorded usage go too");
check("toast usage not counted", dom,
  "status does not count usage records");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected by status");
check("toast nothing deleted", dom,
  "nothing was deleted");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/delete status</textarea>");
check("delete status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 171: organise-status scene — /archive
 * status reports the loaded state idle changing
 * nothing, a bad word refuses unrepeated,
 * status/report act mid-turn through queueSubmit
 * as a labelled snapshot (queued prompt
 * unaffected, stays bound here), bare /pin and
 * /unpin act mid-turn too (session stays open),
 * bare /archive and a bad word wait with text
 * kept and nothing archived, snapshot toast up
 * for the shot (DEMO mock sessions, nothing
 * persists). */
dom = dumpDom("?scene=organise-status");
check("organise-status scene is DEMO-labelled", dom, "DEMO");
check("mock sessions stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("badge gap explained", dom,
  "asking what");
check("state question stated", dom,
  "state this session is in");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/archive status reported the");
check("loaded state stated", dom,
  "loaded state idle");
check("changing nothing stated", dom,
  "changing nothing");
check("unknown refusal stated", dom,
  "a bad word refused without being");
check("mid-turn stated", dom,
  "/archive status and /pin report");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom,
  "labelled snapshot");
check("queued stated", dom,
  "the queued");
check("bound stated", dom,
  "bound to this session");
check("bare pin mid-turn stated", dom,
  "bare /pin and /unpin acted mid-turn");
check("stays open stated", dom,
  "because this session stays open");
check("waits stated", dom,
  "while bare /archive and a bad word");
check("text kept stated", dom,
  "text kept and nothing");
check("read-only stated", dom,
  "Status only reads the loaded state and");
check("archiving waits stated", dom,
  "archiving itself still");
check("snapshot toast visible", dom,
  "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so this");
check("toast state", dom,
  "currently neither pinned nor archived");
check("toast switch", dom,
  "bare /archive would archive it and switch to");
check("toast counts", dom,
  "Loaded list: 0 pinned, 0 archived of 3 loaded");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected by status");
check("toast nothing organised", dom,
  "nothing was pinned, unpinned, archived or unarchived");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/archive status</textarea>");
check("organise status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 172: rename-status scene — /rename status
 * reports the loaded title idle changing nothing,
 * bare /rename refuses with the usage, status/
 * report act mid-turn through queueSubmit as a
 * labelled snapshot (queued prompt unaffected,
 * stays bound here), a title and -- status rename
 * mid-turn too (session stays open), bare /rename
 * and a control character wait with text kept and
 * the title unchanged, snapshot toast up for the
 * shot (DEMO mock sessions, nothing persists). */
dom = dumpDom("?scene=rename-status");
check("rename-status scene is DEMO-labelled", dom, "DEMO");
check("mock sessions stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("title gap explained", dom,
  "asking what");
check("title question stated", dom,
  "this session is titled");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/rename status reported the");
check("loaded title stated", dom,
  "loaded title idle");
check("changing nothing stated", dom,
  "changing nothing");
check("bare refusal stated", dom,
  "bare /rename refused with the usage");
check("mid-turn stated", dom,
  "/rename status and /rename report");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom,
  "labelled snapshot");
check("queued stated", dom,
  "the queued");
check("bound stated", dom,
  "bound to this session");
check("rename mid-turn stated", dom,
  "a title and -- status renamed mid-turn");
check("stays open stated", dom,
  "because this session stays open");
check("waits stated", dom,
  "while bare /rename and a control");
check("text kept stated", dom,
  "text kept and the title unchanged");
check("read-only stated", dom,
  "Status only reads the loaded title and");
check("organisation only stated", dom,
  "renaming itself is");
check("not activity stated", dom,
  "organisation only, not activity");
check("snapshot toast visible", dom,
  "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so this");
check("toast title", dom,
  "this session is titled");
check("toast literal title", dom,
  "\u201cstatus\u201d (6 of 200 characters");
check("toast rules", dom,
  "would not reorder the sidebar list");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("toast nothing renamed", dom,
  "nothing was renamed");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/rename status</textarea>");
check("rename status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 173: retry-status scene — /retry status
 * reports idle what bare /retry would discard,
 * changing nothing and repeating no prompt text,
 * a bad word refuses unrepeated, status/report
 * act mid-turn through queueSubmit as a labelled
 * snapshot (queued prompt unaffected, not counted,
 * stays bound here, stored messages untouched),
 * bare /retry and a bad word wait with text kept
 * and nothing discarded, snapshot toast up for
 * the shot (DEMO mock sessions, nothing persists,
 * no model contacted). */
dom = dumpDom("?scene=retry-status");
check("retry-status scene is DEMO-labelled", dom, "DEMO");
check("mock sessions stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("no model stated", dom, "no model is");
check("discard gap explained", dom,
  "asking what it would discard");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/retry status reported idle");
check("by kind stated", dom,
  "after the latest prompt by kind");
check("changing nothing stated", dom,
  "changing nothing");
check("no prompt text stated", dom,
  "repeating no");
check("bad word stated", dom,
  "a bad word refused without being");
check("mid-turn stated", dom,
  "/retry status and /retry report");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom, "labelled snapshot");
check("queued stated", dom, "the queued");
check("not counted stated", dom, "not in");
check("bound stated", dom, "bound to this");
check("untouched stated", dom, "stored messages untouched");
check("waits stated", dom,
  "while bare /retry and a bad word");
check("text kept stated", dom,
  "text kept and nothing");
check("read-only stated", dom,
  "Status only reads the stored messages and");
check("retry waits stated", dom,
  "retrying itself still");
check("undoes nothing stated", dom,
  "discarding undoes no file");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so these");
check("toast discard count", dom,
  "discard the 5 stored messages after it");
check("toast kinds", dom,
  "3 assistant messages, 2 tool results");
check("toast prompt number", dom, "re-run prompt 1 of 1");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("toast nothing discarded", dom,
  "nothing was discarded");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/retry status</textarea>");
check("retry status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 174: edit-status scene — /edit status
 * prompt 1 reports idle what saving that edit
 * would discard, opening nothing and repeating no
 * prompt text, bare status reports the latest, a
 * bad word refuses unrepeated, status/report act
 * mid-turn through queueSubmit as a labelled
 * snapshot (queued prompt unaffected, not counted,
 * stays bound here, stored messages untouched, no
 * editor opened), bare /edit, /edit prompt 1 and a
 * bad word wait with text kept, snapshot toast up
 * for the shot (DEMO mock sessions, nothing
 * persists, no model contacted). */
dom = dumpDom("?scene=edit-status");
check("edit-status scene is DEMO-labelled", dom, "DEMO");
check("mock sessions stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("no model stated", dom, "no model is");
check("discard gap explained", dom,
  "asking what saving would");
check("counting by eye stated", dom,
  "counting by eye");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/edit status prompt 1 reported idle");
check("by kind stated", dom,
  "stored messages after it by kind");
check("later prompts stated", dom,
  "later prompts included");
check("opening nothing stated", dom,
  "opening");
check("no prompt text stated", dom,
  "repeating no prompt text");
check("latest stated", dom,
  "bare /edit status reported the");
check("bad word stated", dom,
  "a bad word refused without being");
check("mid-turn stated", dom,
  "/edit status prompt 1 and /edit");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom, "labelled snapshot");
check("queued stated", dom, "the queued");
check("not counted stated", dom, "not in");
check("bound stated", dom, "bound to this");
check("untouched stated", dom, "stored messages untouched");
check("no editor stated", dom, "no");
check("waits stated", dom,
  "while bare /edit, /edit prompt 1 and a");
check("text kept stated", dom,
  "text kept and nothing");
check("read-only stated", dom,
  "Status only reads the stored messages and");
check("opening waits stated", dom,
  "opening the");
check("undoes nothing stated", dom,
  "discarding undoes no file");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so these");
check("toast discard count", dom,
  "discard the 9 stored messages after it");
check("toast kinds", dom,
  "5 assistant messages, 2 tool results, 2 later prompts");
check("toast prompt number", dom, "open prompt 1 of 3");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("toast nothing discarded", dom,
  "nothing was");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/edit status prompt 1</textarea>");
check("edit status verbs did not fail", dom,
  "did not land as staged", false);


/* Round 175: new-status scene — /new status
 * reports idle what bare /new would start,
 * creating and switching nothing, /clear report
 * reports the same, an over-200 title refuses
 * unrepeated, /new -- status still creates the
 * mock session titled "status", status/report/
 * /clear status act mid-turn through queueSubmit
 * as a labelled snapshot (queued prompt
 * unaffected, stays bound here, staged image
 * stays with this session, nothing created or
 * switched), bare /new, a title, /clear and a
 * bad title wait with text kept, snapshot toast
 * up for the shot (DEMO mock sessions, nothing
 * persists, no model contacted). */
dom = dumpDom("?scene=new-status");
check("new-status scene is DEMO-labelled", dom, "DEMO");
check("mock sessions stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("no model stated", dom, "no model is");
check("start gap explained", dom,
  "asking what a new");
check("just doing it stated", dom, "just doing it");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/new status reported idle");
check("empty session stated", dom,
  "an empty");
check("nothing copied stated", dom,
  "nothing copied from this one");
check("creating nothing stated", dom,
  "creating and switching nothing");
check("clear report stated", dom,
  "/clear report reported the same");
check("bad title stated", dom,
  "an over-200 title refused without");
check("dashed title stated", dom,
  "/new -- status still created the");
check("status session in sidebar", dom,
  "titled \u201cstatus\u201d in the");
check("mid-turn stated", dom,
  "/new status, /new report and");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom, "labelled snapshot");
check("queued stated", dom, "the queued prompt");
check("bound stated", dom, "bound to this");
check("staged stated", dom,
  "the staged image staying with");
check("nothing created stated", dom,
  "nothing created or switched");
check("waits stated", dom,
  "while bare /new, a title, /clear and");
check("text kept stated", dom,
  "text kept and nothing created");
check("read-only stated", dom,
  "Status only reads the loaded state and");
check("creating waits stated", dom,
  "creating");
check("switches away stated", dom,
  "switches away from it");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so this is the loaded");
check("toast empty session", dom,
  "empty session titled");
check("toast nothing copied", dom,
  "Nothing is copied");
check("toast staged stays", dom,
  "1 staged image stays with this session");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("toast created nothing", dom,
  "created and switched nothing");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/new status</textarea>");
check("new status verbs did not fail", dom,
  "did not land as staged", false);


/* Round 176: init-status scene — /init status
 * reports idle what bare /init would draft (the
 * loaded listing already has a project-root
 * AGENTS.md, so bare /init would refuse rather
 * than overwrite it), scanning and writing
 * nothing, /init report reports the same, a bad
 * argument refuses unrepeated, bare /init still
 * drafts simulated, status/report act mid-turn
 * through queueSubmit as a labelled snapshot
 * (queued prompt unaffected, nothing scanned or
 * written), bare /init and a bad argument wait
 * with text kept, snapshot toast up for the shot
 * (DEMO mock listing, nothing scanned or
 * written, no model contacted). */
dom = dumpDom("?scene=init-status");
check("init-status scene is DEMO-labelled", dom, "DEMO");
check("mock listing stated", dom, "mock");
check("nothing scanned stated", dom,
  "nothing is scanned or written");
check("no model stated", dom, "no model is");
check("draft gap explained", dom,
  "asking what bare /init would do meant just");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/init status reported idle");
check("local scan stated", dom,
  "a deterministic");
check("create-new stated", dom, "create-new only");
check("root file stated", dom,
  "project-root AGENTS.md, so bare /init");
check("refuse overwrite stated", dom,
  "would refuse rather than overwrite it");
check("scanning nothing stated", dom,
  "scanning and writing nothing");
check("report stated", dom,
  "/init report reported the same");
check("bad argument stated", dom,
  "a bad argument refused without being");
check("bare drafts stated", dom,
  "bare /init still drafted");
check("simulated stated", dom,
  "simulated here, no file written");
check("mid-turn stated", dom,
  "/init status and /init report");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom, "labelled snapshot");
check("queued stated", dom, "the queued prompt");
check("waits stated", dom,
  "while bare /init and a bad argument");
check("text kept stated", dom,
  "text kept and nothing");
check("read-only stated", dom,
  "Status only reads the loaded listing and");
check("drafting waits stated", dom,
  "drafting itself");
check("never overwritten stated", dom,
  "never overwritten from the app");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so this is the loaded");
check("toast starter", dom, "starter AGENTS.md");
check("toast create-new", dom, "Create-new only");
check("toast root refusal", dom,
  "would refuse rather than overwrite");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("toast scanned nothing", dom,
  "scanned and wrote nothing");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/init status</textarea>");
check("init status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 177: update-status scene — /update
 * status reports idle not-checked-yet
 * contacting nothing (never dressed as up to
 * date), /updates report reports the same, a
 * bad verb refuses unrepeated, bare /update
 * reports the same, /update check still runs
 * idle simulated and caches the not-configured
 * verdict, status/report/bare act mid-turn
 * through queueSubmit as a labelled snapshot
 * (queued prompt unaffected, nothing
 * contacted), check and a bad verb wait with
 * text kept, snapshot toast up for the shot
 * (DEMO simulated verdict, nothing contacted,
 * nothing downloaded or installed). */
dom = dumpDom("?scene=update-status");
check("update-status scene is DEMO-labelled", dom, "DEMO");
check("simulated verdict stated", dom, "simulated");
check("nothing contacted stated", dom,
  "nothing is contacted and nothing");
check("nothing installed stated", dom,
  "downloaded or installed");
check("verdict gap explained", dom,
  "reporting the last");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/update status reported idle not");
check("not dressed stated", dom,
  "never dressed");
check("contacting nothing stated", dom,
  "as up to date");
check("report stated", dom,
  "/updates report reported the same");
check("bad verb stated", dom,
  "a bad verb refused without being repeated");
check("bare stated", dom,
  "bare /update reported the same");
check("check idle stated", dom,
  "/update check still ran idle");
check("cached verdict stated", dom,
  "not-configured verdict");
check("mid-turn stated", dom,
  "/update status, /updates report and");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom, "labelled snapshot");
check("queued stated", dom, "the queued prompt");
check("waits stated", dom,
  "while /update check and a bad verb waited");
check("text kept stated", dom,
  "text kept and nothing checked");
check("read-only stated", dom,
  "Status only reads the cached verdict and");
check("checking waits stated", dom,
  "checking itself still");
check("manifest stated", dom,
  "may contact the configured");
check("never installs stated", dom,
  "install itself");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so this is");
check("toast not configured", dom, "not configured");
check("toast contacted nothing", dom,
  "status contacted nothing");
check("toast check waits", dom,
  "/update check waits until the turn finishes");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("toast nothing installs", dom,
  "nothing downloads or installs");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/update status</textarea>");
check("update status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 178: setup-status scene — /setup
 * status reports idle not marked done and
 * not open, opening nothing, /wizard report
 * reports the same, a bad step refuses
 * unrepeated, /setup key still opens idle
 * simulated, closing marks it done and
 * status then says so, status/report act
 * mid-turn through queueSubmit as a labelled
 * snapshot (queued prompt unaffected, nothing
 * opened), opening and a bad step wait with
 * text kept, snapshot toast up for the shot
 * (DEMO mock wizard state, status opens
 * nothing and reads no key). */
dom = dumpDom("?scene=setup-status");
check("setup-status scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock wizard");
check("opens nothing stated", dom,
  "status opens nothing and reads no key");
check("wizard gap explained", dom,
  "opening the setup wizard existed since round");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/setup status reported idle not");
check("not open stated", dom,
  "marked done and not open, opening nothing");
check("report stated", dom,
  "/wizard report reported the same");
check("bad step stated", dom,
  "a bad step refused without being repeated");
check("open idle stated", dom,
  "/setup key still opened idle at Model +");
check("field empty stated", dom,
  "simulated here, field empty");
check("done stated", dom,
  "closing it marked it done, which");
check("mid-turn stated", dom,
  "/setup status and /wizard report");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom, "labelled snapshot");
check("queued stated", dom, "the queued prompt");
check("waits stated", dom,
  "while opening the wizard and a bad step");
check("text kept stated", dom,
  "text kept and nothing");
check("read-only stated", dom,
  "Status only reads the marked-done flag and");
check("configured gap stated", dom,
  "does not say whether a key or folder is configured");
check("opening waits stated", dom,
  "opening itself still waits for a running turn");
check("keyring stated", dom,
  "keyring, never browser storage");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so this is");
check("toast marked done", dom, "marked done");
check("toast opened nothing", dom,
  "status opened nothing");
check("toast opening waits", dom,
  "opening the wizard waits until the turn finishes");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("toast configured gap", dom,
  "does not say whether a key or folder");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/setup status</textarea>");
check("setup status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 179: search-status scene — /search
 * status reports idle not probed, no query, no
 * results, searching nothing, report reports
 * the same, a quotes-only query refuses,
 * searching idle still works and status then
 * reports the answered command, the counted-
 * not-repeated query and shown hits, status
 * and searching act mid-turn through
 * queueSubmit as a labelled snapshot (queued
 * prompt unaffected), opening a hit and a bad
 * query wait, beside a permission prompt
 * searching waits while status acts, snapshot
 * toast up for the shot (DEMO mock
 * transcripts, status searches nothing). */
dom = dumpDom("?scene=search-status");
check("search-status scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("searches nothing stated", dom,
  "status searches and opens");
check("search gap explained", dom,
  "searching existed since round 113");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/search status reported idle not");
check("not probed stated", dom,
  "probed yet, no query and no results");
check("report stated", dom,
  "/search report reported the same");
check("bad query stated", dom,
  "a quotes-only query refused");
check("search idle stated", dom,
  "searching idle still worked");
check("counted stated", dom,
  "counted-not-repeated query");
check("mid-turn stated", dom,
  "/search status and searching itself");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom, "labelled snapshot");
check("queued stated", dom, "the queued prompt");
check("waits stated", dom,
  "while opening a hit and a bad query");
check("permission stated", dom,
  "beside a permission prompt");
check("read-only stated", dom,
  "Status only reports the search state");
check("never repeated stated", dom,
  "counted, never repeated");
check("escape stated", dom,
  "/search -- status");
check("hit waits stated", dom,
  "opening a hit still waits for a running turn");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so this is");
check("toast searched nothing", dom,
  "status searched and opened nothing");
check("toast hit waits", dom,
  "opening a hit waits until the turn finishes");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/search status</textarea>");
check("search status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 180: help-status scene — /help status
 * reports idle closed, opening nothing, report
 * reports the same, a punctuation-only filter
 * refuses, opening idle still works and status
 * then reports the open palette, the counted-
 * not-repeated filter and shown entries, status
 * and opening act mid-turn through queueSubmit
 * as a labelled snapshot (queued prompt
 * unaffected), a bad filter waits, beside a
 * permission prompt opening waits while status
 * acts, snapshot toast up for the shot (DEMO
 * mock palette state, status opens nothing). */
dom = dumpDom("?scene=help-status");
check("help-status scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock palette");
check("opens nothing stated", dom,
  "status opens and runs");
check("help gap explained", dom,
  "opening help existed since round 120");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/help status reported idle closed");
check("opening nothing stated", dom,
  "opening nothing");
check("report stated", dom,
  "/help report reported the same");
check("bad filter stated", dom,
  "a punctuation-only filter refused");
check("open idle stated", dom,
  "opening idle still worked");
check("counted stated", dom,
  "counted-not-repeated filter");
check("mid-turn stated", dom,
  "/help status and opening help itself");
check("queue path stated", dom,
  "mid-turn through the queue path as a");
check("snapshot stated", dom, "labelled snapshot");
check("queued stated", dom, "the queued prompt");
check("waits stated", dom,
  "while a bad filter waited with its");
check("permission stated", dom,
  "beside a permission prompt");
check("read-only stated", dom,
  "Status only reports the palette state");
check("never repeated stated", dom,
  "counted, never repeated");
check("escape stated", dom,
  "/help -- status");
check("picking stated", dom,
  "picking an entry is still the act");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a turn is running, so this is");
check("toast opened nothing", dom,
  "status opened and ran nothing");
check("toast palette closed", dom, "palette is closed");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/help status</textarea>");
check("help status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 181: plan-status scene — /plan status
 * reports idle not-in-force, changing nothing,
 * report reports the same, a lone -- refuses,
 * bare /plan idle still switches, mid-turn status
 * acts as a labelled snapshot while a /plan prompt
 * queues under Plan (composer selection stayed in
 * Build, entry kept Plan), beside a permission
 * prompt a prompt form waits while status acts,
 * snapshot toast up for the shot (DEMO simulated
 * mode, status changes and sends nothing). */
dom = dumpDom("?scene=plan-status");
check("plan-status scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "simulated mode");
check("changes nothing stated", dom,
  "status changes and sends");
check("plan gap explained", dom,
  "asking which mode the next turn would use");
check("billed prompt stated", dom,
  "sent that word as a billed prompt");
check("refused to queue stated", dom,
  "refused to queue");
check("status idle stated", dom,
  "/plan status reported idle");
check("not in force stated", dom, "not-in-force");
check("report stated", dom,
  "/plan report reported the same");
check("lone dashes stated", dom, "a lone -- refused");
check("bare idle stated", dom,
  "bare /plan idle still switched");
check("mid-turn stated", dom,
  "mid-turn status acted as a labelled");
check("queued under plan stated", dom,
  "a /plan prompt queued under");
check("selection stayed stated", dom,
  "composer selection stayed in");
check("entry kept stated", dom,
  "queued entry kept Plan");
check("permission stated", dom,
  "beside a permission prompt");
check("read-only stated", dom,
  "Status only reports the mode");
check("escape stated", dom, "/plan -- status");
check("enforcement stated", dom,
  "enforcement is the backend's");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a turn is running and keeps the mode");
check("toast not in force", dom, "Plan is not in force");
check("toast queued unaffected", dom,
  "1 already-queued prompt keeps");
check("queued prompt rendered", dom, ">status<");
check("composer holds the command", dom,
  "/plan status</textarea>");
check("plan status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 182: stop-status scene — /stop status
 * reports idle stopping nothing, report reports
 * the same, an unknown word refuses unrepeated,
 * !shell named as no backend stop, mid-turn status
 * acts through the queue path as a labelled
 * snapshot (turn kept running, queued prompt
 * unaffected), a bad word waits with text kept,
 * beside a permission prompt status acts without
 * answering, an already-stopping turn named,
 * snapshot toast up for the shot (DEMO simulated
 * turn state, status stops nothing). */
dom = dumpDom("?scene=stop-status");
check("stop-status scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "simulated turn state");
check("stops nothing stated", dom, "status stops nothing");
check("stop gap explained", dom,
  "asking whether a turn is running meant");
check("refused stated", dom,
  "/stop status refused as an argument");
check("status idle stated", dom,
  "/stop status reported idle");
check("report stated", dom,
  "/stop report reported the same");
check("unknown unrepeated stated", dom,
  "an unknown word refused unrepeated");
check("shell named stated", dom,
  "a running !shell command was");
check("no backend stop stated", dom,
  "named as having no backend stop");
check("mid-turn stated", dom,
  "mid-turn status acted through");
check("snapshot stated", dom, "labelled snapshot");
check("turn kept stated", dom, "the turn kept running");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("bad word stated", dom,
  "a bad word waited with its");
check("permission stated", dom,
  "beside a permission prompt");
check("already stopping stated", dom,
  "an already-stopping turn was");
check("read-only stated", dom,
  "Status only reports the turn state");
check("bare still stops stated", dom,
  "bare /stop still stops");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a model turn is running");
check("toast stopped nothing", dom,
  "Status stopped and sent nothing");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/stop status</textarea>");
check("stop status verbs did not fail", dom,
  "did not land as staged", false);

/* Round 183: shell-slash scene — /shell status
 * reports idle and the limits running nothing,
 * report reports the same, bare refuses, a command
 * runs simulated through the same local runner,
 * -- status runs that word as a command, mid-turn
 * status acts through the queue path as a labelled
 * snapshot (turn kept running, queued prompt
 * unaffected), a command waits with text kept,
 * beside a permission prompt status acts without
 * answering, snapshot toast up for the shot (DEMO
 * simulated commands, status runs nothing). */
dom = dumpDom("?scene=shell-slash");
check("shell-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "simulated commands");
check("runs nothing stated", dom, "status runs nothing");
check("shell gap explained", dom,
  "/shell git status went to the model as a");
check("billed stated", dom, "billed prompt");
check("status idle stated", dom,
  "/shell status reported idle and");
check("limits stated", dom, "the limits, running nothing");
check("report stated", dom,
  "/shell report reported the same");
check("bare stated", dom,
  "bare /shell refused with usage");
check("ran stated", dom,
  "/shell git status ran simulated");
check("same runner stated", dom,
  "through the same local runner");
check("dash-dash stated", dom,
  "/shell -- status ran that word");
check("mid-turn stated", dom,
  "mid-turn status acted through");
check("snapshot stated", dom, "labelled snapshot");
check("turn kept stated", dom, "the turn kept running");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("command waits stated", dom,
  "while a command waited with its text");
check("permission stated", dom,
  "beside a permission prompt");
check("read-only stated", dom,
  "Status only reports whether a command");
check("limits restated", dom, "killed");
check("snapshot toast visible", dom, "Snapshot only");
check("toast turn running", dom,
  "a model turn is running");
check("toast ran nothing", dom,
  "Status ran and sent nothing");
check("toast queued unaffected", dom,
  "1 queued prompt is unaffected");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/shell status</textarea>");
check("shell slash verbs did not fail", dom,
  "did not land as staged", false);


/* Round 184: zoom-slash scene — /zoom status
 * reports 100% and that the whole window scales,
 * in steps to 110%, an exact percent sets 125%,
 * out-of-range and unknown arguments refuse
 * unrepeated and change nothing, mid-turn out
 * steps through the queue path (turn kept running,
 * queued prompt unaffected), beside a permission
 * prompt status acts without answering, shot left
 * at 125% with the status toast up (DEMO mock
 * state, nothing persists). */
dom = dumpDom("?scene=zoom-slash");
check("zoom-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock state,");
check("nothing persists stated", dom,
  "nothing persists");
check("zoom gap explained", dom,
  "no size one, so");
check("os scale stated", dom, "OS display scale");
check("status stated", dom,
  "/zoom status reported 100% and");
check("whole window stated", dom,
  "that the whole window scales");
check("step in stated", dom,
  "/zoom in stepped to 110%");
check("exact stated", dom,
  "/zoom 125% set it exactly");
check("range refusal stated", dom,
  "an out-of-range percent refused");
check("unknown refusal stated", dom,
  "an unknown word refused the same way");
check("mid-turn stated", dom,
  "mid-turn /zoom out stepped to");
check("turn kept stated", dom, "the turn kept running");
check("queued unaffected stated", dom,
  "queued prompt");
check("permission stated", dom,
  "beside a permission prompt status");
check("display only stated", dom,
  "Zoom is display only");
check("keys stated", dom, "Ctrl/Cmd+=");
check("settings stated", dom, "Appearance has the same");
check("shot size stated", dom,
  "This shot is left");
check("toast size visible", dom, "Zoom is 125%");
check("toast scope visible", dom, "whole window scales");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/zoom status</textarea>");
check("zoom slash verbs did not fail", dom,
  "did not land as staged", false);

/* Round 185: wrap-slash scene — /wrap status
 * reports off and that terminal output already
 * wraps, on wraps, already-on is named, an
 * unknown word refuses unrepeated, mid-turn off
 * acts through the queue path (turn kept running,
 * queued prompt unaffected), beside a permission
 * prompt status acts without answering, shot left
 * on with the status toast up over a wrapped code
 * block and diff (DEMO mock state, nothing
 * persists). */
dom = dumpDom("?scene=wrap-slash");
check("wrap-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock state,");
check("nothing persists stated", dom,
  "nothing persists");
check("wrap gap explained", dom,
  "scrolled sideways in");
check("diff reset stated", dom,
  "Wrap button reset every launch");
check("status stated", dom,
  "/wrap status reported off and");
check("terminal already wraps stated", dom,
  "terminal output already wraps");
check("on stated", dom, "/wrap on wrapped them");
check("already stated", dom,
  "/wrap on again said already set");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("mid-turn stated", dom,
  "mid-turn /wrap off acted through");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was");
check("permission stated", dom,
  "beside a permission prompt status");
check("display only stated", dom,
  "Wrap is display only");
check("alt-z stated", dom, "Alt+Z, the");
check("settings stated", dom,
  "Appearance and the");
check("text unchanged stated", dom,
  "the text itself is unchanged");
check("wrapped code visible", dom,
  "wrapped lines stay");
check("toast state visible", dom, "Line wrap is on");
check("toast scope visible", dom,
  "wrap instead of scrolling sideways");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/wrap status</textarea>");
check("wrap slash verbs did not fail", dom,
  "did not land as staged", false);

/* Round 186: follow-slash scene — /follow status
 * reports smart and that terminal output keeps its
 * own scrolling, a reply scrolled up stays below,
 * always jumps to the latest, already-always is
 * named, an unknown word refuses unrepeated,
 * mid-turn never acts through the queue path
 * (turn kept running, queued prompt unaffected)
 * and holds the scroll, beside a permission
 * prompt status acts without answering, shot left
 * on always with the status toast up (DEMO mock
 * state, nothing persists). */
dom = dumpDom("?scene=follow-slash");
check("follow-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("follow gap explained", dom,
  "followed only near the bottom");
check("lock on stated", dom,
  "no way to lock on");
check("status stated", dom,
  "/follow status reported smart and");
check("terminal own scrolling stated", dom,
  "terminal output keeps its");
check("smart held stated", dom,
  "stayed below under smart");
check("always stated", dom,
  "/follow always jumped to the latest");
check("already stated", dom,
  "/follow always again said already set");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("mid-turn stated", dom,
  "mid-turn /follow never acted");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was");
check("never held stated", dom,
  "never held the scroll");
check("permission stated", dom,
  "beside a permission prompt");
check("display only stated", dom,
  "Follow is display only");
check("settings stated", dom,
  "Appearance share the one");
check("own prompt stated", dom,
  "your own prompt still");
check("toast state visible", dom,
  "Follow streaming output is always");
check("toast scope visible", dom,
  "even while you are scrolled up");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/follow status</textarea>");
check("follow slash verbs did not fail", dom,
  "did not land as staged", false);

/* Round 187: density-slash scene — /density
 * status reports comfortable and that font
 * sizes never move, compact tightens the
 * computed transcript gap, already-compact is
 * named, an unknown word refuses unrepeated,
 * toggle cycles back, mid-turn spacious acts
 * through the queue path (turn kept running,
 * queued prompt unaffected), beside a
 * permission prompt status acts without
 * answering, shot left spacious with the
 * status toast up (DEMO mock state, nothing
 * persists). */
dom = dumpDom("?scene=density-slash");
check("density-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("density gap explained", dom,
  "the spacing itself");
check("small laptop stated", dom,
  "could not fit more rows");
check("status stated", dom,
  "/density status reported");
check("font sizes stated", dom,
  "font sizes");
check("compact stated", dom,
  "/density compact tightened the");
check("already stated", dom,
  "/density compact again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/density toggle cycled back to");
check("mid-turn stated", dom,
  "mid-turn /density spacious");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was");
check("permission stated", dom,
  "beside a permission prompt");
check("display only stated", dom,
  "Density is display only");
check("settings stated", dom,
  "Appearance");
check("zoom stated", dom,
  "still scales the fonts");
check("toast state visible", dom,
  "Interface density is spacious");
check("toast scope visible", dom,
  "more air around them");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/density status</textarea>");
check("density slash verbs did not fail", dom,
  "did not land as staged", false);


/* Round 188: width-slash scene — /width
 * status reports standard and the 820px
 * column, narrow resizes the computed
 * composer column, already-narrow is named,
 * an unknown word refuses unrepeated, toggle
 * cycles back, wide gives 1100px, mid-turn
 * toggle to full acts through the queue path
 * (turn kept running, queued prompt
 * unaffected), beside a permission prompt
 * status acts without answering, shot left
 * full with the status toast up (DEMO mock
 * state, nothing persists). */
dom = dumpDom("?scene=width-slash");
check("width-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("width column explained", dom,
  "centred reading");
check("fixed column stated", dom,
  "fixed at 820px");
check("status stated", dom,
  "/width status reported");
check("standard column stated", dom,
  "820px column the app");
check("narrow stated", dom,
  "/width narrow resized the");
check("narrow px stated", dom, "640px for real");
check("already stated", dom,
  "/width narrow again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/width toggle cycled back to");
check("wide stated", dom,
  "/width wide gave an 1100px");
check("mid-turn stated", dom,
  "mid-turn /width toggle");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was");
check("permission stated", dom,
  "beside a permission prompt");
check("display only stated", dom,
  "Width is display only");
check("settings stated", dom,
  "Appearance");
check("own widths stated", dom,
  "keep");
check("toast state visible", dom,
  "Transcript width is full");
check("toast scope visible", dom,
  "use the whole pane");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/width status</textarea>");
check("width slash verbs did not fail", dom,
  "did not land as staged", false);

/* Round 189: motion-slash scene — /motion
 * status reports system and what the OS
 * asks, reduced stills a real spinner's
 * computed animation, already-reduced is
 * named, an unknown word refuses
 * unrepeated, toggle cycles to full with
 * the animation back, mid-turn toggle acts
 * through the queue path (turn kept
 * running, queued prompt unaffected),
 * beside a permission prompt status acts
 * without answering, shot left reduced
 * with the status toast up (DEMO mock
 * state, nothing persists). */
dom = dumpDom("?scene=motion-slash");
check("motion-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("motion gap explained", dom,
  "prefers-reduced-motion setting");
check("read once stated", dom,
  "read once at load");
check("status stated", dom,
  "/motion status reported");
check("system stated", dom,
  "the OS deciding exactly");
check("reduced stated", dom,
  "/motion reduced stilled");
check("computed animation stated", dom,
  "computed animation to");
check("already stated", dom,
  "/motion reduced again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/motion toggle cycled to full");
check("animation back stated", dom,
  "with the animation back");
check("mid-turn stated", dom,
  "mid-turn /motion toggle");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was");
check("permission stated", dom,
  "beside a permission prompt");
check("display only stated", dom,
  "Motion is display only");
check("settings stated", dom,
  "Appearance");
check("live replies stated", dom,
  "live");
check("no animation stated", dom,
  "gain no animation");
check("toast state visible", dom,
  "Motion is reduced");
check("toast scope visible", dom,
  "whatever the OS setting says");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/motion status</textarea>");
check("motion slash verbs did not fail", dom,
  "did not land as staged", false);


/* Round 190: contrast-slash scene — /contrast
 * status reports system and what the OS
 * asks, high strengthens the computed body
 * text colour and focus outline, already-
 * high is named, an unknown word refuses
 * unrepeated, toggle cycles back to system,
 * mid-turn toggle acts through the queue
 * path (turn kept running, queued prompt
 * unaffected), beside a permission prompt
 * status acts without answering, shot left
 * high with the status toast up (DEMO mock
 * state, nothing persists). */
dom = dumpDom("?scene=contrast-slash");
check("contrast-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("contrast gap explained", dom,
  "prefers-contrast");
check("ignored stated", dom,
  "setting ignored");
check("status stated", dom,
  "/contrast status reported");
check("system stated", dom,
  "the OS deciding");
check("high stated", dom,
  "/contrast high strengthened");
check("computed colour stated", dom,
  "computed body text colour to");
check("focus outline stated", dom,
  "focus outline to 3px");
check("already stated", dom,
  "/contrast high again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/contrast toggle cycled back");
check("mid-turn stated", dom,
  "mid-turn /contrast toggle");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was");
check("permission stated", dom,
  "beside a permission prompt");
check("display only stated", dom,
  "Contrast is display only");
check("settings stated", dom,
  "Appearance");
check("theme separate stated", dom,
  "theme choice is separate");
check("forced-colors stated", dom,
  "forced-colors mode still");
check("toast state visible", dom,
  "Contrast is high");
check("toast scope visible", dom,
  "whatever the OS setting says");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/contrast status</textarea>");
check("contrast slash verbs did not fail", dom,
  "did not land as staged", false);

/* Round 191: sendkey-slash scene — /sendkey
 * status reports enter, ctrl-enter leaves a
 * plain Enter keydown unsubmitted (a new
 * line) with the hint naming Ctrl+Enter,
 * Ctrl+Enter submits through the real
 * composer handler, already-set is named,
 * an unknown word refuses unrepeated,
 * toggle flips back and plain Enter submits
 * again, an IME composition Enter submits
 * nothing, mid-turn toggle acts through the
 * queue path (turn kept running, queued
 * prompt unaffected), beside a permission
 * prompt status acts without answering,
 * shot left ctrl-enter with the status
 * toast up (DEMO mock state, nothing
 * persists). */
dom = dumpDom("?scene=sendkey-slash");
check("sendkey-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("sendkey gap explained", dom,
  "plain Enter used to always");
check("half-written stated", dom,
  "half-written prompt");
check("status stated", dom,
  "/sendkey status reported");
check("default stated", dom,
  "enter, the default");
check("plain enter stated", dom,
  "left a plain");
check("new line stated", dom,
  "Enter unsubmitted");
check("hint stated", dom,
  "hint naming Ctrl+Enter");
check("hint visible", dom, "Ctrl+Enter send");
check("ctrl submit stated", dom,
  "Ctrl+Enter submitted through");
check("real handler stated", dom,
  "the real composer handler");
check("already stated", dom,
  "/sendkey ctrl-enter again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/sendkey toggle flipped back");
check("plain resubmit stated", dom,
  "plain Enter submitted again");
check("ime stated", dom,
  "an IME composition Enter");
check("mid-turn stated", dom,
  "mid-turn /sendkey toggle");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was");
check("permission stated", dom,
  "beside a permission prompt");
check("composer only stated", dom,
  "Send key is composer only");
check("settings stated", dom,
  "Appearance");
check("button stated", dom,
  "Send/Queue button works the same");
check("terminal stated", dom,
  "palette keep their own Enter");
check("toast state visible", dom,
  "Send key is ctrl-enter");
check("toast scope visible", dom,
  "stray Enter cannot");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/sendkey status</textarea>");
check("sendkey slash verbs did not fail", dom,
  "did not land as staged", false);

/* Round 192: linenumbers-slash scene —
 * /linenumbers status reports off, on shows
 * the gutter beside a block already on
 * screen while its text stays exactly the
 * code (Copy reads that), already-set is
 * named, an unknown word refuses
 * unrepeated, toggle hides the gutter,
 * mid-turn toggle acts through the queue
 * path (turn kept running, queued prompt
 * unaffected), beside a permission prompt
 * status acts without answering, shot left
 * on with the gutter visible and the status
 * toast up (DEMO mock state, nothing
 * persists). */
dom = dumpDom("?scene=linenumbers-slash");
check("linenumbers-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("linenumbers gap explained", dom,
  "code blocks had");
check("counting stated", dom,
  "counting by eye");
check("status stated", dom,
  "/linenumbers status");
check("default stated", dom,
  "off, the default");
check("gutter hidden stated", dom,
  "gutter hidden");
check("on stated", dom,
  "/linenumbers on showed the");
check("gutter beside stated", dom,
  "gutter beside the block above");
check("copy clean stated", dom,
  "Copy never includes");
check("already stated", dom,
  "/linenumbers on again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/linenumbers toggle hid the");
check("mid-turn stated", dom,
  "mid-turn /linenumbers");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "transcript code");
check("settings stated", dom,
  "Appearance");
check("diff stated", dom,
  "diff pane keeps");
check("terminal stated", dom,
  "terminal");
check("toast state visible", dom,
  "Line numbers are on");
check("toast scope visible", dom,
  "Copy, selection and");
check("gutter rendered", dom,
  "code-gutter");
check("code rendered", dom,
  "let total = add(2, 3);");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/linenumbers status</textarea>");
check("linenumbers slash verbs did not fail", dom,
  "did not land as staged", false);

/* Round 193: tabsize-slash scene —
 * /tabsize status reports 8, /tabsize 4
 * narrows a tab-indented block already on
 * screen while its text keeps its real tab
 * characters (Copy reads that),
 * already-set is named, an unknown word
 * refuses unrepeated, toggle cycles to 8,
 * mid-turn toggle acts through the queue
 * path (turn kept running, queued prompt
 * unaffected), beside a permission prompt
 * status acts without answering, shot left
 * at 4 with the status toast up (DEMO mock
 * state, nothing persists). */
dom = dumpDom("?scene=tabsize-slash");
check("tabsize-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("tabsize gap explained", dom,
  "fixed 8 columns");
check("sprawl stated", dom,
  "tab-indented code sprawled");
check("status stated", dom,
  "/tabsize status");
check("default stated", dom,
  "reported 8, the default");
check("narrow stated", dom,
  "/tabsize 4 narrowed the");
check("real tabs stated", dom,
  "kept its real tab characters");
check("copy stated", dom,
  "Copy still copies tabs");
check("already stated", dom,
  "/tabsize 4 again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/tabsize toggle cycled back");
check("mid-turn stated", dom,
  "mid-turn /tabsize");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "Tab size is display only");
check("settings stated", dom,
  "Appearance");
check("never rewritten stated", dom,
  "never");
check("toast state visible", dom,
  "Tab size is 4");
check("toast scope visible", dom,
  "never rewritten");
check("code rendered", dom,
  "total := add(2, 3)");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/tabsize status</textarea>");
check("tabsize slash verbs did not fail", dom,
  "did not land as staged", false);


/* Round 194: spellcheck-slash scene —
 * /spellcheck status reports system with
 * no attribute set (exactly as before),
 * /spellcheck off sets it false leaving a
 * typed draft untouched, off again says
 * already set, an unknown word refuses
 * unrepeated, toggle cycles back to
 * system (attribute removed), mid-turn
 * toggle acts through the queue path
 * (turn kept running, queued prompt
 * unaffected), beside a permission
 * prompt status acts without answering,
 * shot left at off with the status toast
 * up (DEMO mock state, nothing
 * persists). */
dom = dumpDom("?scene=spellcheck-slash");
check("spellcheck-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("spellcheck gap explained", dom,
  "carried no spellcheck");
check("squiggles stated", dom,
  "collected squiggles was");
check("status stated", dom,
  "/spellcheck status");
check("default stated", dom,
  "reported system, the default");
check("no attribute stated", dom,
  "with no attribute set");
check("off stated", dom,
  "/spellcheck off set the");
check("draft untouched stated", dom,
  "draft already typed untouched");
check("already stated", dom,
  "/spellcheck off again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/spellcheck toggle cycled");
check("attribute removed stated", dom,
  "removed");
check("mid-turn stated", dom,
  "mid-turn /spellcheck");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "Spellcheck is composer only");
check("settings stated", dom,
  "Appearance");
check("never corrected stated", dom,
  "never");
check("toast state visible", dom,
  "Spellcheck is off");
check("toast scope visible", dom,
  "collect no squiggles");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/spellcheck status</textarea>");
check("spellcheck slash verbs did not fail", dom,
  "did not land as staged", false);


/* Round 195: autocorrect-slash scene —
 * /autocorrect status reports system
 * with no attributes set (exactly as
 * before), /autocorrect off sets them
 * off/none leaving a typed draft
 * untouched, off again says already
 * set, an unknown word refuses
 * unrepeated, toggle cycles back to
 * system (attributes removed), mid-turn
 * toggle acts through the queue path
 * (turn kept running, queued prompt
 * unaffected), beside a permission
 * prompt status acts without
 * answering, shot left at off with the
 * status toast up (DEMO mock state,
 * nothing persists). */
dom = dumpDom("?scene=autocorrect-slash");
check("autocorrect-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("autocorrect gap explained", dom,
  "carried no autocorrect");
check("rewrite risk stated", dom,
  "rewrite identifiers and paths");
check("status stated", dom,
  "/autocorrect status");
check("default stated", dom,
  "reported system, the default");
check("no attributes stated", dom,
  "with no attributes set");
check("off stated", dom,
  "/autocorrect off set them");
check("draft untouched stated", dom,
  "draft already typed untouched");
check("already stated", dom,
  "/autocorrect off again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/autocorrect toggle cycled");
check("attributes removed stated", dom,
  "removed");
check("mid-turn stated", dom,
  "mid-turn /autocorrect");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "Autocorrect is composer only");
check("settings stated", dom,
  "Appearance");
check("never rewrites stated", dom,
  "never");
check("toast state visible", dom,
  "Autocorrect is off");
check("toast scope visible", dom,
  "left as typed");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/autocorrect status</textarea>");
check("autocorrect slash verbs did not fail", dom,
  "did not land as staged", false);

/* Round 196: autocomplete-slash scene —
 * /autocomplete status reports system
 * with no attribute set (exactly as
 * before), /autocomplete off sets it
 * off leaving a typed draft untouched,
 * off again says already set, an
 * unknown word refuses unrepeated,
 * toggle cycles back to system
 * (attribute removed), mid-turn toggle
 * acts through the queue path (turn
 * kept running, queued prompt
 * unaffected), beside a permission
 * prompt status acts without
 * answering, shot left at off with the
 * status toast up (DEMO mock state,
 * nothing persists). */
dom = dumpDom("?scene=autocomplete-slash");
check("autocomplete-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("autocomplete gap explained", dom,
  "carried no autocomplete");
check("secret risk stated", dom,
  "holding");
check("status stated", dom,
  "/autocomplete status");
check("default stated", dom,
  "reported system, the default");
check("no attribute stated", dom,
  "with no attribute set");
check("off stated", dom,
  "/autocomplete off set it");
check("draft untouched stated", dom,
  "draft already typed untouched");
check("already stated", dom,
  "/autocomplete off again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/autocomplete toggle cycled");
check("attribute removed stated", dom,
  "removed");
check("mid-turn stated", dom,
  "mid-turn /autocomplete");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "Autocomplete is composer only");
check("menus separate stated", dom,
  "menus");
check("settings stated", dom,
  "Appearance");
check("never deletes stated", dom,
  "never deletes");
check("toast state visible", dom,
  "Autocomplete is off");
check("toast scope visible", dom,
  "not to offer or remember");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/autocomplete status</textarea>");
check("autocomplete slash verbs did not fail", dom,
  "did not land as staged", false);
/* Round 198: fontsize-slash scene —
 * /fontsize status reports standard
 * at 14px (exactly as before),
 * /fontsize large sets 15.5px
 * leaving a typed draft untouched,
 * large again says already set, an
 * unknown word refuses unrepeated,
 * toggle cycles to xlarge (17px),
 * mid-turn toggle acts through the
 * queue path (turn kept running,
 * queued prompt unaffected), beside
 * a permission prompt status acts
 * without answering, shot left at
 * large with the status toast up
 * (DEMO mock state, nothing
 * persists). Computed composer
 * sizes are asserted in-scene. */
dom = dumpDom("?scene=fontsize-slash");
check("fontsize-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("fontsize gap explained", dom,
  "zoom scaled the whole interface");
check("sidebar cost stated", dom,
  "enlarging the sidebar");
check("status stated", dom,
  "/fontsize status");
check("default stated", dom,
  "reported standard, the default");
check("default size stated", dom,
  "at 14px exactly as before");
check("large stated", dom,
  "/fontsize large set");
check("large size stated", dom, "15.5px");
check("draft untouched stated", dom,
  "draft already typed untouched");
check("already stated", dom,
  "/fontsize large again said");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/fontsize toggle cycled");
check("xlarge stated", dom, "xlarge at 17px");
check("mid-turn stated", dom,
  "mid-turn /fontsize");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "Font size is reading text only");
check("chrome unchanged stated", dom,
  "keep their sizes");
check("settings stated", dom,
  "Appearance");
check("text unchanged stated", dom,
  "text itself is unchanged");
check("toast state visible", dom,
  "Font size is large");
check("toast scope visible", dom,
  "keep their sizes either way");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/fontsize status</textarea>");
check("fontsize slash verbs did not fail", dom,
  "did not land as staged", false);
/* Round 199: lineheight-slash scene —
 * /lineheight status reports
 * standard at 1.65 (exactly as
 * before), /lineheight relaxed sets
 * 1.9 leaving a typed draft
 * untouched, relaxed again says
 * already set, an unknown word
 * refuses unrepeated, toggle cycles
 * to compact (1.45), mid-turn
 * toggle acts through the queue
 * path (turn kept running, queued
 * prompt unaffected), beside a
 * permission prompt status acts
 * without answering, shot left at
 * relaxed with the status toast up
 * (DEMO mock state, nothing
 * persists). Computed composer line
 * heights are asserted in-scene. */
dom = dumpDom("?scene=lineheight-slash");
check("lineheight-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("lineheight gap explained", dom,
  "space between its lines was");
check("fixed spacing stated", dom,
  "no way to");
check("status stated", dom,
  "/lineheight status");
check("default stated", dom,
  "reported standard, the");
check("default spacing stated", dom,
  "at 1.65 exactly");
check("relaxed stated", dom,
  "/lineheight relaxed set");
check("relaxed spacing stated", dom, "1.9");
check("draft untouched stated", dom,
  "draft already typed untouched");
check("already stated", dom,
  "/lineheight relaxed again");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/lineheight toggle cycled");
check("compact stated", dom, "compact at 1.45");
check("mid-turn stated", dom,
  "mid-turn /lineheight");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "Line height is reading lines");
check("chrome unchanged stated", dom,
  "keep");
check("settings stated", dom,
  "Appearance");
check("text unchanged stated", dom,
  "text itself is unchanged");
check("toast state visible", dom,
  "Line height is relaxed");
check("toast scope visible", dom,
  "keep their spacing either way");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/lineheight status</textarea>");
check("lineheight slash verbs did not fail", dom,
  "did not land as staged", false);
/* Round 200: font-slash scene —
 * /font status reports sans (the
 * default, exactly as before),
 * /font serif sets the system
 * serif stack leaving a typed
 * draft untouched, serif again
 * says already set, an unknown
 * word refuses unrepeated, toggle
 * cycles to mono, mid-turn toggle
 * acts through the queue path
 * (turn kept running, queued
 * prompt unaffected), beside a
 * permission prompt status acts
 * without answering, shot left at
 * serif with the status toast up
 * (DEMO mock state, nothing
 * persists). Computed composer
 * font families asserted
 * in-scene. */
dom = dumpDom("?scene=font-slash");
check("font-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("font gap explained", dom,
  "but its face was");
check("fixed face stated", dom,
  "no serif for");
check("status stated", dom,
  "/font status");
check("default stated", dom,
  "reported sans, the");
check("default face stated", dom,
  "default, exactly as before");
check("serif stated", dom,
  "/font serif set the");
check("serif stack stated", dom, "system serif stack");
check("draft untouched stated", dom,
  "draft already typed untouched");
check("already stated", dom,
  "/font serif again");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/font toggle cycled");
check("mono stated", dom, "to mono");
check("mid-turn stated", dom,
  "mid-turn /font");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "Font is reading text");
check("chrome unchanged stated", dom,
  "keep their faces");
check("settings stated", dom,
  "Appearance");
check("system stacks stated", dom,
  "system stacks only with");
check("nothing downloaded stated", dom,
  "nothing downloaded");
check("text unchanged stated", dom,
  "text itself is unchanged");
check("toast state visible", dom,
  "Font is serif");
check("toast scope visible", dom,
  "theirs either way");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/font status</textarea>");
check("font slash verbs did not fail", dom,
  "did not land as staged", false);
/* Round 201: paragraph-slash
 * scene — /paragraph status
 * reports standard (the default,
 * exactly as before), /paragraph
 * relaxed sets the 18px gap
 * leaving a typed draft
 * untouched, relaxed again says
 * already set, an unknown word
 * refuses unrepeated, toggle
 * cycles to compact, mid-turn
 * toggle acts through the queue
 * path (turn kept running, queued
 * prompt unaffected), beside a
 * permission prompt status acts
 * without answering, shot left at
 * relaxed with the status toast
 * up (DEMO mock state, nothing
 * persists). Computed paragraph
 * margins asserted in-scene. */
dom = dumpDom("?scene=paragraph-slash");
check("paragraph-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("paragraph gap explained", dom,
  "paragraph margins were");
check("fixed gap stated", dom,
  "fixed at 10px");
check("status stated", dom,
  "/paragraph status");
check("default stated", dom,
  "reported standard, the");
check("default gap stated", dom,
  "default, exactly as before");
check("relaxed stated", dom,
  "/paragraph relaxed set the");
check("relaxed gap stated", dom, "18px gap");
check("draft untouched stated", dom,
  "draft already typed untouched");
check("already stated", dom,
  "/paragraph relaxed again");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/paragraph toggle cycled");
check("compact stated", dom, "to compact");
check("mid-turn stated", dom,
  "mid-turn /paragraph");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "Paragraph spacing is transcript");
check("chrome unchanged stated", dom,
  "keep their spacing");
check("settings stated", dom,
  "Appearance");
check("headings stated", dom,
  "headings and code blocks");
check("own margins stated", dom,
  "keep their own margins");
check("text unchanged stated", dom,
  "text itself is unchanged");
check("toast state visible", dom,
  "Paragraph spacing is relaxed");
check("toast scope visible", dom,
  "their margins either way");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/paragraph status</textarea>");
check("paragraph slash verbs did not fail", dom,
  "did not land as staged", false);
/* Round 202: codesize-slash
 * scene — /codesize status
 * reports standard (the default,
 * exactly as before), /codesize
 * large scales transcript code
 * to 112% leaving a typed draft
 * untouched, large again says
 * already set, an unknown word
 * refuses unrepeated, toggle
 * cycles to xlarge, mid-turn
 * toggle acts through the queue
 * path (turn kept running, queued
 * prompt unaffected), beside a
 * permission prompt status acts
 * without answering, shot left at
 * large with the status toast
 * up (DEMO mock state, nothing
 * persists). Computed code font
 * sizes asserted in-scene. */
dom = dumpDom("?scene=codesize-slash");
check("codesize-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("code scale explained", dom,
  "code had no scale of its own");
check("base size stated", dom,
  "base code size together");
check("status stated", dom,
  "/codesize status");
check("default stated", dom,
  "reported standard, the");
check("default scale stated", dom,
  "default, exactly as before");
check("large stated", dom,
  "/codesize large scaled");
check("large scale stated", dom, "112%");
check("draft untouched stated", dom,
  "draft already typed untouched");
check("already stated", dom,
  "/codesize large again");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/codesize toggle cycled");
check("xlarge stated", dom, "to xlarge");
check("mid-turn stated", dom,
  "mid-turn /codesize");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "Code size is transcript");
check("chrome unchanged stated", dom,
  "keep their sizes");
check("settings stated", dom,
  "Appearance");
check("reading text stated", dom,
  "reading text, thinking text");
check("code unchanged stated", dom,
  "code itself is unchanged");
check("toast state visible", dom,
  "Code size is large (112%)");
check("toast scope visible", dom,
  "their sizes either way");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/codesize status</textarea>");
check("codesize slash verbs did not fail", dom,
  "did not land as staged", false);
/* Round 203: headings-slash
 * scene — /headings status
 * reports standard (the default,
 * exactly as before), /headings
 * large separates top-level
 * (118%) from sub-level (108%)
 * leaving a typed draft
 * untouched, large again says
 * already set, an unknown word
 * refuses unrepeated, toggle
 * cycles to xlarge, mid-turn
 * toggle acts through the queue
 * path (turn kept running, queued
 * prompt unaffected), beside a
 * permission prompt status acts
 * without answering, shot left at
 * large with the status toast
 * up (DEMO mock state, nothing
 * persists). Computed heading
 * font sizes asserted in-scene. */
dom = dumpDom("?scene=headings-slash");
check("headings-slash scene is DEMO-labelled", dom, "DEMO");
check("mock state stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("flat headings explained", dom,
  "separated by weight alone");
check("both levels stated", dom,
  "at both levels");
check("status stated", dom,
  "/headings status");
check("default stated", dom,
  "reported standard, the");
check("default scale stated", dom,
  "default, exactly as before");
check("large stated", dom,
  "/headings large separated");
check("top scale stated", dom, "118%");
check("sub scale stated", dom, "108%");
check("draft untouched stated", dom,
  "draft already typed untouched");
check("already stated", dom,
  "/headings large again");
check("unknown refusal stated", dom,
  "an unknown word refused unrepeated");
check("toggle stated", dom,
  "/headings toggle cycled");
check("xlarge stated", dom, "to xlarge");
check("mid-turn stated", dom,
  "mid-turn /headings");
check("turn kept stated", dom, "the turn kept");
check("queued unaffected stated", dom,
  "queued prompt was unaffected");
check("permission stated", dom,
  "beside a permission prompt");
check("scope stated", dom,
  "Heading size is transcript");
check("chrome unchanged stated", dom,
  "keep their sizes");
check("settings stated", dom,
  "Appearance");
check("body text stated", dom,
  "body text, thinking text");
check("margins stated", dom,
  "heading margins, weight and");
check("text unchanged stated", dom,
  "text itself is unchanged");
check("toast state visible", dom,
  "Headings are large (top-level 118%");
check("toast scope visible", dom,
  "their sizes either way");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the command", dom,
  "/headings status</textarea>");
check("headings slash verbs did not fail", dom,
  "did not land as staged", false);
/* Round 204: blockquote scene —
 * consecutive quote lines form one
 * blockquote (soft wrap joined,
 * blank quote line a new
 * paragraph, inline bold/code/
 * https link inside), own prompt
 * keeps its leading ">" literal,
 * stored text unchanged, and
 * rendering beside a running
 * turn/queued prompt/permission
 * prompt changed none of them
 * (DEMO mock transcript, nothing
 * persists). Computed border/
 * padding/margins asserted
 * in-scene. */
dom = dumpDom("?scene=blockquote");
check("blockquote scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("literal before stated", dom,
  "literal \"&gt; \" paragraphs");
check("one blockquote stated", dom,
  "formed one blockquote");
check("soft wrap stated", dom,
  "soft-wrapped lines joined");
check("second paragraph stated", dom,
  "second paragraph");
check("inline stated", dom,
  "bold, inline code and an");
check("https link stated", dom, "https link worked inside");
check("rule stated", dom, "quiet 2px rule");
check("muted stated", dom, "muted text");
check("own prompt stated", dom,
  "prompt above kept its");
check("own literal stated", dom,
  "leading \"&gt;\" literal");
check("stored text stated", dom,
  "stored text Copy reads");
check("source unchanged stated", dom,
  "stayed the source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered");
check("one level stated", dom, "one level");
check("nested stated", dom, "nested \"&gt;&gt;\"");
check("inside not parsed stated", dom,
  "inside a quote are not parsed");
check("no lazy stated", dom, "no lazy continuation");
check("fenced stated", dom, "in fenced code or");
check("display only stated", dom, "Display only");
check("streaming stated", dom,
  "streaming");
check("blockquote element rendered", dom, "<blockquote>");
check("quote bold rendered", dom,
  "<strong>first</strong>");
check("quote code rendered", dom, "<code>42</code>");
check("own prompt literal rendered", dom,
  "&gt; my own prompt stays literal");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the quote", dom,
  "&gt; quoted text renders as a quote now</textarea>");
check("blockquote rendering did not fail", dom,
  "did not land as staged", false);
/* Round 205: table scene —
 * a header plus a matching
 * delimiter row form one table
 * (alignment colons honoured,
 * inline bold/code/https link and
 * an escaped pipe in cells), own
 * prompt keeps its pipes literal,
 * stored text unchanged, and
 * rendering beside a running
 * turn/queued prompt/permission
 * prompt changed none of them
 * (DEMO mock transcript, nothing
 * persists). Computed border/
 * padding/alignment/overflow
 * asserted in-scene. */
dom = dumpDom("?scene=table");
check("table scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("literal before stated", dom,
  "literal pipe");
check("one table stated", dom,
  "formed one table");
check("alignment stated", dom,
  "alignment colons were");
check("pad truncate stated", dom,
  "short rows pad");
check("inline stated", dom,
  "bold, inline code, an https");
check("escaped pipe stated", dom,
  "escaped pipe");
check("scrolls stated", dom,
  "scrolls sideways");
check("never widens stated", dom,
  "never widens the");
check("own prompt stated", dom,
  "prompt above kept its pipes");
check("stored text stated", dom,
  "stored text");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered");
check("three hyphens stated", dom,
  "three hyphens");
check("inside not parsed stated", dom,
  "inside a quote, list or");
check("code pipe stated", dom,
  "pipe inside inline code still");
check("ends table stated", dom,
  "non-pipe line ends the table");
check("display only stated", dom, "Display only");
check("streaming stated", dom,
  "streaming");
check("table element rendered", dom,
  '<table class="md-table">');
check("left header rendered", dom,
  '<th scope="col" class="md-align-left">Lane</th>');
check("centre header rendered", dom,
  'class="md-align-center"><strong>State</strong></th>');
check("right cell rendered", dom,
  '<td class="md-align-right">12</td>');
check("code cell rendered", dom,
  "<code>alpha</code>");
check("escaped pipe rendered", dom,
  "beta | gamma");
check("own prompt literal rendered", dom,
  "| my | own | prompt | stays literal");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the header", dom,
  "| Lane | State | Calls |</textarea>");
check("table rendering did not fail", dom,
  "did not land as staged", false);
/* Round 206: emphasis scene —
 * "*text*", "_text_" and
 * "~~text~~" render italic/struck
 * (both for "***text***"), nesting
 * with bold and inside link text,
 * while code spans, snake_case
 * names, spaced or unclosed
 * delimiters, a single tilde and
 * your own prompt stay literal,
 * stored text unchanged, and
 * rendering beside a running
 * turn/queued prompt/permission
 * prompt changed none of them
 * (DEMO mock transcript, nothing
 * persists). Computed italic/
 * line-through/muted colour
 * asserted in-scene. */
dom = dumpDom("?scene=emphasis");
check("emphasis scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("literal before stated", dom,
  "asterisks, underscores and tildes before");
check("italic rendered stated", dom,
  "<em>text</em> and <em>text</em> rendered");
check("struck rendered stated", dom,
  "<del>text</del> rendered struck");
check("both rendered stated", dom,
  "<strong><em>text</em></strong> rendered both");
check("nesting stated", dom,
  "nest with bold and inside");
check("code spans stated", dom, "code spans,");
check("snake case stated", dom,
  "snake_case names, spaced or");
check("single tilde stated", dom,
  "a single tilde stayed literal");
check("muted stated", dom, "deleted text muted");
check("own prompt stated", dom,
  "own prompt above keeping its");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("hug stated", dom, "delimiters must hug");
check("underscore pair stated", dom,
  "underscore pair inside");
check("span lines stated", dom, "span lines");
check("innermost stated", dom, "innermost span");
check("display only stated", dom, "Display only");
check("streaming stated", dom, "streaming");
check("em rendered", dom, "<em>ready</em>");
check("del rendered", dom, "<del>old</del>");
check("code literal rendered", dom,
  "<code>*code*</code>");
check("snake case rendered", dom,
  "snake_case names");
check("both rendered", dom,
  "<strong><em>Both at once</em></strong>");
check("own prompt literal rendered", dom,
  "*my* own prompt stays literal");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the emphasis", dom,
  "*italic* and ~~struck~~ render now</textarea>");
check("emphasis rendering did not fail", dom,
  "did not land as staged", false);
/* Round 207: tasklist scene —
 * "- [ ]" / "- [x]" render
 * disabled checkboxes (checked +
 * muted text when done), inline
 * formatting in item text, task
 * and plain items mixing, while
 * "[y]", "[x]no-space", numbered,
 * quoted and coded markers and
 * your own prompt stay literal,
 * stored text unchanged, and
 * rendering beside a running
 * turn/queued prompt/permission
 * prompt changed none of them
 * (DEMO mock transcript, nothing
 * persists). Computed list-style/
 * muted colour/checkbox state
 * asserted in-scene. */
dom = dumpDom("?scene=tasklist");
check("tasklist scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("literal before stated", dom,
  "literal brackets before");
check("checkboxes stated", dom,
  "disabled checkboxes (checked with");
check("muted stated", dom, "muted text when done");
check("inline formatting stated", dom,
  "formatting worked in the item text");
check("mixing stated", dom,
  "task and plain items mixed in one");
check("literal markers stated", dom,
  "[y], [x]no-space, numbered,");
check("quoted coded stated", dom,
  "quoted and coded markers stayed literal");
check("own prompt stated", dom,
  "own prompt above keeping");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("unordered stated", dom,
  "unordered items");
check("flatten stated", dom,
  "indentation flattens");
check("display only stated", dom, "display only");
check("toggles nothing stated", dom,
  "toggles nothing");
check("not app task list stated", dom,
  "not the app");
check("streaming stated", dom, "Streaming stays plain");
check("done box rendered", dom,
  '<input type="checkbox" disabled="" checked="" aria-label="Done">');
check("open box rendered", dom,
  '<input type="checkbox" disabled="" aria-label="Not done">');
check("done text rendered", dom,
  '<span class="md-task-done">Read the failing test</span>');
check("bold item rendered", dom,
  "<strong>parser</strong>");
check("code item rendered", dom,
  "<code>cargo test</code>");
check("plain item rendered", dom,
  "<li>Plain items still mix in</li>");
check("own prompt literal rendered", dom,
  "- [ ] my own prompt stays literal");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the task item", dom,
  "- [ ] task items render now</textarea>");
check("tasklist rendering did not fail", dom,
  "did not land as staged", false);
check("no literal marker in reply", dom,
  "<li>[x] Read the failing test", false);
/* Round 208: divider scene —
 * thematic breaks through the
 * real renderMarkdown and
 * renderMessage (DEMO mock
 * transcript, labelled; nothing
 * persists): "---"/"***"/"___"
 * render one quiet rule in the
 * existing border colour,
 * spaced markers included,
 * while short/mixed/trailing/
 * deep-indent/quoted/coded
 * rules, raw HTML and the
 * user's own prompt stay
 * literal, the stored text Copy
 * reads is unchanged, and
 * rendering beside a running
 * turn, a queued prompt and a
 * waiting permission prompt
 * changed none of them and
 * answered nothing (asserted
 * in-scene, computed border
 * style/width read back). */
dom = dumpDom("?scene=divider");
check("divider scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("literal before stated", dom,
  "literal dashes before");
check("rule stated", dom,
  "rendered one quiet rule");
check("spaced markers stated", dom,
  "spaced markers and leading spaces included");
check("list closing stated", dom,
  "a rule closed the open list");
check("literal rules stated", dom,
  "mixed markers and trailing text");
check("deep indent stated", dom, "deep indent");
check("quoted coded stated", dom,
  "quoted and coded");
check("own prompt stated", dom,
  "own prompt above keeping");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("same marker stated", dom,
  "three or more of the same marker only");
check("setext stated", dom, "not a setext heading");
check("display only stated", dom, "Display only");
check("streaming stated", dom, "streaming stays plain");
check("first rule rendered", dom,
  '<hr class="md-rule">');
check("sections rendered", dom,
  "First section (DEMO)");
check("third section rendered", dom, "Third section");
check("own prompt literal rendered", dom,
  "--- my own prompt stays literal");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the divider", dom,
  "--- dividers render now</textarea>");
check("divider rendering did not fail", dom,
  "did not land as staged", false);
check("no literal separator in reply", dom,
  "<p>---</p>", false);
/* Round 209: autolink scene —
 * bare and angle URLs through
 * the real renderMarkdown and
 * renderMessage (DEMO mock
 * transcript, labelled; nothing
 * persists): both render the
 * same link a Markdown link
 * renders, sentence
 * punctuation outside, balanced
 * brackets in, localhost and a
 * query string working, while
 * www/ftp/email, a host with
 * no dot, a glued scheme, a
 * coded URL, raw HTML and the
 * user's own prompt stay
 * literal, the stored text Copy
 * reads is unchanged, and
 * rendering beside a running
 * turn, a queued prompt and a
 * waiting permission prompt
 * changed none of them and
 * answered nothing (asserted
 * in-scene, computed
 * overflow-wrap read back). */
dom = dumpDom("?scene=autolink");
check("autolink scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("literal before stated", dom,
  "literal text before");
check("same link stated", dom,
  "rendered the same link");
check("punctuation stated", dom,
  "sentence punctuation stayed outside");
check("brackets stated", dom,
  "balanced brackets stayed in");
check("localhost stated", dom,
  "localhost and a query string");
check("literal shapes stated", dom,
  "www, ftp, email, a");
check("no dot stated", dom, "host with no dot");
check("coded stated", dom, "coded URL stayed literal");
check("own prompt stated", dom,
  "own prompt above keeping");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("http only stated", dom,
  "http and https");
check("image stated", dom,
  "image syntax is still not parsed");
check("display only stated", dom, "Display only");
check("click stated", dom,
  "following a link is");
check("streaming stated", dom, "streaming stays");
check("bare link rendered", dom,
  '<a href="https://github.com/example/repo/pull/12"');
check("angle link rendered", dom,
  '<a href="https://example.com/release-notes"');
check("localhost link rendered", dom,
  '<a href="http://localhost:3000/app?demo=1&amp;mock=1"');
check("coded URL literal rendered", dom,
  "<code>https://example.com/in-code</code>");
check("own prompt literal rendered", dom,
  "https://example.com my own prompt");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the URL", dom,
  "https://example.com autolinks render now</textarea>");
check("autolink rendering did not fail", dom,
  "did not land as staged", false);
/* Round 210: nestedlist scene —
 * indented items through the
 * real renderMarkdown and
 * renderMessage (DEMO mock
 * transcript, labelled; nothing
 * persists): an item indented
 * two or more columns nests
 * inside the item above,
 * bullet, numbered and task
 * items mix, dedenting closes
 * levels, a tab counts as
 * four, one extra column is
 * the same level, depth caps
 * at six, a blank or non-item
 * line ends the list, quoted,
 * coded and own-prompt items
 * stay literal, raw HTML stays
 * escaped, the stored text
 * Copy reads is unchanged, and
 * rendering beside a running
 * turn, a queued prompt and a
 * waiting permission prompt
 * changed none of them and
 * answered nothing (asserted
 * in-scene, computed nested
 * margin read back). */
dom = dumpDom("?scene=nestedlist");
check("nestedlist scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("flattened before stated", dom,
  "sub-bullets flattened");
check("nesting stated", dom,
  "nested inside the");
check("mixing stated", dom,
  "bullet, numbered");
check("dedent stated", dom,
  "dedenting");
check("tab stated", dom, "a tab counted as");
check("one column stated", dom,
  "one extra column stayed");
check("cap stated", dom, "depth capped");
check("blank ends stated", dom,
  "non-item line ended the list");
check("own prompt stated", dom,
  "own prompt above");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("loose stated", dom, "no loose lists");
check("numbers stated", dom,
  "typed numbers are not honoured");
check("display only stated", dom, "Display only");
check("streaming stated", dom, "streaming stays");
check("plan rendered", dom,
  "Ship the parser fix");
check("done sub rendered", dom,
  "Reproduce the flattening");
check("open sub rendered", dom,
  "Add the nesting tests");
check("numbered sub rendered", dom,
  "Two-space indent");
check("notes rendered", dom,
  "Write the release notes");
check("bold sub rendered", dom,
  "<strong>Bold</strong> sub-point");
check("own prompt literal rendered", dom,
  "- stays literal");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the item", dom,
  "- nested lists render now</textarea>");
check("nested list rendering did not fail", dom,
  "did not land as staged", false);
/* Round 211: footnote scene —
 * citations through the real
 * renderMarkdown and
 * renderMessage (DEMO mock
 * transcript, labelled; nothing
 * persists): references number
 * by first-reference order,
 * repeats keep their number,
 * notes land at the end of the
 * reply with backlinks, anchor
 * ids are unique per render,
 * and undefined, unreferenced,
 * duplicate, empty, coded and
 * quoted definitions and the
 * own prompt stay literal, raw
 * HTML stays escaped, and the
 * stored text Copy reads is
 * unchanged, beside a staged
 * turn, queue and permission
 * prompt (asserted in-scene,
 * computed footnote size and
 * rule read back). */
dom = dumpDom("?scene=footnote");
check("footnote scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("literal before stated", dom,
  "citations rendered literally");
check("numbering stated", dom,
  "numbered by first");
check("repeats stated", dom,
  "repeats kept their");
check("end section stated", dom,
  "notes landed at the end");
check("backlinks stated", dom, "backlinks");
check("undefined stated", dom, "undefined");
check("unreferenced stated", dom, "unreferenced");
check("duplicate stated", dom, "duplicate");
check("empty stated", dom, "empty");
check("coded stated", dom, "coded");
check("quoted stated", dom, "quoted");
check("own prompt stated", dom,
  "own prompt above");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("single-line stated", dom,
  "single-line");
check("continuation stated", dom,
  "no continuation");
check("display only stated", dom, "Display only");
check("streaming stated", dom, "streaming");
check("claim rendered", dom,
  "The parser fix landed");
check("footnote section rendered", dom,
  'class="md-footnotes"');
check("first note rendered", dom, "Commit notes");
check("second note rendered", dom,
  "Benchmark notes");
check("note link rendered", dom,
  '<a href="https://example.com/bench"');
check("note bold rendered", dom,
  "<strong>bold</strong> text");
check("note code rendered", dom,
  "<code>parser.rs</code>");
check("backlink rendered", dom,
  'class="md-fn-back"');
check("own prompt literal rendered", dom,
  "[^1]: not a footnote here");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the reference", dom,
  "[^1] footnotes render now</textarea>");
check("footnote rendering did not fail", dom,
  "did not land as staged", false);
/* Round 212: reflink scene —
 * reference-style links through
 * the real renderMarkdown and
 * renderMessage (DEMO mock
 * transcript, labelled; nothing
 * persists): full, collapsed and
 * shortcut forms link like inline
 * links, labels match
 * case-insensitively, the quoted
 * title lands on the link, and
 * undefined, unreferenced,
 * duplicate, invalid-scheme,
 * coded and image forms and the
 * own prompt stay literal, raw
 * HTML stays escaped, and the
 * stored text Copy reads is
 * unchanged, beside a staged
 * turn, queue and permission
 * prompt (asserted in-scene,
 * computed link colour/wrapping
 * read back against an inline
 * link). */
dom = dumpDom("?scene=reflink");
check("reflink scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("literal before stated", dom,
  "definitions rendered literally");
check("forms stated", dom,
  "Full, collapsed and shortcut forms");
check("case stated", dom, "case-insensitively");
check("title stated", dom,
  "quoted title");
check("undefined stated", dom, "undefined");
check("unreferenced stated", dom, "unreferenced");
check("duplicate stated", dom, "duplicate");
check("invalid scheme stated", dom, "invalid-scheme");
check("coded stated", dom, "coded");
check("image stated", dom, "image forms");
check("own prompt stated", dom,
  "own prompt above");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("http only stated", dom,
  "http(s) destinations");
check("single-line stated", dom,
  "single-line definitions");
check("images not parsed stated", dom,
  "images ");
check("display only stated", dom, "Display only");
check("streaming stated", dom, "streaming");
check("guide link rendered", dom,
  '<a href="https://example.com/guide" ' +
  'title="Migration guide (DEMO)"');
check("guide text rendered", dom,
  "the migration guide</a>");
check("spec link rendered", dom,
  '<a href="https://example.com/spec"');
check("changelog link rendered", dom,
  '<a href="https://example.com/changelog"');
check("inline link rendered", dom,
  '<a href="https://example.com/inline"');
check("own prompt literal rendered", dom,
  "[docs]: https://example.com/docs");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the reference", dom,
  "[docs] reference links render now</textarea>");
check("reflink rendering did not fail", dom,
  "did not land as staged", false);
/* Round 213: linkdest scene —
 * inline link destinations
 * through the real
 * renderMarkdown and
 * renderMessage (DEMO mock
 * transcript, labelled; nothing
 * persists): quoted titles,
 * angle-bracket destinations,
 * padding and balanced
 * parentheses link like a bare
 * inline link, the title lands
 * on the link, and
 * invalid-scheme, relative,
 * coded and image forms and the
 * own prompt stay literal or
 * unrendered, raw HTML stays
 * escaped in the title, a label
 * inside a title does not
 * consume its definition, and
 * the stored text Copy reads is
 * unchanged, beside a staged
 * turn, queue and permission
 * prompt (asserted in-scene,
 * computed link colour/wrapping
 * read back against a bare
 * inline link). */
dom = dumpDom("?scene=linkdest");
check("linkdest scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("literal before stated", dom,
  "rendered literally before");
check("truncated before stated", dom,
  "truncated at the first closing");
check("forms stated", dom,
  "titled, angle-bracket");
check("balanced stated", dom,
  "balanced-parenthesis");
check("title stated", dom,
  "quoted title landed");
check("invalid scheme stated", dom, "invalid-scheme");
check("relative stated", dom, "relative");
check("coded stated", dom, "coded");
check("image stated", dom, "image forms");
check("own prompt stated", dom,
  "own prompt above");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("http only stated", dom,
  "http(s) destinations");
check("one level stated", dom,
  "one level of balanced");
check("images not fetched stated", dom,
  "images not rendered");
check("display only stated", dom, "Display only");
check("streaming stated", dom, "streaming");
check("guide link rendered", dom,
  '<a href="https://example.com/guide" ' +
  'title="Migration guide (DEMO)"');
check("guide text rendered", dom,
  "the migration guide</a>");
check("spec link rendered", dom,
  '<a href="https://example.com/spec"');
check("wiki link rendered whole", dom,
  '<a href="https://en.wikipedia.org/wiki/' +
  'Parser_(computer_science)"');
check("plain link rendered", dom,
  '<a href="https://example.com/plain"');
check("own prompt literal rendered", dom,
  "[the docs](https://example.com/docs");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the titled link", dom,
  "titled links render now</textarea>");
check("linkdest rendering did not fail", dom,
  "did not land as staged", false);
/* Round 214: codespan scene —
 * multi-backtick code spans
 * through the real
 * renderMarkdown and
 * renderMessage (DEMO mock
 * transcript, labelled; nothing
 * persists): a run closes at
 * the next exact-length run,
 * an escaped single backtick
 * and an unclosed run stay
 * literal, a label inside a
 * span does not consume its
 * definition, and the own
 * prompt stays literal, beside
 * a staged turn, queue and
 * permission prompt (asserted
 * in-scene, computed code
 * font/background read back
 * against a plain span). */
dom = dumpDom("?scene=codespan");
check("codespan scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("stray backticks before stated", dom,
  "broke into stray");
check("wrong spans before stated", dom,
  "two wrong spans before");
check("exact-length close stated", dom,
  "exact-length run");
check("inner runs content stated", dom,
  "runs inside stay content");
check("escaped backtick stated", dom,
  "escaped");
check("escaped literal stated", dom,
  "single backtick stayed literal");
check("unclosed stated", dom,
  "unclosed run stayed literal");
check("shorter pair stated", dom,
  "shorter pair inside it still coded");
check("label definition stated", dom,
  "did not");
check("consume definition stated", dom,
  "consume its definition");
check("own prompt stated", dom,
  "own prompt above");
check("own backticks literal stated", dom,
  "kept its");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("no cross lines stated", dom,
  "does not cross");
check("fenced block stated", dom,
  "fenced block");
check("display only stated", dom, "Display only");
check("streaming stated", dom, "streaming");
check("double span rendered", dom,
  "<code>a `b` c</code>");
check("plain span rendered", dom,
  "<code>plain</code>");
check("lone backtick rendered", dom,
  "<code>`</code>");
check("own prompt literal rendered", dom,
  "``a `b` c`` my own prompt");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the span", dom,
  "code spans render now</textarea>");
check("codespan rendering did not fail", dom,
  "did not land as staged", false);
/* Round 215: codefence scene —
 * longer and tilde code fences
 * through the real
 * renderMarkdown and
 * renderMessage (DEMO mock
 * transcript, labelled; nothing
 * persists): a four-backtick
 * fence closed at the inner
 * triple fence before, a tilde,
 * indented or
 * attribute-carrying fence never
 * opened; here a fence closes
 * only at a same-character run
 * at least as long, a closing
 * line carrying a language
 * stays content, a definition
 * inside a longer fence does
 * not count, and the own prompt
 * stays literal, beside a
 * staged turn, queue and
 * permission prompt (asserted
 * in-scene, computed code
 * font/background read back
 * between the two blocks). */
dom = dumpDom("?scene=codefence");
check("codefence scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("inner fence before stated", dom,
  "closed at the inner");
check("spilled prose before stated", dom,
  "spilled the rest");
check("tilde before stated", dom,
  "a tilde fence never opened");
check("never opened stated", dom, "never opened");
check("same-character close stated", dom,
  "same-character run");
check("at least as long stated", dom,
  "at least as long");
check("closing language stated", dom,
  "carrying a language stayed content");
check("inner block stated", dom,
  "const total = items.length;");
check("definition stated", dom,
  "definition inside a");
check("did not count stated", dom, "did not count");
check("own prompt stated", dom, "own prompt above");
check("own fence literal stated", dom, "kept its");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("four spaces stated", dom,
  "four or more leading");
check("quote fence stated", dom,
  "quote or list item is not parsed");
check("display only stated", dom, "Display only");
check("streaming stated", dom, "streaming");
check("inner fence rendered as code", dom,
  "```js\nconst total = items.length;\n```");
check("md label rendered", dom, "<span>md</span>");
check("tilde block rendered", dom,
  "plain &lt;text&gt; &amp; symbols");
check("own prompt literal rendered", dom,
  "````md my own prompt");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the fence", dom,
  "longer fences render now</textarea>");
check("codefence rendering did not fail", dom,
  "did not land as staged", false);
/* Round 216: indentcode scene —
 * indented code blocks through
 * the real renderMarkdown and
 * renderMessage (DEMO mock
 * transcript, labelled; nothing
 * persists): a four-space block
 * rendered as a paragraph with
 * its spaces collapsed before;
 * here a block after a blank
 * line renders in the same code
 * surface as a fence, extra
 * indent and interior blank
 * lines kept, a tab opens one,
 * a definition inside it does
 * not count, an indented line
 * under a paragraph stays
 * paragraph text, and the own
 * prompt stays literal, beside
 * a staged turn, queue and
 * permission prompt (asserted
 * in-scene, computed code
 * font/background read back
 * between the indented and
 * fenced blocks). */
dom = dumpDom("?scene=indentcode");
check("indentcode scene is DEMO-labelled", dom, "DEMO");
check("mock transcript stated", dom, "mock");
check("nothing persists stated", dom,
  "nothing persists");
check("paragraph before stated", dom,
  "rendered as a");
check("spaces collapsed stated", dom,
  "spaces collapsed");
check("blank line stated", dom,
  "after a blank line");
check("renders as code stated", dom,
  "renders as code");
check("extra indent stated", dom, "extra indent");
check("interior blank stated", dom,
  "interior blank lines kept");
check("tab stated", dom, "a tab");
check("definition stated", dom,
  "definition");
check("did not count stated", dom, "did not count");
check("own prompt stated", dom, "own prompt above");
check("own indent literal stated", dom,
  "kept its");
check("stored text stated", dom, "stored");
check("source unchanged stated", dom,
  "source unchanged");
check("permission stated", dom,
  "permission prompt changed");
check("answered nothing stated", dom,
  "answered nothing");
check("blank required stated", dom,
  "blank line before");
check("under paragraph stated", dom,
  "under a paragraph stays paragraph");
check("list quote stated", dom,
  "list item");
check("display only stated", dom, "Display only");
check("streaming stated", dom, "streaming");
check("indented block rendered as code", dom,
  "const total = items.length;\n" +
  "  return total;\n\n" +
  "// the blank line above stays inside");
check("code label rendered", dom, "<span>code</span>");
check("fenced block rendered", dom,
  "<span>js</span>");
check("own prompt literal rendered", dom,
  "my own prompt stays");
check("queued prompt rendered", dom,
  "Mock queued prompt (DEMO)");
check("composer holds the indent", dom,
  "indented code renders now</textarea>");
check("indentcode rendering did not fail", dom,
  "did not land as staged", false);
/* Round 218 question tool: DEMO scene stages the modal
 * (labelled DEMO in the question text); options, custom
 * answer fields and dismiss/submit render; the composer
 * is locked behind it. */
dom = dumpDom("?scene=question");
check("question scene is DEMO-labelled", dom, "DEMO");
check("question modal visible", dom, 'id="question-modal" hidden', false);
check("question title", dom, "The agent has a question");
check("question header rendered", dom, "API shape");
check("question text rendered", dom, "breaking change, or a compatibility layer?");
check("single-choice options are radios", dom, 'type="radio" name="question-0"');
check("multiple options are checkboxes", dom, 'type="checkbox" name="question-1"');
check("option descriptions rendered", dom, "Cleaner API, callers must update");
check("custom answer field rendered", dom, 'id="question-custom-0"');
/* Round 352: the staged second question sets
 * custom:false, so no custom field renders for it. */
check("custom:false hides its custom field", dom, 'id="question-custom-1"', false);
check("custom:false DEMO stated", dom, "custom answers off for this one");
check("custom answer placeholder", dom, "Or type your own answer");
check("submit rendered", dom, "Submit answers");
check("dismiss rendered", dom, "Dismiss");
check("dismissal honesty stated", dom, "dismissing cancels the question");
check("agent paused badge", dom, "agent paused");
/* Round 219 custom-agent picker: DEMO scene stages the
 * reviewer agent (labelled DEMO); the picker offers it,
 * subagent/disabled agents stay out, the model picker
 * switched visibly to the agent's listed model. */
dom = dumpDom("?scene=agent");
check("agent scene is DEMO-labelled", dom, "DEMO");
check("agent picker present", dom, 'id="agent-select"');
check("reviewer agent offered", dom, 'value="reviewer"');
check("docs-writer agent offered", dom, 'value="docs-writer"');
/* Round 298: docs-writer is explainer.md's
 * frontmatter `name:` ID — picker shows the ID,
 * its title shows the real file, labelled DEMO. */
check("name override description labelled DEMO", dom,
  "name: docs-writer in explainer.md (DEMO)");
check("name override source path is the real file", dom,
  "~/.config/opencode/agents/explainer.md (DEMO)");
/* Round 300: the nested agents/team/reviewer.md
 * loads as slash ID team/reviewer — picker offers
 * it, title shows the nested source path, DEMO. */
check("nested agent offered", dom, 'value="team/reviewer"');
check("nested agent description labelled DEMO", dom,
  "nested agents/team/reviewer.md (DEMO)");
check("nested agent source path is the nested file", dom,
  "~/projects/parser/.opencode/agents/team/reviewer.md (DEMO)");
/* Round 301: the ancestor repo-helper (git root's
 * .opencode/agents, above the parser project root)
 * is offered, title shows the ancestor path, DEMO. */
check("ancestor agent offered", dom, 'value="repo-helper"');
check("ancestor agent description labelled DEMO", dom,
  "ancestor .opencode/agents at the git root (DEMO)");
check("ancestor agent source path is the ancestor file", dom,
  "~/projects/.opencode/agents/repo-helper.md (DEMO)");
check("subagent agent not offered", dom, 'value="scout"', false);
check("disabled agent not offered", dom, 'value="off"', false);
check("agent toast names the agent", dom, "Agent: reviewer");
check("agent toast states DEMO", dom, "mock agent, nothing runs");
check("agent toast states model switch", dom, "Model picker switched");
check("agent description labelled DEMO", dom, "missing tests (DEMO)");
check("composer holds the staged prompt", dom,
  "Review src/main.rs and flag missing tests");
/* Round 221: the DEMO reviewer is a project JSON
 * agent with a colour — dot rendered, source named
 * in the toast, global docs-writer offered. */
check("agent colour dot rendered", dom, 'id="agent-color-dot"');
check("agent colour dot painted", dom, "background: rgb(232, 179, 75)");
check("json agent source in toast", dom, "project (opencode.json)");
check("agent colour title", dom, "reviewer colour: #e8b34b");
/* Round 220 @agent mention: DEMO scene stages a sent
 * @scout message with outcome chips (simulated,
 * labelled) and the @ menu open over agents + files. */
dom = dumpDom("?scene=agent-mention");
check("agent-mention scene is DEMO-labelled", dom, "DEMO");
check("mentioned user message rendered", dom,
  "@scout check @src/main.rs for missing tests");
check("agent outcome chip rendered", dom, "subagent report included");
check("agent chip DEMO honesty", dom, "DEMO: simulated subagent");
check("file outcome chip rendered", dom, "src/main.rs");
check("assistant DEMO honesty", dom, "simulated — no prompt ran");
check("mention menu open", dom, 'id="mention-menu"');
check("explore agent in menu", dom, "@explore");
check("agent kind label in menu", dom, "mention-kind");
check("explore description in menu", dom, "Built-in read-only codebase exploration (gated web)");
check("general agent in menu", dom, "@general");
check("general description in menu", dom, "Built-in full-access subagent (gated edit/bash, Build only)");
check("general full-access stated in scene", dom, "@general is the full-access built-in");
check("explore built-in named in scene", dom, "@explore is the other built-in");
check("gated web stated in scene", dom, "permission-gated web");
check("primary agent not in mention menu", dom, "@reviewer", false);
check("disabled agent not in mention menu", dom, "@off", false);
check("mention agent colour dot", dom, "agent-color-dot");
/* Round 222: formatters in Settings → Project
 * context (DEMO state: enabled by user config,
 * biome disabled by the project, custom entry;
 * summaries only, nothing formats in DEMO). */
dom = dumpDom("?scene=formatters");
check("formatters scene is DEMO-labelled", dom, "DEMO");
check("formatter summary row", dom, "formatters: enabled");
check("formatter enabled-by stated", dom, "enabled by user");
check("custom formatter listed", dom, "formatter: deno-markdown");
check("disabled formatter listed", dom, "formatter: biome (disabled)");
check("configured built-in listed", dom, "formatter: prettier");
check("htmlbeautifier built-in listed", dom, "formatter: htmlbeautifier");
check("htmlbeautifier stdin/stdout stated", dom, "stdin/stdout");
check("environment keys named only", dom, "environment keys: DENO_DIR");
check("project tighten warning shown", dom, "can only disable (DEMO)");
check("custom formatter object order listed", dom, "formatter: zeta-notes");
check("custom formatter object order stated", dom,
  "custom formatters match in config-object order");
check("air formatter listed", dom, "formatter: air");
check("air self-identification stated", dom,
  "air runs only when `air --help` identifies it as the R formatter");
check("count line states formatters on", dom, "formatters on");
/* Round 223: MCP resources/prompts on the connected
 * DEMO card (capability flags, simulated). */
dom = dumpDom("?scene=mcp-resources");
check("mcp-resources scene is DEMO-labelled", dom, "DEMO");
check("connected DEMO server shown", dom, "Filesystem");
check("catalog tools named on card", dom, "Resources + prompts are also available to the agent as catalog tools");
check("catalog DEMO honesty", dom, "(DEMO, simulated)");
check("tools still listed on card", dom, "3 tools (read_file, write_file, list_directory)");
check("nothing connected claim", dom, "nothing is connected");
/* Round 224: small model in Settings → Project
 * context (DEMO state: configured from user
 * config, project attempt ignored; nothing is
 * contacted in DEMO). */
dom = dumpDom("?scene=small-model");
check("small-model scene is DEMO-labelled", dom, "DEMO");
check("small model row configured", dom, "small model: inferway/qwen/qwen4-35b-a3b-uncensored");
check("small model uses stated", dom, "Session titles, compaction summaries and explicit");
check("small model source stated", dom, "from user");
check("project cannot set small model", dom, "project config cannot set it");
check("project small-model warning shown", dom, "small_model in project config is ignored (DEMO)");
check("count line states small model on", dom, "small model on");
check("title agent job stated", dom, "title agent: inferway/qwen/title-model (from user) governs the title job ahead of small_model");
check("compaction agent job stated", dom, "compaction agent: inferway/qwen/compaction-model (from global (opencode)) governs the compaction job ahead of small_model");
check("summary agent job stated", dom, "summary agent: inferway/qwen/summary-model (from user) governs the summary job ahead of small_model");
/* Round 270: /summarize DEMO scene — simulated
 * summary rendered, labelled, model named. */
dom = dumpDom("?scene=summarize");
check("summarize scene is DEMO-labelled", dom, "DEMO");
check("summarize head stated", dom, "Session summary (DEMO");
check("summarize simulated stated", dom, "no model contacted");
check("summarize model named", dom, "inferway/qwen/summary-model");
check("summarize body rendered", dom, "Fix the parser trailing-comma check");
/* Round 225: built-in agent overrides — picker
 * Default names the build override, toast states
 * build+plan overrides, @ menu shows the task
 * override (DEMO state, simulated). */
dom = dumpDom("?scene=agent-override");
check("agent-override scene is DEMO-labelled", dom, "DEMO");
check("picker Default names default_agent", dom, "Default (reviewer)");
check("override toast states build", dom, "build override (project (opencode.json))");
check("override toast states plan", dom, "plan override (user)");
check("task override in mention menu", dom, "@task");
check("task override description labelled DEMO", dom, "Global task override: terse read-only reports (DEMO)");
check("explicit Build opt-out offered", dom, 'value="build"');
check("plan override not a picker entry", dom, ">plan</option>", false);
/* Round 226: merged trusted OpenCode config in
 * Settings -> Project context (DEMO state: global
 * provider/MCP/default, header names only, project
 * attempt ignored; nothing is read or contacted). */
/* Round 230: per-agent variant/options — picker
 * toast names the DEMO reviewer's variant high and
 * allowlisted option names (simulated). */
dom = dumpDom("?scene=agent-variant");
check("agent-variant scene is DEMO-labelled", dom, "DEMO");
check("variant toast names variant", dom, "variant high");
check("variant toast names options", dom,
  "options top_k, reasoning_effort, verbosity");
check("variant toast states next turn", dom, "apply from the next turn");
dom = dumpDom("?scene=merged-config");
check("merged-config scene is DEMO-labelled", dom, "DEMO");
check("merged row names default model", dom,
  "merged config: inferway/qwen/qwen4-35b-a3b-uncensored");
check("merged default source stated", dom,
  "default from global (opencode)");
check("trusted provider stated", dom,
  "trusted providers: acme (global (opencode)");
check("header names only stated", dom, "headers X-Team, X-Token");
check("merged variants named", dom,
  "variants acme-1#fast, acme-1#deep body metadata; headers X-Team; cache ttl 24h; encoding none; serviceTier fast");
check("merged disabled models named", dom, "disabled models acme-old");
check("merged env fallback chain named", dom,
  "key env ACME_API_KEY \u2192 ACME_FALLBACK_KEY (first set wins)");
/* Round 309: DEMO provider timeouts named in
 * Settings (ms + off), labelled, persist nothing. */
check("merged provider timeouts named", dom,
  "timeouts timeout 600000ms, headerTimeout off, chunkTimeout 60000ms");
check("provider timeouts apply stated", dom,
  "provider timeouts (options/settings timeout, headerTimeout, chunkTimeout; ms or false) apply provider-wide");
/* Round 310: DEMO setCacheKey named in Settings,
 * labelled, persists nothing; key value absent. */
check("merged provider setCacheKey named", dom,
  "setCacheKey on");
check("setCacheKey semantics stated", dom,
  "setCacheKey true sends a stable prompt_cache_key (false/absent send none; never sent to Experiential Labs)");
/* Round 311: DEMO body field names in Settings,
 * labelled, persist nothing; values absent. */
check("merged provider body named", dom,
  "body metadata, provider");
check("provider body semantics stated", dom,
  "provider body fields merge into chat/stream requests under the turn's own fields (reserved keys refused, values not shown, never sent to Experiential Labs)");
/* Round 312: DEMO per-model labels in Settings,
 * labelled, persist nothing; values absent. */
check("merged model body/headers named", dom,
  "model body/headers acme-1 body metadata; headers X-Team");
check("model body/headers semantics stated", dom,
  "body/headers apply after provider values on chat/stream (nested body objects deep-merge");
/* Round 313: DEMO per-variant labels in Settings,
 * labelled, persist nothing; values absent. */
check("merged variant body/headers named", dom,
  "variant body/headers acme-1#deep body metadata; headers X-Team; cache ttl 24h; encoding none; serviceTier fast");
check("variant body/headers semantics stated", dom,
  "variants[].body/headers apply after model values when that variant is selected");
/* Round 314: DEMO alias label in Settings,
 * labelled, persists nothing. */
check("merged model ids named", dom,
  "model ids acme-1 -&gt; wire-acme-1");
check("modelID semantics stated", dom,
  "models.&lt;id&gt;.modelID alias is the selectable reference and its value is sent as the wire model exactly once");
/* Round 315: DEMO metadata label in Settings,
 * labelled, persists nothing. */
check("merged model metadata named", dom,
  "model metadata acme-1 (Acme One); family acme; type chat; releaseDate 2026-01-15; context 200000, input 180000, output 32000; cost in $2/M, out $10/M, cache-read $0.2/M, cache-write $2.5/M, over 180000 in $4/M, out $20/M, cache-read $0.4/M; tools yes, temperature no, input text+image, output text; compatibility reasoningField thinking_text; cache ttl 30m; reasoningEffort high; textVerbosity low; serviceTier priority; parallelToolCalls false; temperature 0.2; topP 0.95; frequencyPenalty 0.6; presencePenalty -0.2; topK 20; minP 0.1; seed 42; maxTokens 4096; stopSequences 2; responseFormat json_schema; toolChoice tool; encoding zstd; compaction summary; cache warming disabled");
/* Round 317: DEMO provider compatibility label
 * in Settings, labelled, persists nothing. */
check("merged compatibility named", dom,
  "compatibility reasoningField provider_thinking, requireReasoning true, maxTokensField max_completion_tokens, cacheFormat anthropic");
check("compatibility semantics stated", dom,
  "provider/model compatibility reasoningField read + restored, requireReasoning, maxTokensField sent, requireFinishReason, requireAssistantAfterTool, supportsPromptCacheKey, streamUsage and cacheFormat markers applied");
/* Round 319: DEMO cache ttl labels in Settings,
 * labelled, persist nothing. */
check("merged cache ttl named", dom, "cache ttl 1h");
check("cache ttl semantics stated", dom,
  "settings.cache.ttl (provider/model/variant) sent as prompt_cache_retention for 24h or prompt_cache_options.ttl otherwise");
/* Round 320: DEMO reasoning effort labels in
 * Settings, labelled, persist nothing. */
check("merged reasoning effort named", dom, "reasoningEffort medium");
check("reasoning effort semantics stated", dom,
  "provider/model settings.reasoningEffort (or v1 options.reasoningEffort) default sent as reasoning_effort when the turn set none");
/* Round 322: v1 model options spelling named
 * in the same DEMO semantics line. */
check("model options reasoning semantics stated", dom,
  "(or v1 options.reasoningEffort) default sent as reasoning_effort");
/* Round 321: DEMO text verbosity labels in
 * Settings, labelled, persist nothing. */
check("merged text verbosity named", dom, "textVerbosity high");
check("text verbosity semantics stated", dom,
  "provider/model settings.textVerbosity (or v1 options.textVerbosity) default sent as verbosity when the turn set none");
/* Round 329: DEMO service tier labels in
 * Settings, labelled, persist nothing. */
check("merged service tier named", dom, "serviceTier flex");
check("service tier semantics stated", dom,
  "provider/model/variant settings.serviceTier (or v1 options.serviceTier) sent as service_tier, most-specific-wins (configured body.service_tier wins; a tier can change turn cost, so trusted config only, never a project checkout or an agent option; never Experiential Labs)");
/* Round 330: DEMO parallel tool calls labels
 * in Settings, labelled, persist nothing. */
check("merged parallel tool calls named", dom, "parallelToolCalls true");
check("parallel tool calls semantics stated", dom,
  "provider/model settings.parallelToolCalls (or v1 options.parallelToolCalls) default sent as parallel_tool_calls only with tools when the turn set none (turn/agent/variant/flag/config win; model wins over provider; unset sends nothing; trusted config only, never a project checkout; never Experiential Labs)");
/* Round 331: DEMO temperature labels in
 * Settings, labelled, persist nothing. */
check("merged temperature named", dom, "temperature 0.7");
check("temperature semantics stated", dom,
  "provider/model settings.temperature (or v1 options.temperature) default sent as temperature when the turn set none (turn/agent/variant/flag/config/body win; model wins over provider; unset sends nothing; capabilities.temperature false withholds it; trusted config only, never a project checkout; never Experiential Labs)");
/* Round 332: DEMO topP labels in
 * Settings, labelled, persist nothing. */
check("merged topP named", dom, "topP 0.9");
check("topP semantics stated", dom,
  "provider/model settings.topP (or v1 options.topP) default sent as top_p when the turn set none (turn/agent/variant/flag/config/body win; model wins over provider; unset sends nothing; trusted config only, never a project checkout; never Experiential Labs)");
/* Round 333: DEMO penalty labels in
 * Settings, labelled, persist nothing. */
/* Round 334: DEMO topK/minP labels in
 * Settings, labelled, persist nothing. */
check("merged topK named", dom, "topK 40");
check("merged minP named", dom, "minP 0.05");
check("topK/minP semantics stated", dom,
  "provider/model settings.topK / settings.minP (or v1 options.topK / options.minP) defaults sent as top_k / min_p when the turn set none (turn/agent/variant/flag/config/body win; model wins over provider; unset sends nothing; trusted config only, never a project checkout; never Experiential Labs)");
/* Round 335: DEMO seed labels in the
 * merged row + semantics. */
check("merged seed named", dom, "seed 7");
check("seed semantics stated", dom,
  "provider/model settings.seed (or v1 options.seed) default sent as seed when the turn set none (turn/agent/variant/flag/config/body win; model wins over provider; unset sends nothing; trusted config only, never a project checkout; never Experiential Labs)");
/* Round 336: DEMO maxTokens labels in the
 * merged row + semantics. */
check("merged maxTokens named", dom, "maxTokens 8192");
check("maxTokens semantics stated", dom,
  "provider/model settings.maxTokens (or v1 options.maxTokens) default sent as max_tokens when the turn set none (turn/agent/variant/flag/config/body win; model wins over provider; a declared output limit still caps it; unset sends nothing; trusted config only, never a project checkout; never Experiential Labs)");
/* Round 337: DEMO stopSequences count
 * labels in the merged row + semantics;
 * values never shown. */
check("merged stopSequences named", dom, "stopSequences 3");
check("stopSequences semantics stated", dom,
  "provider/model settings.stopSequences (or v1 options.stopSequences) default sent as stop when the turn set none (turn/agent/variant/flag/config/body win; model wins over provider; count only listed, values never shown; unset sends nothing; trusted config only, never a project checkout; never Experiential Labs)");
/* Round 338: DEMO responseFormat /
 * toolChoice labels in the merged row
 * + semantics. */
check("merged responseFormat named", dom, "responseFormat text");
check("merged toolChoice named", dom, "toolChoice none");
check("responseFormat/toolChoice semantics stated", dom,
  "provider/model settings.responseFormat / settings.toolChoice (or v1 options.responseFormat / options.toolChoice) defaults sent as response_format / tool_choice when the turn set none (turn/agent/variant/flag/config/body win; model wins over provider; tool choice only beside tools, response format never on title/summary prose; json_schema schema never shown; specific-tool toolChoice forces that tool on the opening call only when it is offered, name never shown, auto returns after tool results; unset sends nothing / keeps auto; trusted config only, never a project checkout; never Experiential Labs)");
/* Round 340: DEMO model specific-tool
 * label in Settings, name absent. */
check("merged specific toolChoice label named", dom, "toolChoice tool;");
/* Round 341: expanded model selector object
 * semantics in Settings, DEMO-labelled. */
check("model selector object semantics stated", dom,
  "root model/small_model and JSON agent/command model accept the expanded selector object {providerID, model, variant} beside the string form (agent/command variant applies like model#variant; the root retains only provider + model, variant named not applied; trusted layers only for the root)");
/* Round 342/343: DEMO websearch provider in
 * Settings + semantics; DEMO searches
 * nothing, key never shown. */
check("merged websearch named", dom,
  "websearch: provider exa (from global (opencode))");
check("websearch key honesty stated", dom,
  "key from your environment only, never stored or shown; project config may only disable websearch");
check("websearch semantics stated", dom,
  "websearch merges from trusted layers (false removes web_search, provider exa/tavily/firecrawl/parallel/tinyfish/perplexity/random selects the search backend with keys from your environment only; project config may only disable; claude-agent and plugin search providers warn as not applied)");
check("merged frequency penalty named", dom, "frequencyPenalty 0.4");
check("merged presence penalty named", dom, "presencePenalty 0.3");
check("penalties semantics stated", dom,
  "provider/model settings.frequencyPenalty / settings.presencePenalty (or v1 options.frequencyPenalty / options.presencePenalty) defaults sent as frequency_penalty / presence_penalty when the turn set none (turn/agent/variant/flag/config/body win; model wins over provider; unset sends nothing; trusted config only, never a project checkout; never Experiential Labs)");
/* Round 323: DEMO encoding labels in Settings,
 * labelled, persist nothing. */
check("merged encoding named", dom, "encoding gzip");
check("encoding semantics stated", dom,
  "provider/model/variant settings.encoding none/gzip/zstd most-specific-wins (gzip compresses the request body; zstd sends a valid stored frame, not shrunk in this build; never Experiential Labs)");
/* Round 324: DEMO transport labels in
 * Settings, labelled, persist nothing. */
check("merged transport named", dom, "transport http");
check("transport semantics stated", dom,
  "provider settings.transport http applies exactly, websocket warns and falls back to HTTP (no WebSocket channel here; never Experiential Labs)");
/* Round 325: DEMO compaction labels in
 * Settings (native names its local-summary
 * fallback; DEMO persists nothing). */
check("merged compaction named", dom,
  "compaction native (falls back to summary)");
check("compaction semantics stated", dom,
  "provider/model settings.compaction type summary applies exactly (local summary), native warns and falls back to the local summary (no provider compaction endpoint here, none contacted; model wins over provider; never Experiential Labs)");
/* Round 326: DEMO warming labels in Settings
 * (enabled names the parked billed request;
 * DEMO persists nothing, sends nothing). */
check("merged warming named", dom,
  "cache warming enabled (not applied \u2014 no warming requests sent), interval 4m, duration 30m");
check("warming semantics stated", dom,
  "warming / provider/model settings.cache.warming false applies exactly, enabled warns and is not applied (billed warming requests parked, none sent; model wins over provider over top-level, project may only disable; never Experiential Labs)");
/* Round 327: DEMO family/type/releaseDate in
 * Settings; the non-chat model is labelled not
 * offered, DEMO persists nothing. */
check("merged non-chat model named", dom,
  "acme-embed family acme; type embedding (not offered for chat)");
check("model type semantics stated", dom,
  "type/releaseDate listed (only chat models offered for sessions; a declared non-chat type leaves selection and a chat request naming it refuses pre-send, nothing contacted; never Experiential Labs)");
/* Round 328: DEMO picker groups the two acme
 * family members under one optgroup even though
 * a placeholder sits between them in the mock
 * list; DEMO persists nothing. */
check("family picker group named", dom, "Acme (DEMO) \u2014 acme");
check("model family grouping semantics stated", dom,
  "model family groups related models in the picker and listing");
check("top-level warming named", dom,
  "warming: enabled (not applied \u2014 no warming requests sent), interval 4m, duration 30m");
check("model metadata semantics stated", dom,
  "name/limit/cost/capabilities metadata applies to the picker, compaction window and pricing");
check("cost tier semantics stated", dom,
  "incl. cost.tiers/context_over_200k bands above a prompt size (cost.multipliers not applied;");
check("merged V2 provider shape stated", dom,
  "native V2 provider entries (package, settings.baseURL/apiKey");
check("trusted MCP stated", dom,
  "trusted MCP: docs (global (opencode)");
check("project cannot add stated", dom,
  "project config cannot add them");
check("project merged warning shown", dom,
  "provider/mcp/model in project config are ignored (DEMO)");
check("count line states merged config on", dom, "merged config on");
/* Round 302: ancestor merged-config layers in
 * Settings — permission/instructions/skills
 * sources named by distance, tighten-only,
 * trusted-only ancestor key warning DEMO. */
check("ancestor permission layer stated", dom,
  "ancestor project (../../opencode.json) (1 rule(s) for edit; tighten only)");
check("ancestor instructions layer stated", dom,
  "ancestor project (../../opencode.json) [REPO.md]");
check("ancestor skills layer stated", dom,
  "ancestor project (../../opencode.json) [./repo-skills]");
check("ancestor shell warning shown", dom,
  "ancestor project (../../opencode.json): shell in project config is ignored (DEMO)");
/* Round 303: ancestor import is an explicit CLI
 * opt-in, staged in DEMO warnings, persists
 * nothing. */
check("ancestor import opt-in stated", dom,
  "boc import --ancestors is the explicit opt-in to import the ancestor chain (DEMO)");
/* Round 304: variant stop persistence staged in
 * DEMO warnings, names only, persists nothing. */
check("variant stop persistence stated", dom,
  "declared variant stop sequences persist in config.json on re-save; listings show names only (DEMO)");
check("acme picker entry listed", dom, "Acme (DEMO)");
/* Round 299: custom-provider DEMO stages an env
 * fallback chain; Settings shows names only,
 * labelled, persists nothing. */
dom = dumpDom("?scene=custom-provider");
check("custom-provider scene is DEMO-labelled", dom, "DEMO");
check("custom env fallback chain named", dom,
  "Key env: ACME_API_KEY \u2192 ACME_FALLBACK_KEY (first set wins).");
check("custom env chain persists nothing stated", dom,
  "nothing is saved or connected");
check("custom provider timeouts named", dom,
  "Timeouts: timeout 600000ms, chunkTimeout 60000ms.");
check("custom provider setCacheKey named", dom,
  "setCacheKey on.");
check("custom provider body named", dom,
  "Body: metadata, provider.");
check("custom model body/headers named", dom,
  "Model body/headers: my-model-7b body metadata; headers X-Team.");
check("custom variant body/headers named", dom,
  "Variant body/headers: my-model-7b#deep body metadata; headers X-Team; cache ttl 24h; encoding none; serviceTier fast.");
check("custom model ids named", dom,
  "Model ids: my-model-7b -&gt; wire-model-7b (alias sent as wire id).");
check("custom model metadata named", dom,
  "Model metadata: my-model-7b (My Model 7B); family my-model; type chat; releaseDate 2026-01; context 128000, output 8192; cost in $0/M, out $0/M; tools no, input text, output text; compatibility reasoningField thinking_text; cache ttl 30m; reasoningEffort high; textVerbosity low; serviceTier priority; parallelToolCalls false; temperature 0.2; topP 0.95; frequencyPenalty 0.6; presencePenalty -0.2; topK 20; minP 0.1; seed 42; maxTokens 4096; stopSequences 2; responseFormat json_schema; toolChoice tool; encoding zstd; compaction summary; cache warming disabled | my-embed-7b family my-model; type embedding (not offered for chat).");
check("custom compatibility named", dom,
  "Compatibility: reasoningField provider_thinking, requireReasoning true, maxTokensField max_completion_tokens, cacheFormat anthropic.");
check("custom cache ttl named", dom, "Cache ttl: 1h.");
check("custom reasoning effort named", dom, "Reasoning effort: medium.");
check("custom text verbosity named", dom, "Text verbosity: high.");
check("custom service tier named", dom, "Service tier: flex.");
check("custom parallel tool calls named", dom, "Parallel tool calls: true.");
check("custom temperature named", dom, "Temperature: 0.7.");
check("custom topP named", dom, "TopP: 0.9.");
check("custom frequency penalty named", dom, "Frequency penalty: 0.4.");
check("custom presence penalty named", dom, "Presence penalty: 0.3.");
check("custom topK named", dom, "TopK: 40.");
check("custom minP named", dom, "MinP: 0.05.");
check("custom seed named", dom, "Seed: 7.");
check("custom maxTokens named", dom, "MaxTokens: 8192.");
check("custom stopSequences named", dom, "StopSequences: 3 (values not shown).");
check("custom responseFormat named", dom, "ResponseFormat: text.");
check("custom toolChoice named", dom, "ToolChoice: none.");
check("custom encoding named", dom, "Encoding: gzip.");
check("custom transport named", dom, "Transport: http.");
check("custom compaction named", dom,
  "Compaction: native (falls back to summary).");
check("custom non-chat model named", dom,
  "my-embed-7b family my-model; type embedding (not offered for chat)");
check("custom warming named", dom,
  "Cache warming: enabled (not applied \u2014 no warming requests sent), interval 4m, duration 30m.");
/* Round 227: disabled/enabled providers + MCP
 * timeout/headers in Settings -> Project context
 * (DEMO state: disabled legacy-provider, no
 * allowlist, docs MCP header names + timeout;
 * nothing is read or contacted). */
dom = dumpDom("?scene=provider-lists");
check("provider-lists scene is DEMO-labelled", dom, "DEMO");
check("disabled providers stated", dom,
  "disabled providers: legacy-provider");
check("no allowlist stated", dom, "enabled providers: no allowlist");
check("project tighten-only stated", dom, "only disable");
check("MCP header names stated", dom, "headers Authorization, X-Team");
check("MCP timeout stated", dom, "timeout 5000ms");
check("merged row still names default", dom,
  "merged config: inferway/qwen/qwen4-35b-a3b-uncensored");
/* Round 228: config permission layers in Settings
 * -> Project context (DEMO state: global may
 * loosen, project tightens only, tool names and
 * counts only; nothing is gated in a tab). */
dom = dumpDom("?scene=config-permission");
check("config-permission scene is DEMO-labelled", dom, "DEMO");
check("config permission layers stated", dom, "config permission/permissions:");
check("global permission layer stated", dom,
  "global (opencode), permissions (4 rule(s) for bash, web_fetch, doom_loop; may loosen)");
check("doom_loop guard stated", dom,
  "doom_loop gates a third identical tool call (default ask)");
check("doom_loop project limit stated", dom,
  "a project allow cannot switch it off");
check("project permission layer stated", dom,
  "project (opencode.json) (1 rule(s) for edit; tighten only)");
check("deny under yes stated", dom, "deny still refuses under --yes");
check("patterns not shown stated", dom, "patterns are not shown");
check("merged row names default for permission scene", dom,
  "merged config: inferway/qwen/qwen4-35b-a3b-uncensored");
/* Round 229: default_agent — picker Default names
 * the DEMO reviewer (from user), explicit Build
 * opts out, toast states the rule, Settings merged
 * row names it (DEMO state, simulated). */
dom = dumpDom("?scene=agent-default");
check("agent-default scene is DEMO-labelled", dom, "DEMO");
check("picker Default names reviewer", dom, "Default (reviewer)");
check("explicit Build opt-out in picker", dom, 'value="build"');
check("default toast names agent", dom, "default_agent reviewer (from user)");
check("default toast states Plan wins", dom, "Plan mode wins");
check("default toast states opt-out", dom, "Build opts out");
dom = dumpDom("?scene=merged-config");
check("merged row names default_agent", dom, "default_agent: reviewer (from user)");
check("project default tighten stated", dom,
  "suggest a default_agent when no user/global layer");
/* Round 231: JSON-config commands — Settings list
 * shows the staged project (opencode.json) /test
 * with its agent (applied since round 242; DEMO). */
dom = dumpDom("?scene=commands-json");
check("commands-json scene is DEMO-labelled", dom, "DEMO");
check("json command listed", dom, "/test");
check("json command source stated", dom, "project (opencode.json) (DEMO)");
check("json command agent stated", dom, "agent: reviewer");
check("json command model stated", dom, "model: inferway/qwen-x");
check("json command variant stated", dom, "variant: high");
check("command map source hint stated", dom, '\"command\" in opencode.json');
/* Round 242: command agent/subtask — Settings list
 * shows /audit on the reviewer agent with
 * subtask:false (current session) and /deep on
 * scout as a subtask read-only child (DEMO). */
dom = dumpDom("?scene=commands-agent");
check("commands-agent scene is DEMO-labelled", dom, "DEMO");
check("audit command listed", dom, "/audit");
check("audit agent stated", dom, "agent: reviewer");
check("audit subtask false stated", dom, "subtask: false (current session)");
check("deep command listed", dom, "/deep");
check("deep agent stated", dom, "agent: scout");
check("deep subtask child stated", dom, "subtask: read-only child");
/* Round 243: apply_patch tool card — summary names
 * the files, output reports both, DEMO-labelled. */
dom = dumpDom("?scene=apply-patch");
check("apply-patch scene is DEMO-labelled", dom, "DEMO");
check("apply_patch card named", dom, "apply_patch");
check("apply_patch summary names files", dom, "src/greet.rs, tests/greet.rs");
check("apply_patch output stated", dom, "applied patch (2 file(s))");
check("apply_patch honesty stated", dom, "nothing was written");
/* Round 232: configured instructions — the DEMO
 * project-context list shows the configured
 * CONTRIBUTING.md with its layer, and the merged
 * row states the instructions layers, project
 * confinement and that URL entries are not
 * fetched (DEMO, nothing read). */
dom = dumpDom("?scene=merged-config");
check("configured instructions listed", dom, "configured instructions");
check("configured file source stated", dom,
  "from project (opencode.json)");
check("instructions layers stated", dom,
  "instructions: global (opencode) [~/rules/global.md]");
check("project confinement stated", dom,
  "relative project paths only");
check("url entries not fetched stated", dom,
  "URL entries are not fetched");
/* Round 265: configured skills — the DEMO
 * project-context list shows the configured
 * team-review skill, and the merged row states
 * the skills layers, precedence, project
 * confinement and that URL catalogs are not
 * fetched (DEMO, nothing read). */
check("configured skill listed", dom, "skill: team-review");
check("configured skill source stated", dom,
  "configured \u00b7 ~/shared/opencode-skills/teams/team-review/SKILL.md (DEMO)");
/* Round 266: the DEMO configured skill sits in a
 * nested grouping directory (teams/), matching
 * OpenCode discovery. */
check("nested grouping skill path stated", dom,
  "opencode-skills/teams/team-review/SKILL.md");
check("skills layers stated", dom,
  "skills: global (opencode) [~/shared/opencode-skills]");
check("skills project layer stated", dom,
  "project (opencode.json) [./team-skills]");
check("skills precedence stated", dom,
  "explicit entries outrank discovered sources");
check("skills url catalogs not fetched stated", dom,
  "URL catalogs are not fetched");
/* Round 233: compaction settings — the DEMO
 * merged row states auto/prune/buffer/keep
 * (round 263) with
 * sources and that project config cannot set
 * them (DEMO, nothing compacts). */
check("compaction auto stated", dom,
  "compaction: auto true (from global (opencode))");
check("compaction prune stated", dom, "prune true (from user)");
check("compaction buffer stated", dom,
  "buffer 12.5% (from global (opencode))");
check("compaction keep tokens stated", dom,
  "keep.tokens 15000 (from user)");
check("compaction tail turns stated", dom,
  "tail_turns 3 (from global (opencode))");
check("project compaction limit stated", dom,
  "project config cannot set compaction");
/* Round 234: snapshots setting — the DEMO
 * merged row states capture off from user
 * config and that project config cannot set
 * it (DEMO, nothing is captured either way). */
check("snapshots off stated", dom,
  "snapshots: off (from user)");
check("snapshots capture consequence stated", dom,
  "new edits are not captured for undo");
check("project snapshots limit stated", dom,
  "project config cannot set snapshots");
/* Round 235: tool_output limits — the DEMO
 * merged row states the project-lowered
 * max_lines, the user max_bytes, the
 * tighten-only rule and that full output is
 * not saved (DEMO, nothing is truncated). */
check("tool_output max_lines stated", dom,
  "tool_output: max_lines 500 (from project (opencode.json))");
check("tool_output max_bytes stated", dom,
  "max_bytes 102400 (from user)");
check("project tool_output limit stated", dom,
  "project config may only lower tool_output limits");
check("tool_output not saved stated", dom,
  "full output is not saved");
/* Round 236: shell setting — the DEMO merged
 * row states pwsh from user config, what it
 * runs, and that project config cannot set it
 * (DEMO, nothing runs either way). */
check("shell stated", dom, "shell: pwsh (from user)");
check("shell consequence stated", dom,
  "runs the bash tool, !shell and new terminal tabs");
check("project shell limit stated", dom,
  "project config cannot set shell");
/* Round 237: top-level tools entries — the DEMO
 * merged row states bash disabled by user
 * config, search disabled by project config,
 * the removal consequence and that project
 * config may only disable (DEMO, nothing is
 * removed either way). */
check("tools bash stated", dom, "tools: bash=false (from user)");
check("tools search stated", dom,
  "search=false (from project (opencode.json))");
check("tools consequence stated", dom,
  "disabled tools are removed from the turn");
check("project tools limit stated", dom,
  "project config may only disable tools");
/* Round 238: merged-config scene states the
 * DEMO watcher.ignore entries (dist/** from
 * user, *.log from project), the pruning
 * consequence and that project config may add
 * patterns (DEMO, nothing is pruned). */
check("watcher dist stated", dom, "watcher.ignore: dist/** (from user)");
check("watcher log stated", dom,
  "*.log (from project (opencode.json))");
check("watcher consequence stated", dom,
  "prunes search and the @ file list");
check("project watcher limit stated", dom,
  "project config may add watcher patterns");
/* Round 239: merged-config scene states the
 * DEMO update mode (auto from global), the
 * check+notify-only consequence and that
 * project config cannot set update (DEMO,
 * nothing is checked or installed). */
check("update auto stated", dom,
  "update: auto (from global (opencode))");
check("update consequence stated", dom,
  "checks + notifies only, no automatic install");
check("project update limit stated", dom,
  "project config cannot set update");
/* Round 240: merged-config scene states the
 * DEMO policies (provider/tool denies from
 * global, counts only), the broader-overrides
 * rule and that deny hard-refuses (DEMO,
 * nothing is enforced). */
check("policies provider stated", dom,
  "policies: provider.use deny\u00d71");
check("policies tool stated", dom,
  "tool.use deny\u00d71 (from global (opencode))");
check("policies consequence stated", dom,
  "deny hard-refuses, never prompts");
check("project policies limit stated", dom,
  "broader config overrides project allows");
/* Round 260: merged-config scene states the
 * DEMO global MCP timeout defaults
 * (startup/catalog from global, execution from
 * user), the per-server override consequence
 * and that project config cannot set them
 * (DEMO, nothing connects). */
check("mcp timeout startup stated", dom,
  "mcp.timeout: startup 45000ms (from global (opencode))");
check("mcp timeout execution stated", dom,
  "execution 600000ms (from user)");
check("mcp timeout consequence stated", dom,
  "per-server timeout overrides matching fields");
check("project mcp timeout limit stated", dom,
  "project config cannot set MCP timeouts");
/* Round 279: merged-config scene states the
 * DEMO lsp config (rust command configured by
 * user, typescript disabled by project), the
 * presence-only shape and that project config
 * may only disable (DEMO, no server starts). */
check("lsp enabled stated", dom, "lsp: enabled=true (from user)");
check("lsp rust command stated", dom,
  "rust: command configured (from user)");
check("lsp env names stated", dom, "env [RUST_LOG]");
check("lsp typescript disabled stated", dom,
  "typescript: disabled=true (from project (opencode.json))");
check("project lsp limit stated", dom,
  "project config may only disable, never enable or define a command");
/* Round 281/283: DEMO catalog pyright server
 * stated with its extensions, presence-only;
 * catalog gopls disabled by project config. */
check("lsp custom server stated", dom,
  "pyright: command configured (from user)");
check("lsp custom extensions stated", dom, "extensions [.py]");
check("lsp custom not incomplete", dom,
  "incomplete custom server", false);
check("lsp catalog gopls disabled stated", dom,
  "gopls: disabled=true (from project (opencode.json))");
/* Round 308: DEMO catalog csharp (32 of 34
 * built-ins; eslint/razor custom-only) disabled
 * by project config, labelled, no server starts. */
check("lsp catalog csharp disabled stated", dom,
  "csharp: disabled=true (from project (opencode.json))");
/* Round 289: merged-config scene states the
 * DEMO worktree.directory (~/trees from user),
 * the creation consequence and that project
 * config cannot set it (DEMO, nothing is
 * created). */
check("worktree directory stated", dom,
  "worktree.directory: ~/trees (from user)");
check("worktree consequence stated", dom,
  "new worktrees are created under it");
check("project worktree limit stated", dom,
  "project config cannot set worktree.directory");
/* Round 290: merged-config scene states the
 * DEMO subagent_depth (configured 2 from
 * global, effective 1), the nested-not-built
 * cap, the 0 consequence and the project
 * tighten-only rule (DEMO, nothing runs). */
check("subagent depth stated", dom,
  "subagent_depth/experimental.subagent_depth: 2 (from global (opencode), experimental.subagent_depth), effective 1");
check("subagent depth cap stated", dom,
  "nested subagents are not built here");
check("subagent depth zero stated", dom,
  "0 would stop all launches");
check("project subagent depth limit stated", dom,
  "project config may only lower subagent_depth");
/* Round 291: merged-config scene states the
 * DEMO attachment.image limits (max_width 800
 * from user, auto_resize false from project,
 * defaults named), the refuse-not-resize
 * deviation and the project tighten-only rule
 * (DEMO, nothing attaches). */
check("attachment limits stated", dom,
  "attachment.image/media.image: auto_resize false (from project (opencode.json))");
check("attachment width stated", dom, "max_width 800 (from user, media.image)");
check("attachment default stated", dom,
  "max_height 2000 (OpenCode default)");
check("attachment refusal stated", dom,
  "oversized images are refused, not resized");
check("project attachment limit stated", dom,
  "project config may only tighten attachment.image/media.image limits");
/* Round 246: child-session navigation scene —
 * parent open, bar lists both DEMO children in
 * run order, sidebar badge counts them, DEMO
 * honesty labelled. */
dom = dumpDom("?scene=child-sessions");
check("child scene DEMO-labelled", dom, "DEMO");
check("child bar present", dom, 'id="child-session-bar"');
check("child bar title", dom, "Subagent child sessions (2)");
check("explore child chip", dom, "@explore @explore: find TrailingComma handling");
check("scout child chip", dom, "@scout @scout: check parser docs");
check("child sidebar badge", dom, "2 children");
check("child nav keys stated", dom, "Alt+Shift+Left/Right");
check("child parent key stated", dom, "Alt+Shift+Up");
check("child fork stated", dom, "fork a child to continue it top-level");
check("child DEMO honesty", dom, "Simulated \u2014 no prompt ran");
/* Round 247: MCP prompt slash scene — connected DEMO
 * server's prompt in the slash menu with its argument
 * hint and MCP source, DEMO honesty labelled. */
dom = dumpDom("?scene=mcp-prompt");
check("mcp prompt scene DEMO-labelled", dom, "DEMO");
check("mcp prompt slash item", dom, "/filesystem:summarize");
check("mcp prompt argument hint", dom, "&lt;path&gt; [focus]");
check("mcp prompt source stated", dom, "MCP prompt (DEMO)");
check("mcp prompt fetch stated", dom, "fetches prompts/get");
check("mcp prompt stored-as-typed stated", dom, "stored message stays exactly as typed");
check("mcp prompt DEMO honesty", dom, "no MCP");
check("mcp prompt simulated stated", dom, "Simulated");
/* Round 248: MCP resource attach scene — connected DEMO
 * server's resource in the @ menu with its kind label,
 * outcome chip, DEMO honesty labelled. */
dom = dumpDom("?scene=mcp-resource-attach");
check("mcp resource scene DEMO-labelled", dom, "DEMO");
check("mcp resource mention item", dom, "@filesystem:memo://parser-notes");
check("mcp resource kind stated", dom, "MCP resource");
check("mcp resource name stated", dom, "Parser notes");
check("mcp resource fetch stated", dom, "fetches resources/read");
check("mcp resource listed-only stated", dom, "live");
check("mcp resource untrusted stated", dom, "untrusted data");
check("mcp resource stored-as-typed stated", dom, "stored message stays exactly as typed");
check("mcp resource DEMO honesty", dom, "no MCP");
check("mcp resource simulated stated", dom, "Simulated");
/* Round 249: same scene — the connected DEMO server's
 * resource template in the @ menu with its fill-in
 * variables, and an expanded-template mention chip. */
check("mcp template mention item", dom, "@filesystem:memo://{id}");
check("mcp template kind stated", dom, "MCP resource template");
check("mcp template name stated", dom, "Memo by id");
check("mcp template fill-in stated", dom, "fill in {id}");
check("mcp template expanded mention", dom, "@filesystem:memo://two");
check("mcp template expansion stated", dom, "expands its listed resource template");
check("mcp template unexpanded refusal stated", dom, "unexpanded");
check("mcp template templates-list stated", dom, "resources/templates/list");
/* Round 250: MCP completion scene — typing the focus
 * argument of the connected DEMO server's prompt,
 * suggestions in the menu, DEMO honesty labelled. */
dom = dumpDom("?scene=mcp-completion");
check("mcp completion scene DEMO-labelled", dom, "DEMO");
check("mcp completion suggestion", dom, "performance");
check("mcp completion second suggestion", dom, "perf-tests");
check("mcp completion kind stated", dom, "MCP completion");
check("mcp completion ref stated", dom, "filesystem prompt summarize");
check("mcp completion argument stated", dom, "focus");
check("mcp completion capability stated", dom, "completions");
check("mcp completion context stated", dom, "context");
check("mcp completion template stated", dom, "@filesystem:memo://par");
check("mcp completion fill-only stated", dom, "only fills the composer");
check("mcp completion DEMO honesty", dom, "no MCP server was contacted");
check("mcp completion simulated stated", dom, "Simulated");
/* Round 252: MCP subscribe scene — connected DEMO
 * card Subscribe watches the listed resource, a
 * simulated watched update lands on the card,
 * delivery shapes + CLI typed-URI route stated,
 * DEMO honesty labelled. */
dom = dumpDom("?scene=mcp-subscribe");
check("mcp subscribe scene DEMO-labelled", dom, "DEMO");
check("mcp subscribe capability stated", dom, "resources.subscribe");
check("mcp subscribe card note stated", dom, "Resource subscriptions are advertised");
check("mcp subscribe cli verb stated", dom, "boc mcp subscribe");
check("mcp subscribe uri stated", dom, "memo://parser-notes");
check("mcp subscribe notification stated", dom, "notifications/resources/updated");
check("mcp subscribe stdio delivery stated", dom, "stdio");
check("mcp subscribe http limit stated", dom, "piggyback");
check("mcp subscribe http idle stream stated", dom, "idle GET stream");
check("mcp subscribe reconnect stated", dom, "Last-Event-ID");
check("mcp subscribe bounded reconnect stated", dom, "bounded reconnect");
check("mcp subscribe watching stated", dom, "watching");
check("mcp subscribe unsubscribe offered", dom, "Unsubscribe");
check("mcp subscribe watched update stated", dom, "watched resource updated");
check("mcp subscribe typed uri route stated", dom, "typed URI");
check("mcp subscribe DEMO honesty", dom, "no MCP server was contacted");
check("mcp subscribe simulated stated", dom, "Simulated");
check("mcp list_changed auto-refresh stated", dom, "list_changed notification auto-refreshes");
check("mcp list_changed refreshed line stated", dom, "auto-refreshed tools catalog");
check("mcp background polling stated", dom, "polling continues in the background");
check("mcp background cadence stated", dom, "every 10s");
check("mcp os notification opt-in stated", dom, "/notify mcp on");
check("mcp os notification generic stated", dom, "fixed generic OS notification");
check("mcp os notification coalesce stated", dom, "at most one per 30 seconds");
/* Round 253: installed non-catalog MCP scene — a
 * trusted-layer server card connects (simulated),
 * source badge + permission gating stated, a
 * legacy-SSE entry names its problem, DEMO honesty. */
dom = dumpDom("?scene=mcp-installed");
check("mcp installed scene DEMO-labelled", dom, "DEMO");
check("mcp installed server stated", dom, "acme-notes");
check("mcp installed source stated", dom, "global (opencode)");
check("mcp installed not-catalog stated", dom, "not a catalog entry");
check("mcp installed badge stated", dom, "installed");
check("mcp installed connected stated", dom, "Connected (DEMO, simulated)");
check("mcp installed tools stated", dom, "demo_tool");
check("mcp installed gating stated", dom, "permission-gated");
check("mcp installed problem stated", dom, "legacy SSE transport is not supported");
check("mcp installed DEMO honesty", dom, "no MCP server was contacted");
check("mcp installed simulated stated", dom, "Simulated");
check("mcp installed oauth server stated", dom, "acme-docs");
check("mcp installed oauth not signed in stated", dom, "not signed in");
check("mcp installed oauth sign-in offered", dom, "Sign in &amp; connect");
check("mcp installed oauth browser stated", dom, "browser OAuth sign-in");
/* Round 261: disabled + oauth:false card, unapplied
 * codemode/pool notes named on the cards. */
check("mcp disabled server stated", dom, "acme-off");
check("mcp disabled switch stated", dom, "standing do-not-connect switch");
check("mcp oauth off stated", dom, "OAuth off");
check("mcp codemode note stated", dom, "codemode:true is not applied");
check("mcp pool note stated", dom, "pool:true is not applied");
/* Round 262: OAuth sign-in fields named by
 * port/presence on the acme-docs card. */
check("mcp oauth callback port stated", dom, "oauth callback_port 19876");
check("mcp oauth redirect uri stated", dom, "oauth redirect_uri configured");
check("mcp oauth metadata url stated", dom, "oauth auth_server_metadata_url configured");
check("mcp oauth client secret stated", dom, "oauth client_secret configured (value never shown)");
/* Round 268: desktop Models.dev catalog scene —
 * mock catalog fetched via the explicit Fetch path,
 * configured marking + explicit-fetch honesty. */
dom = dumpDom("?scene=models-catalog");
check("models catalog scene DEMO-labelled", dom, "DEMO");
check("models catalog title stated", dom, "Models.dev catalog");
check("models catalog fetch button stated", dom, "Fetch catalog");
check("models catalog explicit fetch stated", dom, "Nothing is fetched until you press Fetch catalog");
check("models catalog no key stated", dom, "sends no API key and no config");
check("models catalog mock model stated", dom, "deepseek-chat");
check("models catalog configured stated", dom, "configured here");
check("models catalog free pricing stated", dom, "$0 in catalog");
check("models catalog tier band stated", dom,
  "over 100000: $0.54/$2.2 per 1M in/out");
check("models catalog DEMO honesty", dom, "mock catalog");
check("catalog reasoning options read-only", dom,
  "reasoning options: effort: low/high/max (read-only, not applied)");
/* Round 276: tasks scene child card names the
 * applied agent model (DEMO-simulated event). */
dom = dumpDom("?scene=tasks");
check("tasks scene DEMO-labelled", dom, "DEMO");
check("child model line stated", dom, "inferway/qwen/qwen4-35b-a3b-uncensored");
check("child model applied stated", dom, "agent model applied (DEMO)");
/* Round 277: the same card names the agent
 * sampling applied to the child (DEMO). */
check("child sampling applied stated", dom, "agent sampling applied: temperature, reasoning_effort (variant) (DEMO)");
/* Round 280: attachments scene carries the DEMO
 * `lsp` goToDefinition card beside diagnostics —
 * operation named, in-root location shown,
 * outside-root results counted/omitted, DEMO
 * labelled (mock output, no server starts). */
dom = dumpDom("?scene=attachments");
check("lsp tool card present", dom, "goToDefinition");
check("lsp definition location shown", dom, "src/lib.rs:10:4");
check("lsp outside-root omission stated", dom,
  "1 result(s) outside the project root omitted");
check("lsp diagnostics card still present", dom, "lsp_diagnostics (rust via rust-analyzer");
check("lsp scene DEMO-labelled", dom, "DEMO");
/* Round 282: the same scene carries a DEMO
 * incomingCalls card — caller + call site shown,
 * mock output labelled, no server starts. */
check("lsp incomingCalls card present", dom, "incomingCalls");
check("lsp caller shown", dom, "main (function)");
check("lsp call site shown", dom, "call at src/main.rs:2:18");

/* Round 371: custom tools in Settings → Project
 * context — toggle present, trust text stated, DEMO
 * mock listing renders enabled + disabled tools. */
dom = dumpDom("?scene=settings-section");
check("custom tools toggle present", dom, 'id="project-tools-enabled"');
check("custom tools trust text stated", dom,
  "project tools");
check("custom tools opt-in stated", dom,
  "disabled until you enable them");
check("custom tool greet listed", dom, "custom tool: greet");
check("custom tool math_add disabled listed", dom, "custom tool: math_add (disabled)");
check("custom tool math_multiply disabled listed", dom, "custom tool: math_multiply (disabled)");
check("custom tool export shown", dom, "export multiply (multi-tool manifest)");
check("custom tool command shown", dom, "python3 .opencode/tools/math.py");
/* Round 382/389: invocation context (incl. directory/worktree) named. */
check("custom tool context shown", dom,
  "context directory/worktree/sessionID/messageID/callID/agent/abort");
check("custom tools DEMO labelled", dom, "DEMO");

if (failures) { console.error(failures + " check(s) failed"); process.exit(1); }
console.log("all UI checks passed");
