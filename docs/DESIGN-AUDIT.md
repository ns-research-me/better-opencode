# Design audit — familiar to OpenCode users (round 84)

Direction (Nibal): the UI should feel similar/familiar to OpenCode so
existing OpenCode users don't get lost — familiar layout patterns,
our own branding and polish. Familiar, **not** a pixel copy: no
OpenCode name, logo, or trade dress is used anywhere in the app
(the working title itself is still undecided and unpublished).

Method: audited `ui/` (index.html / app.js / styles.css / i18n.js)
and the DEMO screenshot scenes (`docs/screenshots/`, esp. chat,
diff, palette) against the patterns an OpenCode TUI/desktop user
already knows: sessions sidebar, chat in the centre, prompt at the
bottom with agent/model next to it, Plan/Build modes, `@file`
mentions, `/` commands, command palette on Ctrl+P, diff review,
terminal panel, permission prompts, undo/redo, token/cost readout.

## Round 197 design pass (approved mockup, final theme)

Trigger: Nibal saw the desktop/chat/settings/commands
screenshots and said "Looks vibe coded so no." The feature queue
paused; this round is design only. He then approved a mockup
composition ("Looks good"), asked for darker than the mockup,
and approved the final theme target ("Looks great keep the
theme like that"): near-black `#0a0a0b` panels, black sidebar,
readable contrast, one subtle blue accent. That mockup is the
primary visual target; generic research (OpenCode desktop
familiarity, Cursor, Zed, Linear — public pages/search text
only, no live-browser inspection claimed) informed the system
underneath: neutral surfaces + hairline borders over cards,
4/8px spacing, 13px type at 400/500/600, mono only for
code/paths/model ids, accent reserved for primary/focus/live
state, plain list rows in sidebar and palette.

What was wrong before: everything was a bordered rounded card
or pill (tool, done, DEMO, free, HIGH), a chunky button top
bar, stacked sidebar boxes truncating session titles, a huge
empty composer with three wrapped control rows and a hint wall,
settings as a prose wall in a narrow modal, palette hints in
mono truncated at the right edge, blue fills everywhere.

What changed: tokens (above); sidebar plain rows + active
accent bar + hover/focus action overlay + real Search/Settings
quick rows; ghost top bar; right-aligned user bubble, assistant
mark, bordered tool rows, hairline tasks; composer one control
row with model chip + Plan/Build pill + quiet hint line;
changes panel file rows over the same real diff/review data;
settings nav rail (scroll only) + calmer type; palette plain
rows; narrow-window changes-panel overlay; SVG line icons for
brand/sidebar toggle; empty-state copy corrected.

Honest limits: mockup elements with no backing feature were
**not faked** — no Pull requests/Automations sidebar rows, no
commit-message box, Commit changes or Create pull request
buttons, no session date grouping, no bottom status bar, no
user avatar/timestamps. The changes panel is the existing
diff + per-hunk review, restyled. DEMO scenes remain mock and
labelled; before/after pairs are
`docs/screenshots/design-before-{desktop,chat,settings,commands}.png`
→ `design-after-*.png`, rendered after DEMO assertions and
inspected at 1280×820 plus 800×700 narrow. Preferences,
Arabic/RTL, contrast behaviour and shortcuts preserved and
test-asserted. Tauri shell still uncompiled on this VM.

## What already matched (kept as-is)

- **Sessions sidebar (left), chat centre, composer bottom** — the
  same reading order; sidebar toggleable.
- **Plan / Build** as named modes, Shift+Tab in the composer,
  Plan read-only and enforced in the backend, not just labelled.
- **`@file`** autocomplete attaching project files as context;
  **`/` Markdown custom/plugin commands** with `//` escape.
- **Diff pane right** with per-hunk accept/reject; **terminal
  panel below** with tabs (Ctrl+` toggles).
- **Command palette** with fuzzy actions/sessions/models;
  **permission prompt** that pauses the agent and needs an answer;
  task list above the composer; Undo/Redo; usage/cost readout;
  Enter sends, Shift+Enter newline; Esc closes palette → dialog →
  diff → terminal.
- Own identity throughout: `</>` mark, blue accent, restrained
  panels, DEMO labelling. None of this needed changing to feel
  familiar, and none of it imitates OpenCode's look.

## What diverged confusingly (fixed this round)

1. **Model picker + Plan/Build lived in a wrapping top bar.** At
   1280px the top bar wrapped to two rows of eleven buttons, and
   the two controls users check before every prompt sat far from
   the prompt. → Moved into a **composer footer** under the prompt
   (Plan/Build · model · free badge · context size), where
   OpenCode users look for agent/model. The top bar is one row of
   session-level actions now.
2. **Worktrees outranked sessions in the sidebar.** Project +
   worktree panels pushed the session list halfway down the
   sidebar. → Order is now project → search → **sessions** →
   worktrees (capped height, scrolls) → footer.
3. **The palette chord was documented as Ctrl+Shift+P** (VS Code
   muscle memory) even though Ctrl+P already worked. → **Ctrl+P**
   is the documented chord everywhere (button title, composer
   hint, Settings list, onboarding, palette hints); Ctrl+Shift+P
   remains an alias.
4. **No sidebar/session chords.** → **Ctrl+B** toggles the sidebar,
   **Ctrl+O** focuses session search/switching (and un-hides the
   sidebar first). Ctrl+K model, Ctrl+N new session kept.
5. **Built-in slash commands didn't exist.** Typing `/new`,
   `/models` or `/sessions` sent the text to the model as a
   prompt. → Handled locally, never sent: `/new` `/clear`
   `/models` `/model` `/sessions` `/resume` `/plan [prompt]`
   `/build [prompt]` `/undo` `/redo` `/diff` `/terminal` `/mcp`
   `/export` `/settings` `/help` (palette) `/compact`. They are
   also listed in the palette and Settings. A custom Markdown
   command with the same name **keeps precedence** — it is the
   user's own file. `/compact` then only explained that
   compaction is automatic (honest, but a dead command); round
   92 made it real — preview, confirm, offline summary (below).
6. **Composer hint was a wall of text** and the placeholder
   explained implementation ("runs a Markdown command"). →
   Placeholder is "Ask anything… (@file context · /commands)"
   (Plan variant keeps the read-only warning); the hint is one
   short line: Enter · Shift+Enter · @file · /commands ·
   Shift+Tab Plan/Build · Ctrl+P palette. The full list stays in
   Settings → Keyboard shortcuts.

## Deliberately different (not changing)

- **No Ctrl+X leader key.** In a terminal UI the leader avoids
  terminal conflicts; in a desktop GUI Ctrl+X is **Cut** in every
  text field, and stealing it would break editing. The familiar
  actions get direct GUI chords instead (Ctrl+P/B/O/K/N, Shift+Tab,
  Ctrl+`), listed in Settings.
- **Plain Tab does not cycle Plan/Build.** Tab is focus traversal
  (and mention-menu pick) in a GUI; Shift+Tab in the composer is
  the mode switch, matching current OpenCode.
- **No `/share` yet.** Session sharing
  doesn't exist in the backend, so no look-alike command
  pretends it does. (Parked with the rest of the
  unpublished list, not silently dropped.)
- **Reasoning variant picker landed in round 108**: a
  Reasoning picker beside the model in the composer footer
  (where agent/model already live) plus `/variant
  [level|default]` (alias `/effort`) — reasoning effort was
  CLI-flag/config only, so the familiar variant switch meant
  leaving the app. Default sends no UI choice (config or
  provider default applies, and says so); Experiential Labs
  takes low/high/max only — minimal/medium disabled and
  refused by name, never mapped, switching to it with one
  chosen resets to Default with a toast.
- **Staged-image management mid-turn landed in
  round 164**: `/attach [status|clear|remove <n>]`
  makes the staged set manageable mid-turn — the
  verbs existed, but every form refused while a turn
  ran, though a chip's × already worked. Bare/pick
  is unchanged, status (also `report` now) reports
  the staged images, and status/remove/clear touch
  only images staged for a later send (never the
  running turn's; queued prompts unaffected, text
  only), act immediately mid-turn, and bare/pick
  waits with text kept because staging then would
  attach to a later send.
- **Session library status by typing landed in
  round 163**: `/sessions [status|title-or-id]`
  (alias `/resume`) makes the loaded session library
  reportable mid-turn — bare opened search and a
  name switched, but the library itself was not
  reportable and every form refused while a turn
  ran. Bare/name are unchanged, status reports only
  the sessions already loaded (fetching nothing,
  searching no message bodies, switching nothing;
  counts as loaded, an empty loaded list not proof
  none are stored), status acts immediately
  mid-turn (queued prompts unaffected), and bare
  and a title/id wait with text kept.
- **Worktree status by typing landed in
  round 162**: `/worktree [status|list|new|open|remove]`
  (alias `/worktrees`) makes the worktree listing
  reportable mid-turn — `status` existed as a word,
  but it meant list (refresh + unhide) and every verb
  refused while a turn ran. Bare/list/new/open/remove
  are unchanged, status reports only the listing
  already loaded (refreshing nothing, re-reading no
  git state, unhiding nothing, changing nothing;
  dirty counts as of that listing, a running turn's
  edits not in them), status acts immediately
  mid-turn (queued prompts unaffected), and list and
  new/open/remove wait with text kept.
- **Project folder status by typing landed in
  round 161**: `/project [status|show|pick]` (alias
  `/folder`) makes the project-folder binding
  reportable mid-turn — `status` existed as a word,
  but every verb refused while a turn ran. Bare/show/
  pick are unchanged, status reports only the binding
  already here (checking nothing on disk, contacting
  no provider, changing nothing; typed paths refused
  unrepeated), status acts immediately mid-turn
  (running turn keeps its root, queued prompts capture
  no folder), and pick/change wait with text kept.
- **Interface language status by typing landed in
  round 160**: `/language [status|en|ar]` (alias
  `/lang`) makes the interface language reportable —
  bare reported it, but there was no status verb, an
  unknown word was echoed back, and it refused while
  a turn ran. Bare/locales are unchanged, status
  reports only the choice already here (reading no
  config, contacting no provider, translating no
  transcript, changing nothing; English/Arabic only,
  chrome only), and every verb acts immediately
  mid-turn (running turn and reply language
  untouched, queued prompts not translated).
- **Reasoning effort status by typing landed in
  round 159**: `/variant [status|level|default]`
  (alias `/effort`) makes the effort choice
  reportable — bare reported it, but there was no
  status verb, an unknown word was echoed back, and
  it refused while a turn ran. Bare/levels/default
  are unchanged, status reports only the UI choice
  already here (reading no config, so Default names
  no configured level and guesses none; Experiential
  Labs low/high/max only, never mapped), contacting
  and changing nothing; every verb acts immediately
  mid-turn (running turn keeps its effort, queued
  prompts capture none).
- **Model status by typing landed in round 158**:
  `/model [status|name|id]` (alias `/models`) makes
  the model selection reportable — switching by
  typing existed, but asking which model is selected,
  whether it is real or an add-a-key placeholder, and
  what limits are known meant reading the footer
  picker by eye, and it refused while a turn ran.
  Bare still opens the picker, a name/id still
  switches, status reports the selection already
  loaded (known limits only, never guessed;
  listed/placeholder counts; reasoning effort),
  fetching/contacting/checking/changing nothing;
  status and a named switch act immediately mid-turn
  (running turn keeps its model, queued prompts
  capture none), bare waits.
- **Provider key status by typing landed in round
  157**: `/connect [status|provider|mcp]` makes
  provider key presence reportable — opening a key
  field existed, but asking which providers have a
  usable key meant opening Settings (which rebuilds
  the key fields and discards typed-but-unsaved keys)
  and reading saved badges by eye, and it refused
  while a turn ran. Bare/a provider/`mcp` still open,
  status asks the local backend for presence only
  (named providers plus the custom endpoint checked
  separately, unsaved fields counted by presence only
  and left in place), repeating no key value and
  contacting no provider; status acts immediately
  mid-turn, bare/a provider/mcp wait.
- **Usage status by typing landed in round
  156**: `/usage [status|show|hide|close]` (alias
  `/cost`) makes token usage/cost reportable — bare
  opened the panel and every argument refused, so
  asking what a long turn had cost so far meant
  opening it (which refreshes the summary) and reading
  the cards by eye, and it refused while a turn ran.
  Bare still opens and refreshes, status reports the
  summary already loaded (loaded totals,
  unknown-pricing calls counted, never guessed),
  opening/closing/refreshing/changing nothing;
  status/hide act immediately mid-turn, bare/show
  wait.
- **Settings status by typing landed in round
  155**: `/settings [status|show|hide|close|section]`
  makes Settings reportable — opening at a section
  existed, but asking whether it is open, which
  sections exist, or whether a typed API key is still
  unsaved meant opening it (which reloads every
  section and discards typed-but-unsaved keys by
  rebuilding the fields) and reading by eye, and it
  refused while a turn ran. Bare/a section still open,
  status reports the modal/form state already here and
  counts unsaved key fields by presence only,
  opening/closing/reloading/changing nothing;
  status/hide act immediately mid-turn, bare/show/a
  section wait.
- **Permission rules status by typing landed in round
  154**: `/permissions [status|show|hide|close]` makes
  the permission rules reportable — bare opened Settings
  at the rules, but asking how many always-allow rules
  are in force meant opening Settings (which reloads
  them) and reading the list by eye, and it refused
  while a turn ran, exactly when checking what that turn
  may do without asking matters. Bare still opens,
  status counts the already-loaded rules (custom allows
  named) and repeats no rule pattern, opening/reloading/
  changing nothing; status/hide act immediately
  mid-turn, bare/show wait.
- **MCP status by typing landed in round 153**:
  `/mcp [status|show|hide|close|-- <filter>|<filter>]`
  makes the MCP catalog reportable — filtering existed,
  but asking what is connected meant opening the
  catalog (which refreshes it) and reading the cards
  by eye, and it refused while a turn ran, exactly
  when checking whether a server's tools are exposed
  beside that turn matters. Bare still opens, status
  counts the already-loaded catalog (connected named
  with tool counts) and repeats no filter text,
  opening/refreshing/contacting/connecting nothing;
  status/hide act immediately mid-turn, show/filter
  wait.
- **Terminal status by typing landed in round 152**:
  `/terminal [status|show|hide|toggle|new [title]|clear|
  <tab>]` makes the terminal panel reportable and
  mid-turn — show/hide/new/clear/tab existed, but asking
  which tabs exist, which is active and whether its
  shell has exited meant opening the panel and reading
  the tab strip by eye, and it refused while a turn ran,
  exactly when checking on a shell beside that turn
  matters. Bare still toggles, status lists the tabs
  with active/exited marked and repeats no output,
  opening/spawning/clearing/killing nothing.
- **Diff status by typing landed in round 151**:
  `/diff [status|show|hide|toggle|<file>]` makes the
  diff pane reportable and mid-turn — show/hide/jump
  existed, but asking what was in the pane meant opening
  it and reading by eye, and it refused while a turn
  ran, exactly when reviewing that turn's edits matters.
  Bare still toggles, status counts the loaded diff and
  latest-edit review without claiming a missing review
  does not exist, display only with applying decisions
  still waiting for the turn to finish.
- **Sidebar status by typing landed in round 150**:
  `/sidebar [status|show|hide|toggle]` makes the
  sessions sidebar reportable and mid-turn — show/hide
  existed, but asking whether it was shown meant
  toggling it and toggling back, and it refused while a
  turn ran, exactly when reaching for another session
  matters. Bare still toggles, status names the width
  default in force without claiming provenance, display
  only with the choice still not stored.
- **Find by typing landed in round 149**:
  `/find [status|next|prev|first|last|close]` steps,
  reports and closes find-in-session from the composer
  and mid-turn — opening/searching existed, but
  stepping/closing/asking where you were meant the find
  bar's buttons/keys, and it refused while a turn ran,
  exactly when reading back matters. Only exact single
  words are verbs (a phrase containing one still
  searches verbatim, `-- <text>` searches a verb word),
  status counts without repeating the query, display
  only in this session's rendered transcript.
- **Tasks status by typing landed in round 148**:
  `/tasks [status|show|hide|toggle]` (alias `/todos`)
  makes the task panel reportable and mid-turn —
  show/hide existed since round 111, but asking how far
  the agent had got meant toggling the panel and
  flipping it back, hiding twice claimed "hidden"
  again, and it refused while a turn ran, exactly when
  checking progress matters. Bare still toggles, status
  counts by status and names the panel state (shown /
  collapsed / hidden / armed-but-empty / unavailable),
  display only with the list agent-maintained and
  read-only here, edit-shaped words refuse unrepeated.
- **Theme by typing landed in round 147**:
  `/theme [status|toggle|system|light|dark]` makes the
  theme reportable and mid-turn — explicit
  system/light/dark existed, but asking whether the
  preference was system or pinned meant toggling, which
  pins and loses system, unknown words were echoed
  back, and it refused while a turn ran. Bare still
  toggles and pins, status reports preference and
  resolved theme separately, setting the current
  preference says already; display only (terminal stays
  dark), unknown words refuse unrepeated.
- **Details by typing landed in round 146**:
  `/details [show|hide|status]` makes the tool-card
  toggle reportable and mid-turn — explicit on/off
  existed, but there was no status, unknown words were
  echoed back, explicit show/hide said "already" and
  left a hand-clicked card disagreeing with the
  preference, and it refused while a turn ran, exactly
  when auditing its tool calls matters. Bare still
  toggles, show/hide re-apply to every card, status
  reports preference and actual expanded count
  separately; display only, unknown words refuse
  unrepeated.
- **Thinking by typing landed in round 145**:
  `/thinking [show|hide|status]` makes the reasoning-
  block toggle explicit instead of refusing the words —
  bare still toggles, show/hide never do (hiding twice
  says already hidden), status counts the blocks
  rendered here. Display only (reasoning stays stored,
  never sent back; streamed-while-hidden reasoning
  appears on reload), every verb immediate mid-turn,
  unknown words refuse unrepeated.
- **Compact with a chosen tail landed in round 144**:
  `/compact [preview] [keep <n>]` chooses how many recent
  messages stay verbatim in the app instead of the fixed
  6, and preview reports the exact counts changing
  nothing — both meant the terminal's `--keep` before.
  Bare is unchanged (keep 6, preview + confirm), keep 0
  keeps none of the non-system history, the tail may grow
  past the ask at a tool boundary (named), and an older
  shell ignoring the new argument refuses rather than
  compacting with an unchosen tail.
- **Copy by typing landed in round 143**:
  `/copy [reply <n>|prompt <n>|status]` copies a named
  message from the composer — it was the hover Copy
  button only, and `/copy` reached just the last reply.
  Bare is unchanged (last reply, raw Markdown); reply
  numbers count copyable replies only (error/empty/
  reasoning-only/streaming steps excluded), prompt
  numbers are `/jump`'s, an image-only prompt refuses,
  a bare number refuses as ambiguous, and numbered
  copies/status act mid-turn while bare waits.
- **Edit by typing landed in round 142**:
  `/edit [prompt <n>]` opens a prompt's inline editor
  from the composer instead of going to the model — it
  was the hover Edit button only, and reaching an
  earlier prompt meant scrolling and hunting hover
  actions. Bare edits the latest, `prompt <n>` that
  one (the `/jump prompt <n>` numbering); opening
  changes nothing, Cancel/Esc keeps the transcript,
  only Save & re-run discards later messages, one
  editor at a time, replacement words refuse
  unrepeated.
- **Branch from an earlier prompt landed in round 141**:
  `/fork prompt <n> [title]` branches from that prompt's
  exchange in the app — it could only fork the whole
  transcript, so going back to before a wrong turn meant
  the terminal's message-count `--upto`. The prompt number
  is the one `/jump prompt <n>` already counts; later
  messages stay only in the original, a truncated fork
  carries no task list, and core now refuses a branch
  point stranding a tool call for every caller.
- **Pinned by typing landed in round 140**:
  `/pinned [status|list|open <n>]` lists the pinned
  sessions in sidebar order and jumps to one by number
  from the composer instead of going to the model — they
  sat at the sidebar top with `/pin`/`/unpin` covering
  the current session only. Bare lists (top is 1, open
  one marked), status acts immediately mid-turn, open
  waits like `/resume`; listing only (nothing fetched,
  pinned, unpinned or deleted, no unpin-all verb),
  unknown words refuse unrepeated.
- **Archived by typing landed in round 139**:
  `/archived [status|show|hide|toggle]` shows or hides
  the archived section in the sidebar from the composer
  instead of going to the model \u2014 it was the sidebar
  Archived (n) toggle only, unreachable by typing and
  invisible with the sidebar hidden. Bare shows and
  brings the sidebar back, status counts them; display
  only (nothing archived/unarchived/deleted, choice not
  stored), every verb immediate mid-turn, unknown words
  refuse unrepeated.
- **Jump by typing landed in round 138**:
  `/jump [latest|top|first|last|prev|next|prompt <n>|<n>|
  status]` moves around the transcript from the composer
  instead of going to the model \u2014 it was the Latest
  pill, Alt+\u2191/\u2193 and palette entries only, with no
  named-prompt or very-top landing short of the
  scrollbar. Bare is the pill, prompt landings outline
  like Alt+\u2191/\u2193, status counts the rendered prompts;
  display only (nothing sent, fetched or stored), every
  verb immediate mid-turn, unknown words refuse
  unrepeated.
- **Drafts by typing landed in round 137**:
  `/drafts [status|clear|remove <n>|open <n>]` lists,
  drops and jumps to per-session composer drafts from
  the composer instead of going to the model — they
  were a sidebar badge only. Draft text is never
  repeated (title/size/images only), drafts stay
  in-memory only and a dropped draft cannot be
  recovered, the current composer is never counted or
  cleared, status/clear/remove act immediately
  mid-turn, and open switches sessions through the
  resume path (draft back unsent) and waits like
  `/resume`.
- **Context by typing landed in round 136**:
  `/context [status|refresh|open|commands]` reports
  the project instructions, memory, skills, hooks and
  custom commands in force from the composer instead
  of going to the model — it was a Settings section
  only. Listing only (no model contacted, no hook
  runs, bodies/hook commands not repeated; Settings
  shows paths/previews), status/refresh act
  immediately mid-turn, open/commands wait like
  `/settings`.
- **Mode by typing landed in round 135**:
  `/mode [status|plan|build|toggle]` reports or sets
  Plan/Build for the next turn from the composer instead
  of going to the model — it was the footer buttons,
  Shift+Tab and a palette toggle only, and `/plan`/
  `/build` switch-and-send. `plan`/`build` are explicit
  (never a toggle), enforcement stays the backend's
  (Plan read-only, no MCP tools; Build permission-gated),
  every verb acts immediately mid-turn, and the running
  turn plus already-queued prompts keep their mode.
- **Status by typing landed in round 134**:
  `/status [show|copy]` reports where-am-I (session,
  project/worktree, mode, model + reasoning, turn/
  permission/queue/staged/task state) from the composer
  instead of going to the model — the pieces sat in the
  sidebar, footer, queue panel and Settings. Assembled
  only from already-loaded UI state: nothing contacted,
  no key/provider/MCP checked, nothing changed; `copy`
  clipboards the same report for a bug report, and the
  pure local report acts immediately mid-turn.
- **Voice by typing landed in round 133**:
  `/voice [status]` reports the voice-input stub from the
  composer instead of going to the model — it was the
  composer stub button and a palette entry only. Still a
  stub: no microphone is accessed, nothing is recorded,
  transcribed or sent, `/voice on` refuses naming the
  missing microphone-permission flow and transcription
  provider choice instead of pretending to listen, and
  the pure local report acts immediately mid-turn.
- **Setup by typing landed in round 132**:
  `/setup [welcome|key|folder|permissions]` (aliases
  `/wizard` `/onboarding`) re-runs the setup wizard from
  the composer, optionally at one step, instead of going
  to the model — it was a Settings button and a palette
  entry only. Opening it changes nothing by itself; only
  picks/save/choose inside act, Skip/Esc/finish mark it
  done, and it waits for a running turn or a waiting
  permission prompt. Unknown steps refuse unrepeated.
- **Update by typing landed in round 131**:
  `/update [status|check]` (alias `/updates`) reports or
  runs the check-only update check from the composer
  instead of going to the model — it was a Settings
  button and a palette entry only. Bare reports the
  last verdict contacting nothing (not checked yet is
  never dressed as up to date), check opens Settings →
  Updates and runs the shared check; no endpoint by
  default, nothing downloads or installs, and there is
  deliberately no install verb.
- **Tray by typing landed in round 130**:
  `/tray [status|on|off]` drives close-to-tray from the
  composer instead of going to the model — it was a
  Settings checkbox only. Bare reports the shell's
  actual preference and tray availability, on/off are
  explicit (never a toggle; the shared setter reads
  first, so already-that writes nothing), and every
  verb acts immediately mid-turn. Off by default; on
  hides only while a tray icon exists, otherwise
  closing still quits.
- **Notify by typing landed in round 129**:
  `/notify [status|on|off|test]` drives the
  turn-complete notification from the composer instead
  of going to the model — it was a Settings checkbox, a
  test button and a palette toggle only. Bare reports,
  on/off are explicit (never a toggle), test is the
  shared explicit send, and every verb acts immediately
  mid-turn so `/notify on` can catch the long turn
  already running. Off by default, hidden/unfocused
  only, fixed generic text.
- **History by typing landed in round 128**:
  `/history [status|clear|remove <n>]` inspects and
  clears the ↑ prompt history from the composer instead
  of going to the model — it recorded every submit
  verbatim with restart as the only way out. Bare reports
  newest-first by number/kind/size without repeating
  entry text, remove drops one (newest is 1), clear
  drops all; all three act immediately mid-turn like
  `/stop`, and a valid `/history` itself is never
  recorded, so clear truly empties it.
- **Attach by typing landed in round 127**:
  `/attach [status|clear|remove <n>]` stages and manages
  images from the composer instead of going to the model —
  it was the Attach button, paste and drag-and-drop only,
  removing was a chip's × only, and clearing meant clicking
  every chip. Bare opens the same picker as the button
  (at the cap it stays shut until one is removed), status
  reports number/name/type/size, remove takes the strip
  number. A typed path refuses unrepeated — the picker is
  how an image is chosen and checked.
- **Queue by typing landed in round 126**:
  `/queue [status|clear|send-next|remove <n>|edit <n>]`
  manages queued prompts from the composer instead of
  going to the model — it was the panel's Edit/×/Clear/
  Send next now buttons and the palette only, with no
  typed way to clear a queue mid-turn. Bare reports by
  number/session/mode without repeating prompt text;
  status/clear/remove/edit act immediately mid-turn like
  `/stop`, send-next waits because it starts a turn, and
  an other-session head refuses. Unknown verbs and
  out-of-range numbers refuse unrepeated.
- **Worktree by typing landed in round 125**:
  `/worktree [list|new <name> [--base <ref>]|open <name>|
  remove <name>]` (alias `/worktrees`) drives the sidebar
  worktree panel from the composer instead of going to the
  model — it was the New button, create form, checkout
  click and × only. Bare lists changing nothing, new keeps
  the form's semantics (boc/<slug>, sibling checkout,
  uncommitted changes not carried over), remove keeps its
  confirms with no typed `--force`, and the main checkout
  is never opened as a worktree session or removed here.
  Ambiguous names list matches; unknown verbs/flags/names
  refuse unrepeated.
- **Project by typing landed in round 124**:
  `/project [show|pick|change]` (alias `/folder`)
  reports the session's project folder bare and opens
  the native picker on `pick`, instead of going to the
  model — it was the sidebar Change… button and a
  palette entry only. A typed path refuses unrepeated
  (the picker is how a folder is chosen and checked);
  retargeting keeps the transcript, moves no files,
  clears a worktree binding with its checkout left on
  disk, and waits for a running turn.
- **Sidebar by typing landed in round 123**:
  `/sidebar [show|hide]` shows/hides the sessions sidebar
  from the composer instead of going to the model — it was
  the ☰ button, Ctrl+B and a palette entry only. Bare
  toggles, show/hide are explicit (twice does not toggle
  back), one setter serves every path so classes and
  `aria-pressed` agree, and an explicit choice survives
  resizing across the narrow breakpoint. Display only,
  nothing stored; unknown arguments refuse unrepeated.
- **Undo by typing landed in round 121**:
  `/undo [count|all|status]` and `/redo [count|all|status]`
  undo/redo several captured edits newest-first or report
  the stack from the composer instead of refusing the
  words (round 104 — the last two) and forcing
  click-per-edit. Bare keeps the single undo with its
  ask-before-forcing dialog; an over-depth count refuses
  whole, a multi run never forces and stops at the first
  refusal reporting done-of-wanted, unknown arguments
  refuse unrepeated.
- **Help by typing landed in round 120**: `/help [filter]`
  opens the command palette already filtered instead of
  refusing the words (round 104) and forcing open-then-type
  for a word you know — the familiar help-then-search flow.
  Bare still opens the whole palette, `/help /` lists slash
  commands, and built-in palette entries carry descriptions
  so a word matches what a command does (`/help reasoning`
  finds `/variant`). Filtering runs nothing; punctuation-only
  and over-100 filters refuse unrepeated.
- **Terminal by typing landed in round 119**:
  `/terminal [show|hide|new [title]|clear|<tab>]` goes
  to a named/numbered tab, spawns a titled one or
  clears output from the composer instead of refusing
  the words (round 104) and forcing the mouse (tab
  strip, + Tab, Clear). Bare still toggles, hide kills
  nothing (shells keep running), an exact title wins
  over the keywords, and `/terminal close` refuses as
  ambiguous — hide the panel or kill a shell are very
  different, so it does neither. Ambiguous names list
  matches, unknown ones refuse unrepeated.
- **Diff by typing landed in round 118**:
  `/diff [show|hide|<file>]` jumps to one file's section
  in the diff already shown (exact path/basename/unique
  substring; file chips are jump buttons now) instead of
  refusing the name (round 104) and forcing scroll-by-eye
  in a multi-file diff. Bare still toggles, show/hide are
  explicit; it fetches nothing and jumping is display
  only, ambiguous names list matches and unknown ones
  refuse unrepeated.
- **MCP filter by typing landed in round 117**:
  `/mcp [filter]` opens the one-click catalog already
  filtered by id/name/description instead of refusing the
  words (round 104) and forcing open-then-type for a name
  you know. Bare still opens the catalog (filter box as
  left, selected); filtering connects nothing — Connect
  on a card is still the act — and term-less/over-100
  filters refuse unrepeated.
- **Interface zoom landed in round 184**:
  `/zoom [status|in|out|reset|<percent>]`,
  Ctrl/Cmd+= / - / 0, palette entries and
  Settings → Appearance controls — the
  familiar GUI zoom chords, since a desktop
  window is not a terminal and the OS
  display scale moves every app. The whole
  window scales 75–200% and reflows
  (viewport lengths divide by the zoom
  factor so nothing crops), persisted
  locally like the theme and resolved
  before first paint. Display only, every
  verb immediate mid-turn and beside a
  permission prompt without answering it;
  bare only reports, limits/already-set
  named, refusals unrepeated.
- **Line wrap landed in round 185**:
  `/wrap [status|on|off|toggle]`, Alt+Z
  (the familiar editor chord), palette
  entries, Settings → Appearance and the
  diff pane's Wrap button — one
  preference for every sideways-scrolling
  code surface (transcript code blocks,
  diff, per-hunk review), where before
  only the diff could wrap and it reset
  every launch. Persisted locally like
  the theme and resolved before first
  paint; terminal/tool-card output
  already wrap either way and status
  says so. Display only, every verb
  immediate mid-turn and beside a
  permission prompt without answering
  it; bare only reports, already-set
  named, refusals unrepeated.
- **Follow streaming output landed in
  round 186**: `/follow
  [status|smart|always|never]`, palette
  entries and Settings → Appearance —
  smart (the default) keeps round 97
  exactly (follow near the bottom, New
  activity pill scrolled up), always
  locks scrolling on for watching a long
  turn hands-free (choosing it jumps to
  the latest at once), never opts out
  while reading. Persisted locally like
  the theme, validated with smart
  fallback; your own acts still jump in
  every mode and terminal output keeps
  its own scrolling, and status says so.
  Display only, every verb immediate
  mid-turn and beside a permission
  prompt without answering it; bare only
  reports, already-set named, refusals
  unrepeated.
- **Interface density landed in round
  187**: `/density
  [status|compact|comfortable|spacious|
  toggle]`, palette entries and Settings
  → Appearance — zoom scaled the fonts
  too and the spacing was fixed, so now
  compact fits more rows on a small
  laptop and spacious adds air on a large
  monitor without bigger type, comfortable
  (the default) keeping the old spacing
  exactly. CSS spacing variables are the
  one mechanism; font sizes, line heights
  and terminal/diff spacing never move,
  and status says so. Persisted locally
  like the theme, validated with
  comfortable fallback, resolved before
  first paint. Display only, every verb
  immediate mid-turn and beside a
  permission prompt without answering
  it; bare only reports, already-set
  named, refusals unrepeated.
- **Transcript width landed in round
  188**: `/width
  [status|narrow|standard|wide|full|
  toggle]`, palette entries and Settings
  → Appearance — density respaced the
  interface and zoom scaled it, but the
  centred reading column was fixed at
  820px, so now narrow (640px) shortens
  the line for plain reading, wide
  (1100px) and full (whole pane, side
  padding kept) stop code-heavy replies
  wrapping far short of a large monitor,
  standard keeping the old column
  exactly. One CSS column variable is
  the mechanism; font sizes, spacing and
  the sidebar/diff/terminal/dialog
  widths never move, a narrower window
  caps every mode, and status says so.
  Persisted locally like the theme,
  validated with standard fallback,
  resolved before first paint. Display
  only, every verb immediate mid-turn
  and beside a permission prompt without
  answering it; bare only reports,
  already-set named, refusals
  unrepeated.
- **Motion landed in round 189**:
  `/motion [status|system|reduced|full|
  toggle]`, palette entries and Settings
  → Appearance — animation followed the
  OS `prefers-reduced-motion` setting
  only, read once at load, so now system
  (the default) follows the OS live,
  exactly as before, reduced stills the
  spinner, streaming cursor, transitions,
  smooth scrolling and typewriter reveal
  in this app, and full keeps them on in
  this app alone (the OS setting is never
  changed). One `data-motion` attribute
  plus one live resolver are the
  mechanism; live deltas, /follow and
  terminal/diff never move, and status
  says so. Persisted locally like the
  theme, validated with system fallback,
  resolved before first paint. Display
  only, every verb immediate mid-turn
  and beside a permission prompt without
  answering it; bare only reports,
  already-set named, refusals unrepeated.
- **Contrast landed in round 190**:
  `/contrast [status|system|standard|high|
  toggle]`, palette entries and Settings
  → Appearance — palette strength was
  fixed and the OS `prefers-contrast`
  setting ignored, so now system (the
  default) follows the OS live (no OS
  request = exactly the old palette),
  standard keeps the usual palette in
  this app alone, and high strengthens
  text, borders, accent, status/diff
  colours and the focus outline in both
  themes (the OS setting is never
  changed). One `data-contrast` preference
  plus a resolved `data-contrast-effective`
  palette are the mechanism; theme choice,
  font sizes/layout, terminal-program
  colours and forced-colors never move,
  and status says so. Persisted locally
  like the theme, validated with system
  fallback, resolved before first paint.
  Display only, every verb immediate
  mid-turn and beside a permission prompt
  without answering it; bare only
  reports, already-set named, refusals
  unrepeated.
- **Composer autocomplete landed in
  round 196**:
  `/autocomplete [status|system|on|off|
  toggle]`, palette entries and
  Settings → Appearance — autocorrect
  stops a platform rewriting text, but
  the composer had no autocomplete
  attribute, so whether the platform
  may offer or remember form-history
  suggestions for a prompt holding a
  secret was its default, with no way
  to ask it not to; now system (the
  default) is exactly that old
  absent-attribute markup, on asks it
  to allow suggestions and off asks it
  not to offer or remember them.
  Setting/removing the one attribute
  on the composer is the mechanism;
  the app's own slash-command and
  @file menus are separate, some
  platforms ignore the attribute
  entirely, changing it never deletes
  history already saved, and status
  says so. Persisted locally like the
  theme, validated with system
  fallback, resolved before first
  paint. Composer only, every verb
  immediate mid-turn and beside a
  permission prompt without answering
  it; bare only reports, already-set
  named, refusals unrepeated.
- **Blockquotes landed in
  round 204**: a quoted passage
  in an assistant reply rendered
  as literal "> " paragraphs;
  now consecutive quote lines
  form one <blockquote> with a
  quiet 2px inline-start rule in
  the existing border colour and
  muted text — no new colour, no
  fill, nothing added to the
  palette. Soft wrap joins, a
  blank quote line is a new
  paragraph inside, inline code/
  bold/http(s) links work
  inside; one level only,
  headings/lists/fences inside
  stay literal, no lazy
  continuation, fenced-code and
  mid-line ">" unchanged, raw
  HTML escaped, own prompts
  plain text. Display only,
  stored text/Copy/model payload
  unchanged. The round-197
  near-black theme and
  composition are preserved.
- **Heading size landed in
  round 203**:
  `/headings [status|standard|
  large|xlarge|toggle]`, palette
  entries and Settings →
  Appearance — transcript
  Markdown headings rendered at
  the reading text size at both
  levels, so the sections of a
  long reply were separated by
  weight alone; now standard
  (the default) is exactly that
  old rendering, large is
  top-level 118% and sub-level
  108%, xlarge is 135% and 118%.
  CSS variables keyed off
  `html[data-headings]` are the
  mechanism; deeper than #### is
  not rendered as a heading, and
  body text, thinking text,
  composer, sidebar, tool cards,
  diff, terminal and Settings
  keep their sizes, heading
  margins, weight and face never
  move, display only, and status
  says so. Persisted locally like
  the theme, validated with
  standard fallback, resolved
  before first paint. Every verb
  immediate mid-turn and beside a
  permission prompt without
  answering it; bare only
  reports, already-set named,
  refusals unrepeated. The
  round-197 near-black theme and
  composition are preserved — at
  standard the rendering is
  unchanged.
- **Paragraph spacing landed in
  round 201**:
  `/paragraph [status|compact|
  standard|relaxed|toggle]`,
  palette entries and Settings →
  Appearance — line height spaces
  the lines within a paragraph
  and density respaces the
  chrome, but the gap between
  paragraphs of a long reply was
  fixed at 10px; now standard
  (the default) is exactly that
  old 10px gap after each
  transcript paragraph and list,
  compact is 5px and relaxed is
  18px. A CSS variable keyed off
  `html[data-paragraph-spacing]`
  is the mechanism; headings,
  code blocks, thinking text,
  composer, sidebar, tool cards,
  diff, terminal and Settings
  keep their margins, the last
  paragraph of a message still
  carries no bottom margin,
  display only, and status says
  so. Persisted locally like the
  theme, validated with standard
  fallback, resolved before first
  paint. Every verb immediate
  mid-turn and beside a
  permission prompt without
  answering it; bare only
  reports, already-set named,
  refusals unrepeated. The
  round-197 near-black theme and
  composition are preserved — at
  standard the rendering is
  unchanged.
- **Reading font landed in
  round 200**:
  `/font [status|sans|serif|mono|
  toggle]`, palette entries and
  Settings → Appearance — font
  size sizes the reading text and
  line height spaces its lines,
  but its face was fixed; now sans
  (the default) is exactly the old
  stack, serif is a system serif
  stack and mono is the code
  monospace stack for transcript,
  thinking and composer text. A
  CSS variable keyed off
  `html[data-reading-font]` is the
  mechanism; code, sidebar, tool
  cards, diff, terminal and
  Settings keep their faces,
  system stacks only with nothing
  downloaded, display only, and
  status says so. Persisted
  locally like the theme,
  validated with sans fallback,
  resolved before first paint.
  Every verb immediate mid-turn
  and beside a permission prompt
  without answering it; bare only
  reports, already-set named,
  refusals unrepeated. The
  round-197 near-black theme and
  composition are preserved — at
  sans the rendering is unchanged.
- **Reading line height landed in
  round 199**:
  `/lineheight [status|compact|
  standard|relaxed|toggle]`, palette
  entries and Settings → Appearance
  — font size sizes the reading
  text and density respaces the
  chrome, but the space between
  lines of a long reply was fixed;
  now standard (the default) is
  exactly the old 1.65 message line
  height and 1.55 code/composer,
  compact is 1.45 and relaxed is
  1.9 for transcript, thinking,
  code and composer lines. CSS
  variables keyed off
  `html[data-line-height]` are the
  mechanism; font sizes, sidebar,
  tool cards, diff, terminal and
  Settings keep their spacing,
  display only, and status says so.
  Persisted locally like the theme,
  validated with standard fallback,
  resolved before first paint.
  Every verb immediate mid-turn and
  beside a permission prompt
  without answering it; bare only
  reports, already-set named,
  refusals unrepeated. The round-197
  near-black theme and composition
  are preserved — at standard the
  rendering is unchanged.
- **Reading font size landed in
  round 198**:
  `/fontsize [status|small|standard|
  large|xlarge|toggle]`, palette
  entries and Settings → Appearance
  — zoom scales the whole interface
  and density only respaces it, so
  reading a long reply larger meant
  enlarging the sidebar and every
  control with it; now standard (the
  default) is exactly the old 14px
  message/composer text and 12.5px
  code, small is 13px, large 15.5px
  and xlarge 17px for transcript,
  thinking, code and composer text.
  CSS variables keyed off
  `html[data-font-size]` are the
  mechanism; sidebar, tool cards,
  diff, terminal and Settings keep
  their sizes, display only, and
  status says so. Persisted locally
  like the theme, validated with
  standard fallback, resolved before
  first paint. Every verb immediate
  mid-turn and beside a permission
  prompt without answering it; bare
  only reports, already-set named,
  refusals unrepeated. The round-197
  near-black theme and composition
  are preserved — at standard the
  rendering is unchanged.
- **Composer autocorrect landed in
  round 195**:
  `/autocorrect [status|system|on|off|
  toggle]`, palette entries and
  Settings → Appearance — spellcheck
  only marks text, but the composer
  had no autocorrect/autocapitalize
  attributes, so a correcting
  platform could silently rewrite an
  identifier before it was sent,
  unlike every editor where
  autocorrect is a setting; now
  system (the default) is exactly
  that old absent-attributes markup,
  on asks for correction and sentence
  capitalisation for prose and off
  asks the platform to leave
  code-heavy prompts as typed.
  Setting/removing the two attributes
  on the composer is the mechanism;
  some platforms ignore them entirely,
  this app never rewrites text itself,
  and status says so. Persisted
  locally like the theme, validated
  with system fallback, resolved
  before first paint. Composer only,
  every verb immediate mid-turn and
  beside a permission prompt without
  answering it; bare only reports,
  already-set named, refusals
  unrepeated.
- **Composer spellcheck landed in
  round 194**:
  `/spellcheck [status|system|on|off|toggle]`,
  palette entries and Settings →
  Appearance — the composer had no
  spellcheck attribute, so squiggles
  under identifiers were a platform
  coin-flip, unlike every editor where
  spellcheck is a setting; now system
  (the default) is exactly that old
  absent attribute, on forces checking
  for prose and off stops squiggles for
  code-heavy prompts. Setting/removing
  the one attribute on the composer is
  the mechanism; the dictionary stays
  the platform's, nothing is corrected,
  and status says so. Persisted locally
  like the theme, validated with system
  fallback, resolved before first paint.
  Composer only, every verb immediate
  mid-turn and beside a permission
  prompt without answering it; bare only
  reports, already-set named, refusals
  unrepeated.
- **Tab size landed in round 193**:
  `/tabsize [status|2|4|8|toggle]`,
  palette entries and Settings →
  Appearance — a tab rendered at the
  browser's fixed 8 columns, so
  tab-indented code (Go, Makefiles)
  sprawled in the transcript, diff and
  tool output, unlike every editor where
  tab width is a setting; now 8 (the
  default) is exactly that old width and
  4 or 2 narrows it on every code
  surface, already-rendered text
  included. One `data-tab-size`
  attribute plus one CSS rule per width
  is the mechanism; the tab characters
  are never rewritten, so Copy and files
  keep real tabs, and status says so.
  Persisted locally like the theme,
  validated with 8 fallback, resolved
  before first paint. Display only,
  every verb immediate mid-turn and
  beside a permission prompt without
  answering it; bare only reports,
  already-set named, refusals
  unrepeated.
- **Line numbers landed in round 192**:
  `/linenumbers [status|on|off|toggle]`,
  palette entries and Settings →
  Appearance — transcript code blocks had
  no numbers (a named line meant counting
  by eye) while the diff pane numbered
  its lines all along, the editor
  convention users expect; now off (the
  default) is exactly that old rendering
  and on shows a gutter beside each
  block, already-rendered and streaming
  blocks included. The gutter sits
  outside the code element, so Copy,
  selection and find never include the
  numbers, and status says so. Persisted
  locally like the theme, validated with
  off fallback, resolved before first
  paint. Display only, every verb
  immediate mid-turn and beside a
  permission prompt without answering
  it; bare only reports, already-set
  named, refusals unrepeated.
- **Send key landed in round 191**:
  `/sendkey [status|enter|ctrl-enter|
  toggle]`, palette entries and Settings
  → Appearance — which key sends a prompt
  was fixed (plain Enter always sent or
  queued), so a stray Enter sent a
  half-written prompt; now enter (the
  default) is exactly that behaviour and
  ctrl-enter makes Enter a new line with
  only Ctrl/Cmd+Enter sending, the
  editor convention familiar from other
  chat/agent tools, with the composer
  hint naming the key in force. One pure
  keydown decision is the mechanism; the
  Send/Queue button, menu picking and
  terminal/find/palette Enter never move,
  an IME composition Enter neither sends
  nor picks, and status says so.
  Persisted locally like the theme,
  validated with enter fallback. Composer
  only, every verb immediate mid-turn
  and beside a permission prompt without
  answering it; bare only reports,
  already-set named, refusals unrepeated.
- **Shell slash landed in round 183**:
  `/shell [status|<command>]` (also
  `report`; palette Run a shell
  command… / Shell status) runs your
  own command locally by the slash
  form people type by reflex, instead
  of sending `/shell git status` to
  the model as a billed prompt — the
  same runner as `!command` since
  round 86, typing is the consent.
  Status reports whether a command
  can run and the limits (non-
  interactive, 120s, 20000 chars per
  stream, not sandboxed), running
  nothing, acting mid-turn as a
  labelled snapshot while a command
  waits with its text kept, exactly
  like `!shell`. Only the exact
  single words are verbs; `-- status`
  runs that word as a command and
  bare refuses with usage.
- **Stop status landed in round 182**:
  `/stop [status]` (also `report`; palette
  Stop status) reports whether a turn is
  running, a stop is already on its way,
  or a `!shell` command with no backend
  stop is the busy thing — stopping
  nothing — instead of reading the Stop
  button by eye or refusing the word.
  Bare `/stop` is unchanged; the mid-turn
  report is a labelled snapshot, queued
  prompts are unaffected, and beside a
  permission prompt status acts and does
  not answer it. Only the exact single
  words are verbs; any other word refuses
  unrepeated.
- **Plan/build status mid-turn landed in
  round 181**: `/plan status` / `/build
  status` (also `report`; palette Plan/Build
  mode status) report that mode against the
  one in force — changing and sending
  nothing — instead of sending the word as a
  billed prompt or refusing to queue beside
  the long turn they were typed during, when
  `/mode` already acted there. Bare switches
  the next turn mid-turn and a prompt queues
  under its mode only (composer selection,
  running turn and queued prompts keep
  theirs); the mid-turn report is a labelled
  snapshot, enforcement stays the backend's,
  and beside a permission prompt a prompt
  form waits while status acts and does not
  answer it. Only the exact single words are
  verbs; `-- status` sends the word itself.
- **Help status mid-turn landed in round 180**:
  `/help status` (also `report`; palette
  Help status, plus Find a command…)
  reports the palette already here — open
  or closed, filter counted never repeated,
  entries shown, built-in/loaded-custom
  counts — opening and running nothing,
  instead of refusing to queue beside the
  long turn it was typed during, when Ctrl+P
  already opened it there. Opening/filtering
  itself acts mid-turn too; the mid-turn
  report is a labelled snapshot, filtering
  runs nothing (picking an entry is still
  the act, with that entry's own guards),
  and beside a permission prompt opening
  waits while status acts and does not
  answer it. Only the exact single words
  are verbs; `-- status` filters by the
  word itself.
- **Search status mid-turn landed in round 179**:
  `/search status` (also `report`; palette
  Search status, plus Search all sessions
  for…) reports the search state already
  here — command answered/unavailable/not
  probed, query counted never repeated,
  results shown with hit count — searching
  and opening nothing, instead of refusing
  to queue beside the long turn it was typed
  during. Searching itself acts mid-turn
  too, read-only; the mid-turn report is a
  labelled snapshot, opening a hit still
  waits because it switches sessions, and
  beside a permission prompt searching waits
  while status acts and does not answer it.
  Only the exact single words are verbs;
  `-- status` searches the word itself.
- **Setup status mid-turn landed in round 178**:
  `/setup status` (also `report`; aliases
  `/wizard` `/onboarding`; palette Setup
  wizard status, plus Run setup wizard)
  reports the setup wizard already here —
  marked done or not (storage unavailable
  not told apart), open or not and at which
  step, what bare `/setup` would open —
  opening nothing, instead of refusing to
  queue beside the long turn it was typed
  during. The mid-turn report is a labelled
  snapshot of that flag/open state; opening
  still waits, in the queue path and the
  shared runner, because its key and folder
  steps act on this session. Status does
  not say whether a key or folder is
  configured and reads no key, and only the
  exact single words are verbs; any other
  argument refuses unrepeated.
- **Update status mid-turn landed in round 177**:
  `/update status` (also `report`, `show` and
  bare; alias `/updates`; palette Update
  status, plus Check for updates) reports the
  last update verdict already cached in this
  session — not checked yet said plainly,
  never dressed as up to date, not-configured
  saying nothing was checked, verdicts
  per-manifest, whether this build can check
  at all unprobed/absent honestly — contacting
  nothing, instead of refusing to queue beside
  the long turn it was typed during. The
  mid-turn report is a labelled snapshot of
  that cached verdict (a check already running
  may replace it); checking still waits, in
  the queue path and the shared runner,
  because it opens Settings and may contact
  the configured manifest. It stays check-only
  — no install verb, nothing downloads or
  installs — and only the exact single words
  are verbs; any other argument refuses
  unrepeated, as do the manifest URL and
  release notes in the toast.
- **Init status mid-turn landed in round 176**:
  `/init status` (also `report`; palette Init
  status, plus Draft starter AGENTS.md) reports
  what bare `/init` would do — the folder, the
  deterministic local scan (no model, no command
  run, no file body copied), create-new only
  (existing AGENTS.md, shadowed CLAUDE.md and
  symlinked AGENTS.md all refuse; no app
  `--force`), the loaded instruction files by
  scope with a project-root file named by
  basename only, and whether this build can
  draft at all (unprobed never claimed) —
  scanning and writing nothing and contacting
  no model, instead of just running it to find
  out. The mid-turn report is a labelled
  snapshot of the loaded listing, which may be
  stale, so the bare scan stays authoritative;
  drafting still waits because it writes into
  the project the running turn is working in,
  and queued prompts are unaffected. Only the
  exact single words are verbs; any other
  argument refuses unrepeated.
- **New session status mid-turn landed in round 175**:
  `/new status` (also `report`, or `/clear
  status`; palette New session status) reports
  what a new session would start with and leave
  behind — the empty session and default title,
  the folder (a picked folder waiting for the
  next session named; the shell's current folder
  not read here, so not named), the
  model/mode/variant selection in force, nothing
  copied (transcript, task list, recorded usage,
  pin/archive state, worktree checkout), this
  session staying untouched with its draft and
  staged images, and whether this build can
  create at all (unprobed never claimed) —
  creating and switching nothing and contacting
  no model, instead of just doing it to find
  out. The mid-turn report is a labelled
  snapshot of the loaded state; creating still
  waits because it switches away from the
  running turn, an open sidebar rename refuses
  creating and is reported, and queued prompts
  stay bound to this session. Only the exact
  single words are verbs, so a session can still
  be titled "status" via `/new -- status`.
- **Edit status mid-turn landed in round 174**:
  `/edit status [prompt <n>]` (also `report`, or
  `/edit prompt <n> status`; palette Edit status)
  reports what Save & re-run would discard for
  that prompt — the stored messages after it
  counted by kind, later prompts included, its
  length and attached images (prompt text never
  repeated; empty replacement allowed only with
  images), the model/mode/variant selection in
  force, staged images staying staged,
  validation-before-discard and what discarding
  does not undo (file edits, commands, recorded
  usage, task list), and whether this build can
  edit at all (unprobed never claimed) — opening
  and changing nothing and contacting no model,
  instead of opening the editor and counting by
  eye. The mid-turn counts are a labelled
  snapshot of the stored history; opening the
  editor still waits because saving starts a
  turn, an open prompt editor is reported and
  not touched, and queued prompts stay bound to
  this session.
- **Retry status mid-turn landed in round 173**:
  `/retry [status]` (also `report`; palette
  Retry status) reports what bare `/retry` would
  discard — the stored messages after the latest
  prompt counted by kind, its length and attached
  images (prompt text never repeated), the
  model/mode/variant selection in force, staged
  images staying staged, validation-before-
  discard and what discarding does not undo
  (file edits, commands, recorded usage, task
  list), and whether this build can regenerate
  at all (unprobed never claimed) — discarding
  nothing and contacting no model, instead of
  just doing it to find out. The mid-turn counts
  are a labelled snapshot of the stored history;
  bare `/retry` still waits because it starts a
  turn, an open prompt editor refuses it, and
  queued prompts stay bound to this session.
- **Rename status mid-turn landed in round 172**:
  `/rename [status|<title>]` (also `report`;
  palette Rename status) reports the loaded
  title, its length of 200, the pin/archive
  state, the organisation-only rules (no sidebar
  reorder, no stale-session inactivity-clock
  reset, messages/task list/usage/project/
  worktree untouched, session stays open) and
  whether this build can rename at all (unprobed
  never claimed) — changing nothing, instead of
  reading the sidebar by eye or just doing it.
  The mid-turn title is a labelled snapshot as
  loaded; a title renames mid-turn too because
  this session stays open, and queued prompts
  stay bound to it.
- **Organise status mid-turn landed in round 171**:
  `/pin|unpin|archive|unarchive [status]` (also
  `report`; palette Pin/archive status) reports
  the loaded pin/archive state and what the bare
  verb would do — pinning unarchives, archiving
  unpins and switches to the next session
  (named), loaded counts, and whether this build
  can organise at all (unprobed never claimed) —
  changing nothing, instead of reading sidebar
  badges by eye or just doing it. The mid-turn
  state is a labelled snapshot as loaded; bare
  pin/unpin/unarchive act mid-turn too because
  this session stays open, archiving itself waits
  because it switches away, and queued prompts
  stay bound to this session.
- **Delete status mid-turn landed in round 170**:
  `/delete [status]` (also `report`; palette
  Delete status) reports what a delete would
  remove — stored message/prompt counts, task
  list and recorded usage going too (usage not
  counted), draft and staged images dropped,
  project files untouched, worktree staying on
  disk, the next session that would open, and
  whether this build can delete at all (unprobed
  never claimed) — opening no confirm and
  deleting nothing, instead of opening the
  destructive confirm to find out. The mid-turn
  counts are a labelled snapshot of the stored
  history at that moment; deleting itself still
  asks first and waits, because it would pull
  the session out from under the running turn,
  and queued prompts stay bound to it.
- **Fork status mid-turn landed in round 169**:
  `/fork [status|title|prompt <n> [title]]` (also
  `report`; palette Fork status) reports what a
  fork would copy — stored message/prompt counts,
  task-list and usage rules, pin/archive not
  inherited, worktree sharing, and whether this
  build can fork at all (unprobed never claimed) —
  creating and opening nothing, instead of forking
  to find out. The mid-turn counts are a labelled
  snapshot of the stored history at that moment;
  forking itself waits, because it opens the
  branch, and queued prompts are copied nowhere
  and stay bound to the original.
- **Compact preview mid-turn landed in round 168**:
  `/compact [preview|status|report] [keep <n>]`
  (palette Compact preview) reports the exact
  dry-run counts — messages/tokens before and
  after, the verbatim tail — changing nothing,
  instead of waiting for a long turn to finish to
  ask how much a compaction would fold away. The
  mid-turn counts are a labelled snapshot of the
  stored history at that moment; applying itself
  waits, because it rewrites that history, and
  queued prompts are in no count.
- **Memory status mid-turn landed in round 167**:
  `/remember [status|note]` (also `report`;
  palette Memory status) reports the memory files
  in the listing already loaded — scopes,
  characters, truncation — writing nothing,
  reading nothing from disk, claiming no count
  when unloaded, and never repeating note text,
  previews or paths, instead of opening Settings
  to find out. Status acts immediately mid-turn;
  saving itself waits, because a note saved then
  could not join the running turn's already-built
  context, and queued prompts are saved nowhere.
- **Export status mid-turn landed in round 166**:
  `/export [status|markdown|json]` (also `report`;
  palette Export status) reports the open session and
  the export route already known — native dialog,
  DEMO/older-shell download, or unprobed, never
  claimed — writing nothing, fetching no messages
  and claiming no count, instead of exporting to
  find out. Status acts immediately mid-turn;
  exporting itself waits, because it would capture
  the stored transcript while the reply is still
  streaming, and queued prompts are in no export.
- **Resume by typing landed in round 116**: `/resume
  [title-or-id]` (and `/sessions [title-or-id]`) switch
  to a listed session by typing its name — exact id/
  title, unique id prefix or unique title/project match
  — instead of refusing the words (round 104) and forcing
  sidebar/search/palette hunting for a name you know.
  Bare still opens session search; message bodies stay
  `/search`'s job, ambiguous names list their matches,
  unknown ones refuse unrepeated, and an archived
  session resumes still archived.
- **Named new session landed in round 115**: `/new
  [title]` (alias `/clear [title]`) opens an empty session
  already named instead of refusing the words (round 104)
  and forcing create-then-rename in the sidebar — the
  familiar start-and-name-it flow, matching `boc chat
  --title`. Validated like core (trimmed, one line, 200
  characters max, refused not truncated; invalid creates
  nothing), bare `/new` stays untitled, and it is only a
  title: no prompt is sent.
- **Export format by typing landed in round 114**:
  `/export [markdown|json]` writes the restorable JSON
  envelope from the composer (palette both; button stays
  Markdown) instead of the app hardcoding Markdown while
  the backend already accepted a format — a backup no
  longer means dropping to the CLI. Unknown formats refuse
  unrepeated; the DEMO/older-shell download fallback keeps
  the core envelope shape but cannot carry pin/archive
  state, and says so.
- **Search by typing landed in round 113**: `/search
  [text]` runs the sidebar full-text search from the
  composer (bare focuses the box, old query selected)
  instead of going to the model — cross-session search was
  the sidebar box and a palette entry only, while `/find`
  already covered in-session. One shared opener unhides
  the sidebar first for `/search`, `/sessions`, Ctrl+O,
  Ctrl+Shift+F and the palette (the last two focused a
  hidden input; on narrow windows even `/sessions` did).
  Scope stated honestly: titles/project paths/messages,
  archived included, 50-hit cap, ANDed substring terms
  with quoted phrases; the text is query, never flags.
- **Model by typing landed in round 112**: `/model
  [name|id]` (and `/models [name|id]`) pick a listed model
  by typing it — exact id/name or a unique match — instead
  of only the footer picker/palette search, with bare
  `/models` still opening the picker. It fetches nothing
  and checks no key (a missing key surfaces on send);
  ambiguous names list their matches, unknown ones refuse
  unrepeated (pasted-key rule), add-a-key placeholders are
  not models, and switching to Experiential Labs resets
  minimal/medium reasoning to Default in the same toast.
- **Tasks by typing landed in round 111**: `/tasks
  [show|hide]` (alias `/todos`) shows/hides the task panel
  from the composer instead of going to the model — it was
  a button and a palette entry only. Bare toggles, explicit
  show/hide report progress, showing uncollapses; display
  only, because the list is agent-maintained and read-only
  here (`/tasks add …` refuses and names `todo_write`).
- **Settings by section landed in round 110**:
  `/settings [section]` opens Settings scrolled to one of
  its eleven headings (aliases land where users mean:
  `memory`/`skills`/`hooks` → project context, `rules` →
  permission rules) and `/permissions` is the direct name
  for the permission rules, instead of `/settings`
  refusing every argument and `/permissions` going to the
  model. Opening a section only scrolls and says so;
  unknown sections refuse unrepeated (pasted-key rule).
- **Language by typing landed in round 109**: `/language
  [en|ar]` (alias `/lang`, `العربية` accepted) switches the
  chrome English ↔ Arabic RTL through the same `applyLocale`
  as Settings, instead of going to the model as a prompt.
  No argument reports instead of toggling; only those two
  languages exist and others refuse by name; content stays
  untranslated, code/diff/terminal stay LTR.
- **Connect by typing landed in round 107**: `/connect
  [provider]` opens Settings focused on that provider's key
  field (`custom` → endpoint form, `mcp` → MCP catalog)
  instead of going to the model as a prompt. Opening the
  field connects nothing — saving the key (keyring) or the
  env var does — and an unrecognised argument refuses
  without being repeated, in case it was a pasted key.
- **Stop by typing landed in round 103**: `/stop` stops the
  running turn from the composer — the one built-in that acts
  immediately mid-turn instead of refusing to queue (every
  other built-in waits; telling stop to wait for the turn it
  ends would be nonsense). Same handler as Stop/Esc/palette,
  queued prompts held, no arguments, custom `/stop` wins.
- **Pin/archive by typing landed in round 101**:
  `/pin` `/unpin` `/archive` `/unarchive` organise the
  current session from the composer (palette labels follow
  its state) instead of sending the words to the model.
  Explicit set, never toggle — `/pin` twice does not unpin;
  the sidebar buttons still toggle any session. `/archive`
  waits for a running turn because it switches sessions.
- **Per-message Copy landed in round 98**: every message
  with text carries Copy on hover/keyboard focus — reply as
  raw Markdown (reasoning excluded), prompt exactly as
  typed (images excluded) — instead of `/copy` reaching
  only the last reply. Empty/streaming/reasoning-only
  bubbles offer none until text finalizes.
- **Jump-to-latest landed in round 97**: scrolling up to
  read during a turn is never overridden (activity updates
  and assistant messages used to force-scroll); new
  activity below is announced by a pill over the
  transcript, one click back to the bottom. Sending your
  own prompt still jumps to it.
- **Per-session drafts landed in round 96**: unsent composer
  text and staged images stay with their session across a
  switch (sidebar *draft* badge on the others), instead of
  following you into whichever session you opened next.
  In-memory only — never stored, gone on restart.
- **Find-in-session landed in round 95**: Ctrl+F (or
  `/find [text]`) highlights literal, case-insensitive
  matches in the open transcript and steps through them,
  opening collapsed tool/reasoning sections as needed;
  Ctrl+Shift+F / Ctrl+O remain the cross-session search.
  The two scopes are labelled as such in the UI.
- **Tool-details toggle landed in round 94**: `/details`
  expands/collapses every tool card's arguments+output at
  once (persisted display preference, new cards start that
  way; a per-card click still overrides just that card, and
  a result update keeps the card's own state). Auditing a
  turn no longer means opening each card by hand.
- **Reflex slash actions landed in round 93**: `/retry`
  `/fork [title]` `/rename <title>` `/usage` `/cost`
  `/theme [system|light|dark]` `/copy` — handlers that
  existed behind buttons/palette/sidebar but were sent to
  the model when typed. Same handlers, strict argument
  refusals, custom commands keep precedence, `/copy` is
  raw Markdown without reasoning.
- **Manual `/compact` landed in round 92**: it used to only
  explain that compaction is automatic. Now it previews exact
  message/token counts, confirms, and replaces older history
  with an offline extractive summary (system + 6 recent
  verbatim, no model contacted); a summary that would not
  shrink the context is refused. `boc sessions compact-history`
  is the same call headlessly, distinct from the disk-reclaiming
  `boc sessions compact`.
- **Prompt queue landed in round 91**: the composer no longer
  locks while a turn runs — Send becomes Queue, Enter queues the
  next prompt in a panel above the composer, and queued prompts
  send one by one after a clean finish (held, not auto-sent,
  after a stop or failure). Typing ahead while the agent works
  is the familiar flow; the held-after-stop rule is ours.
- **Stop-a-turn landed in round 90**: the familiar interrupt
  gesture was missing entirely — a running turn locked the
  composer with no way out but the step cap. Now a Stop button
  beside Send while a turn runs, Esc stops last in its
  hierarchy (dialog → diff → terminal → stop), the permission
  modal carries Stop turn (Esc still cannot dismiss it), and
  the CLI's Ctrl+C pulls the same core cancel token (exit 130).
  A stopped turn says Stopped, not Error.
- **Slash autocomplete landed in round 89**: typing `/`
  at the start of the composer lists built-ins and custom
  Markdown commands together (description/hint/mode/source),
  filtered by name; Enter/Tab fills the composer, never
  runs it. `//` stays the literal escape.
- **Prompt history landed in round 88**: ↑/↓ in the composer
  recall submitted prompts like a shell (caret on the
  first/last line only, so multiline editing is untouched;
  ↓ past the newest restores the unsent draft). In-memory
  only — never stored, since a prompt can contain a secret.
- **`/thinking` landed in round 87**: reasoning text is
  kept on the stored assistant message and shown collapsed
  above the reply (live blocks fold when the step ends);
  `/thinking` toggles visibility, display only. It is never
  sent back to the provider.
- **`!shell` landed in round 86**: `!command` in the composer
  runs the user's own command in the project folder and
  stores the labelled output in the session (non-interactive,
  capped, timed; the terminal panel stays the interactive
  surface), `!!text` escapes to a literal prompt, and
  `boc run` is the same runner scriptable.
- **`/init` landed in round 85** (the follow-up this audit
  pointed at): `/init` in the composer and `boc init` draft a
  starter AGENTS.md from a deterministic local scan in core —
  no model, every command naming its source manifest,
  create-new only. It is deliberately not a model-written
  analysis like OpenCode's; the draft says so and asks the
  user to edit and verify.
- **Permission prompt is a modal that needs an answer** (no Esc
  dismiss) — stricter than a TUI prompt, on purpose.
- **Arabic RTL, light theme, one-click MCP catalog, worktree
  sessions, usage panel** — our own additions, kept prominent;
  familiarity is about not getting lost, not about hiding what
  this app does differently.
- **Branding**: own name (still undecided), own `</>` mark, own
  colours/type. Layout familiarity only.

## Verification

- `tests/ui/design-audit.test.mjs` (new): composer-footer layout,
  sidebar order, documented chords, built-in slash set + custom
  precedence + honest `/compact`, leader-key rationale present.
- `scripts/check-ui.mjs`: DEMO chat scene asserts the new
  placeholder/hint and footer order in the rendered DOM.
- All DEMO UI scenes regenerated (`scripts/screenshots.mjs`) —
  mock data, DEMO-labelled as before; the layout change touches
  every scene. CLI-output screenshots were not affected.

## Round 218 question modal

The question form reuses the round-197 near-black modal
surface and existing tokens only (plain option rows,
hairline borders, one accent on Submit/focus) — no new
colour, gradient, glass or emoji. DEMO scene
`?scene=question` is labelled in-app and in the staged
question text; screenshot `docs/screenshots/question.png`
inspected at 1280×820. The round-197 design remains
preserved pending Nibal's screenshot approval.

## Round 219 agent picker

The Agent picker sits in the composer footer beside
the Plan/Build toggle, reusing the reasoning picker's
label+select shape and existing tokens only — no new
colour, gradient, glass or emoji, black sidebar and
one accent unchanged. DEMO scene `?scene=agent` is
labelled in-app and in the mock agent description;
screenshot `docs/screenshots/agent-picker.png`
inspected at 1280×820 (picker shows `reviewer`, model
picker switched to its listed model). The round-197
design remains preserved pending Nibal's screenshot
approval.

## Round 220 agent mention

The `@` menu lists agents first (name, an `agent`
kind label in the existing accent, description),
then files, in the existing menu surface — no new
colour, gradient, glass or emoji, black sidebar and
one accent unchanged. Outcome chips reuse the
`@file` chip shape (completed green / failed red
status text from existing tokens). The menu stays
closed while a permission/question prompt waits and
picking only inserts text. DEMO scene
`?scene=agent-mention` is labelled in-app and in the
mock agent descriptions; screenshot
`docs/screenshots/agent-mention.png` inspected at
1280×820 (sent `@scout` message with outcome chips,
menu open over agents then files). The round-197
design remains preserved pending Nibal's screenshot
approval.

## Round 221 JSON agents + colour dot

The agent `color:` renders as an 8px dot beside
the picker select and in `@` menu agent rows —
the one place a user-chosen colour enters the
near-black design, and only after core
normalization plus UI re-validation
(`agentColorCss`: `#rrggbb` or a theme name mapped
to existing tokens; raw config text never reaches
a style). No new surface, gradient, glass or
emoji; black sidebar and one accent unchanged.
DEMO scene `?scene=agent-json` is labelled in-app
and in the mock descriptions (project-JSON
reviewer with an amber dot, global scout/docs
dots in the menu); screenshot
`docs/screenshots/agent-json.png` inspected at
1280×820. The round-197 design remains preserved
pending Nibal's screenshot approval.

## Round 222 formatters in Project context

Formatter state joins the existing Settings →
Project context list as ordinary context rows
(summary row + configured/custom/disabled
entries; untouched built-ins counted, not
listed) — no new surface, colour, gradient,
glass or emoji; black sidebar and one accent
unchanged, near-black design preserved. The
count badge gains "formatters on/off"; the
heading names formatters in EN and AR. DEMO
scene `?scene=formatters` is labelled in-app
(enabled by user config, biome disabled by the
project, custom deno-markdown, environment key
names only); screenshot
`docs/screenshots/formatters.png` inspected at
1280×820. The round-197 design remains
preserved pending Nibal's screenshot approval.

## Round 223 MCP resources/prompts on the server card

The connected MCP card gains one catalog line
("Resources + prompts are also available to the
agent as catalog tools", variants per capability)
inside the existing state text — no new surface,
colour, gradient, glass or emoji; black sidebar
and one accent unchanged, near-black design
preserved. DEMO scene `?scene=mcp-resources`
filters the catalog to the connected mock
Filesystem server and labels the line simulated;
screenshot `docs/screenshots/mcp-resources.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 224 small model in Project context

The Settings → Project context listing gains one
"small model: …" row in the existing row style
(name, description, meta, warnings) plus a
"small model on" count-line bit — no new surface,
colour, gradient, glass or emoji; black sidebar
and one accent unchanged, near-black design
preserved. DEMO scene `?scene=small-model`
scrolls to the mock row (configured from user
config, project attempt ignored, labelled);
screenshot `docs/screenshots/small-model.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 225 built-in override in picker/@menu

No new surface: the agent picker's Default option
names the build override ("Default (build
override)", or "build disabled"), its title lists
build/plan overrides with source, the Default
toast states them, overrides are not picker
entries, and the @ menu's `@task` entry carries
the task override's description/colour (absent
when disabled/hidden). Existing row/menu styles
only — no new colour, gradient, glass or emoji;
black sidebar and one accent unchanged, near-black
design preserved. DEMO scene
`?scene=agent-override` stages picker + toast +
@ menu over mock overrides, labelled;
screenshot `docs/screenshots/agent-override.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 226 merged config in Settings/picker

No new surface: Settings → Project context
gains one merged-config row in the existing
row style (default model + source, trusted
providers with header names only, trusted MCP
servers, project-ignored warning) and the
count line gains a "merged config on" bit; the
model picker gains config-only/trusted
provider groups and pre-selects the merged
default when no saved selection exists.
Existing styles only — no new colour,
gradient, glass or emoji; black sidebar and
one accent unchanged, near-black design
preserved. DEMO scene `?scene=merged-config`
scrolls to the mock row, labelled; screenshot
`docs/screenshots/merged-config.png` inspected
at 1280×820. The round-197 design remains
preserved pending Nibal's screenshot approval.

## Round 227 provider lists in Settings

No new surface: the existing merged-config row
in Settings → Project context now also states
disabled providers, allowlist state, project
tighten-only wording, and trusted MCP header
names + timeout. Existing row styles only — no
new colour, gradient, glass or emoji; black
sidebar and one accent unchanged, near-black
design preserved. DEMO scene
`?scene=provider-lists` scrolls to the mock row
(disabled legacy-provider, no allowlist — an
allowlist would contradict the mock picker),
labelled; screenshot
`docs/screenshots/provider-lists.png` inspected
at 1280×820. The round-197 design remains
preserved pending Nibal's screenshot approval.

## Round 228 config permission in Settings

No new surface: the existing merged-config row
in Settings → Project context now also states
config permission layers (source, rule count,
tools, may-loosen/tighten-only), that project
config can tighten permission, that layers
apply per turn over persisted rules with deny
refusing under `--yes`, and that patterns are
not shown. Existing row styles only — no new
colour, gradient, glass or emoji; black
sidebar and one accent unchanged, near-black
design preserved. DEMO scene
`?scene=config-permission` scrolls to the mock
row (global may-loosen + project tighten-only
layers), labelled; screenshot
`docs/screenshots/config-permission.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 229 default_agent in the agent picker

No new surface: the existing agent picker
now labels its first option
`Default (<name>)` when a configured
`default_agent` resolves, and offers an
explicit Build option as the opt-out;
Settings → Project context's merged row
names the default and its source. Existing
picker/row styles only — no new colour,
gradient, glass or emoji; black sidebar and
one accent unchanged, near-black design
preserved. DEMO scene `?scene=agent-default`
stages picker Default (reviewer) with the
rule stated in the toast, labelled;
screenshot `docs/screenshots/agent-default.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 230 agent variant/options in the picker

No new surface: the existing agent picker
toast and turn note now also name the agent's
variant and allowlisted option names (never
values) when it carries them. Existing
picker/toast styles only — no new colour,
gradient, glass or emoji; black sidebar and
one accent unchanged, near-black design
preserved. DEMO scene `?scene=agent-variant`
stages the picker on the DEMO reviewer
(variant high, options
top_k/reasoning_effort/verbosity), labelled;
screenshot `docs/screenshots/agent-variant.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 231 JSON-config commands in Settings

No new surface: the existing Custom commands
list now also shows JSON-config commands with
their source label (`project (opencode.json)`,
`global (opencode)`) and, when a command asks
for a custom agent, `agent: <name> (not
applied)` plus its warning in the existing
warning style; the section intro and source
hint name the new locations. Existing
row/meta/warning styles only — no new colour,
gradient, glass or emoji; black sidebar and
one accent unchanged, near-black design
preserved. DEMO scene `?scene=commands-json`
stages a project-JSON `/test` command,
labelled; screenshot
`docs/screenshots/commands-json.png` inspected
at 1280×820. The round-197 design remains
preserved pending Nibal's screenshot approval.

## Round 232 configured instructions in Settings

No new surface: Settings → Project context
lists configured instruction files beside the
`AGENTS.md` chain (`configured instructions`
row, path/chars/`from <layer>` meta) and the
merged-config row now also states the
instructions layers, entries, project
confinement and that URL entries are not
fetched. Existing row/meta/warning styles
only — no new colour, gradient, glass or
emoji; black sidebar and one accent unchanged,
near-black design preserved. DEMO
`?scene=merged-config` stages a configured
`CONTRIBUTING.md` plus global/project
instructions layers, labelled; screenshot
`docs/screenshots/instructions-config.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 233 compaction settings in Settings

No new surface: the merged-config row in
Settings → Project context now also states
the effective compaction settings
(`compaction: auto … (from …), prune …,
reserved … — project config cannot set
compaction`), and the context-compacted
divider gained a prune clause ("N old tool
outputs pruned") in the existing detail style
so a prune-only turn never claims messages
were summarized. Existing row/meta/warning
and divider styles only — no new colour,
gradient, glass or emoji; black sidebar and
one accent unchanged, near-black design
preserved. DEMO `?scene=merged-config` stages
auto on (global), prune on (user), reserved
20000 (global), labelled; screenshot
`docs/screenshots/compaction-config.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 234 snapshots setting in Settings

No new surface: the merged-config row in
Settings → Project context now also states
the effective snapshots setting
(`snapshots: off (from user) — new edits
are not captured for undo — project config
cannot set snapshots`). Existing row/meta/
warning styles only — no new colour,
gradient, glass or emoji; black sidebar and
one accent unchanged, near-black design
preserved. DEMO `?scene=merged-config`
stages capture off from user config,
labelled; screenshot
`docs/screenshots/snapshots-config.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 235 tool_output limits in Settings

No new surface: the merged-config row in
Settings → Project context now also states
the effective tool-output limits
(`tool_output: max_lines 500 (from project
(opencode.json)), max_bytes 102400 (from
user) — project config may only lower
tool_output limits; full output is not
saved`). Existing row/meta/warning styles
only — no new colour, gradient, glass or
emoji; black sidebar and one accent
unchanged, near-black design preserved.
DEMO `?scene=merged-config` stages a
project-lowered `max_lines` and a user
`max_bytes`, labelled; screenshot
`docs/screenshots/tool-output-config.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 236 shell setting in Settings

No new surface: the merged-config row in
Settings → Project context now also states
the effective shell (`shell: pwsh (from
user) — runs the bash tool, !shell and new
terminal tabs — project config cannot set
shell`). Existing row/meta/warning styles
only — no new colour, gradient, glass or
emoji; black sidebar and one accent
unchanged, near-black design preserved.
DEMO `?scene=merged-config` stages pwsh
from user config, labelled; screenshot
`docs/screenshots/shell-config.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's
screenshot approval.

## Round 237 tools entries in Settings

No new surface: the merged-config row in
Settings → Project context now also states
the effective top-level tools entries
(`tools: bash=false (from user),
search=false (from project
(opencode.json)) — disabled tools are
removed from the turn — project config may
only disable tools`). Existing row/meta/
warning styles only — no new colour,
gradient, glass or emoji; black sidebar and
one accent unchanged, near-black design
preserved. DEMO `?scene=merged-config`
stages bash disabled by user config and
search disabled by project config, labelled;
screenshot
`docs/screenshots/tools-config.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 238 watcher entries in Settings

No new surface: the merged-config row in
Settings → Project context now also states
the effective watcher.ignore entries
(`watcher.ignore: dist/** (from user),
*.log (from project (opencode.json)) —
prunes search and the @ file list — project
config may add watcher patterns — explicit
reads still work, no file watcher`).
Existing row/meta/warning styles only — no
new colour, gradient, glass or emoji; black
sidebar and one accent unchanged, near-black
design preserved. DEMO
`?scene=merged-config` stages dist/** from
user config and *.log from project config,
labelled; screenshot
`docs/screenshots/watcher-config.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's
screenshot approval.

## Round 239 update mode in Settings

No new surface: the merged-config row in
Settings → Project context now also states
the effective update mode (`update: auto
(from global (opencode)) — checks +
notifies only, no automatic install —
project config cannot set update`), and the
Updates verdict shows the mode + source with
a `disabled by config` badge state. Existing
row/meta/badge styles only — no new colour,
gradient, glass or emoji; black sidebar and
one accent unchanged, near-black design
preserved. DEMO `?scene=merged-config`
stages auto from global config, labelled;
screenshot
`docs/screenshots/update-config.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's
screenshot approval.

## Round 240 policies in Settings

No new surface: the merged-config row in
Settings → Project context now also states
the effective policies (`policies:
provider.use deny×1, tool.use deny×1 (from
global (opencode)) — broader config
overrides project allows — deny
hard-refuses, never prompts`), counts only,
resource patterns never shown. Existing
row/meta styles only — no new colour,
gradient, glass or emoji; black sidebar and
one accent unchanged, near-black design
preserved. DEMO `?scene=merged-config`
stages two global denies, labelled, and
enforces nothing; screenshot
`docs/screenshots/policies-config.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's
screenshot approval.

## Round 241 doom_loop in Settings

No new surface: the merged-config row in
Settings → Project context now names
`doom_loop` in the DEMO global
config-permission layer (`4 rule(s) for bash,
web_fetch, doom_loop; may loosen`) and states
`doom_loop gates a third identical tool call
(default ask)` plus `a project allow cannot
switch it off`; the DEMO default permission
rules gain `doom_loop: ask` (and the missing
`question: allow`, mirroring core defaults).
Existing row/meta styles only — no new colour,
gradient, glass or emoji; black sidebar and
one accent unchanged, near-black design
preserved. DEMO `?scene=config-permission`
stages the layer, labelled, and gates nothing;
screenshot
`docs/screenshots/doom-loop-config.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's
screenshot approval.

## Round 242 command agent/subtask in Settings

No new surface: Settings → Custom commands rows
now state `agent: reviewer · subtask: false
(current session)` / `agent: scout · subtask:
read-only child` in the existing meta style, the
section intro names `agent: plan|build|<custom>`
and `subtask: true|false`, and turn toasts name
the command agent and its shape (primary vs
read-only child) plus `(command agent, …)` on the
agent note. Existing row/meta styles only — no
new colour, gradient, glass or emoji; black
sidebar and one accent unchanged, near-black
design preserved. DEMO `?scene=commands-agent`
stages /audit + /deep, labelled, and runs
nothing; screenshot
`docs/screenshots/commands-agent.png` inspected
at 1280×820. The round-197 design remains
preserved pending Nibal's screenshot approval.

## Round 243 apply_patch tool card

No new surface: the existing tool card renders
`apply_patch` with a summary naming the files it
touches (header paths only, never the patch body
in the collapsed line), the expanded body shows
arguments/output in the existing mono sections,
and undo/diff refresh fires on its result like
write/edit. Existing card/badge styles only — no
new colour, gradient, glass or emoji; black
sidebar and one accent unchanged, near-black
design preserved. DEMO `?scene=apply-patch`
stages an expanded two-file patch card, labelled,
and writes nothing; screenshot
`docs/screenshots/apply-patch.png` inspected at
1280×820. The round-197 design remains preserved
pending Nibal's screenshot approval.

## Round 244 Explore/Scout mention menu

No new surface: the existing `@` menu lists the
built-in `@task`/`@explore`/`@scout` agents first
(override description/colour when defined, absent
when an override disables/hides them), with the
existing agent kind label and colour dot; outcome
chips and the permission modal are the existing
ones (a forwarded web ask shows the exact
URL/query). Existing row/badge styles only — no
new colour, gradient, glass or emoji; black
sidebar and one accent unchanged, near-black
design preserved. DEMO `?scene=agent-mention`
stages a sent `@scout` message with chips and the
menu open on `@explore`, labelled, and runs
nothing; screenshot
`docs/screenshots/explore-scout.png` inspected at
1280×820. The round-197 design remains preserved
pending Nibal's screenshot approval.

## Round 245 General mention menu

No new surface: the existing `@` menu lists
`@general` beside `@task`/`@explore`/`@scout`
(override description/colour when defined, absent
when an override disables/hides it), described as
"Built-in full-access subagent (gated edit/bash,
Build only)" so the access level is stated before
invoking; outcome chips, the task card note and
the permission modal are the existing ones (a
forwarded mutation ask shows the exact
path/command). Existing row/badge styles only —
no new colour, gradient, glass or emoji; black
sidebar and one accent unchanged, near-black
design preserved. DEMO `?scene=agent-mention`
stages the menu open over the built-ins, labelled,
and runs nothing; screenshot
`docs/screenshots/general.png` inspected at
1280×820. The round-197 design remains preserved
pending Nibal's screenshot approval.

## Round 246 child-session bar

One new surface: a slim bar above the task panel
in the existing column/border language (top
border, 12.5px text, pill chips on the panel
variable, accent only for hover/current — no new
colour, gradient, glass or emoji; black sidebar
and one accent unchanged, near-black design
preserved). A parent lists its children as
`@agent title` chips in run order with a DEMO
badge in DEMO; a child shows `@agent n of total`,
Back to parent / Previous / Next / Fork to
continue chips and the inspect-only note in muted
text. The sidebar session meta gains a plain
`N children` count before the model name so it
survives truncation. Chips wrap on narrow widths;
labels come from the i18n dictionary (English +
Arabic). DEMO `?scene=child-sessions` stages the
parent with both DEMO children listed, labelled,
and runs nothing; screenshot
`docs/screenshots/child-sessions.png` inspected at
1280×820. The round-197 design remains preserved
pending Nibal's screenshot approval.

## Round 247 MCP prompt slash menu

No new surface: a connected server's prompts join
the existing slash menu, palette and Settings
custom-commands list as `/<server>:<prompt>
<required> [optional]` rows in the existing
mention-item/command-row language, source stated
as `MCP prompt` (DEMO: `MCP prompt (DEMO)`) so a
server-supplied command is never mistaken for a
file the user wrote — no new colour, gradient,
glass or emoji; black sidebar and one accent
unchanged, near-black design preserved. Picking
one fills the composer and never runs, exactly
like a custom command. DEMO `?scene=mcp-prompt`
stages the menu open over `/filesystem:` with the
invocation stored as typed above it, labelled,
and contacts nothing; screenshot
`docs/screenshots/mcp-prompt.png` inspected at
1280×820. The round-197 design remains preserved
pending Nibal's screenshot approval.

## Round 248 MCP resource @ menu

No new surface: a connected server's resources join
the existing `@` mention menu (agents, then MCP
resources, then project files) as
`@<server>:<uri>` rows in the existing mention-item
language, kind stated as `MCP resource` with the
resource name/description beside it so a
server-supplied entry is never mistaken for a
project file — no new colour, gradient, glass or
emoji; black sidebar and one accent unchanged,
near-black design preserved. Picking one fills the
composer and never fetches, exactly like a file
mention; the outcome chip under the sent message
reports the attach. DEMO `?scene=mcp-resource-attach`
stages the menu open over `@filesystem:` with the
sent mention and chip above it, labelled, and
contacts nothing; screenshot
`docs/screenshots/mcp-resource-attach.png` inspected
at 1280×820. The round-197 design remains preserved
pending Nibal's screenshot approval.

## Round 249 MCP resource template @ menu

No new surface: a connected server's resource
templates join the existing `@` mention menu
(agents, then MCP resources, then MCP resource
templates, then project files) as
`@<server>:<uriTemplate>` rows in the existing
mention-item language, kind stated as
`MCP resource template` with the template name
and its fill-in variables (`fill in {id}`) beside
it so a template is never mistaken for a ready
resource or a project file — no new colour,
gradient, glass or emoji; black sidebar and one
accent unchanged, near-black design preserved.
Picking one fills the composer with the template
and selects its first `{…}` placeholder so typing
replaces it with the value; it never fetches.
DEMO `?scene=mcp-resource-attach` stages the menu
open over `@filesystem:` with a listed-resource
mention and an expanded-template mention
(`@filesystem:memo://two`) above it, labelled,
and contacts nothing; screenshot
`docs/screenshots/mcp-resource-template.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 250 MCP completion menu

No new surface: completion suggestions for an MCP
prompt argument or resource-template variable join
the existing mention menu as plain rows in the
existing mention-item language, kind stated as
`MCP completion` with the server, reference and
argument beside the suggested value so a suggestion
is never mistaken for a file, agent or ready
resource — no new colour, gradient, glass or emoji;
black sidebar and one accent unchanged, near-black
design preserved. Picking one only fills the
composer (quoted if a prompt value has spaces); it
never runs, reads or sends. DEMO
`?scene=mcp-completion` stages the menu open over
`/filesystem:summarize src/main.rs per` with
`performance`/`perf-tests` suggested, labelled,
and contacts nothing; screenshot
`docs/screenshots/mcp-completion.png` inspected at
1280×820. The round-197 design remains preserved
pending Nibal's screenshot approval.

## Round 251 MCP subscribe card note

No new surface: the connected server's existing
catalog card gains one plain sentence in the same
state-line language when `resources.subscribe` is
advertised — subscriptions named, the CLI watch
verb (`boc mcp subscribe <id> <uri>`) given, and
the missing desktop subscribe button stated rather
than implied — no new colour, gradient, glass or
emoji; black sidebar and one accent unchanged,
near-black design preserved. DEMO
`?scene=mcp-subscribe` stages the catalog filtered
to the connected filesystem server with that note
on its card, labelled, and contacts nothing;
screenshot `docs/screenshots/mcp-subscribe.png`
inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 252 desktop MCP subscribe card

Same card, same language: each listed resource on a
connected, subscription-advertising server gets one
plain row — mono URI, a watching badge when
subscribed, and a Subscribe/Unsubscribe button in the
existing button style; notification lines render in
small mono under the rows. No new colour, gradient,
glass or emoji; black sidebar and one accent
unchanged, near-black design preserved. Delivery is
stated in the card's existing state sentence
(stdio-idle vs http-reply-only piggyback), and a
typed URI is pointed at `boc mcp subscribe` rather
than given a desktop input. DEMO
`?scene=mcp-subscribe` stages the card already
watching `memo://parser-notes` with one simulated
watched update on it, labelled, and contacts
nothing; screenshot
`docs/screenshots/mcp-subscribe.png` inspected at
1280×820. The round-197 design remains preserved
pending Nibal's screenshot approval.

## Round 253 desktop installed MCP cards

Same modal, same card, same language: an installed
non-catalog server renders as an ordinary MCP card
with one added source badge (`installed · global
(opencode)`, `installed · mcp.json`) beside the
connected/signed-in badge, in the existing badge
style. Disabled and problem entries reuse the
existing state sentences (dot / error dot) and offer
no Connect button — the disabled sentence names
`boc mcp enable <id>`, the problem sentence names
the structural problem. No new colour, gradient,
glass or emoji; black sidebar and one accent
unchanged, near-black design preserved. DEMO
`?scene=mcp-installed` stages the trusted-layer
`acme-notes` card connected (simulated) beside a
legacy-SSE problem card, labelled, and contacts
nothing; screenshot
`docs/screenshots/mcp-installed.png` inspected at
1280×820. The round-197 design remains preserved
pending Nibal's screenshot approval.

## Round 254 HTTP idle-stream delivery copy

No new surface: the existing subscription card
sentence gains the third delivery state. An open
idle GET stream reads "streamable HTTP idle GET
stream is open — notifications arrive while idle";
a refusal reads "the server did not open an idle
GET stream — only notifications that piggyback on
a reply are shown", beside the existing stdio
sentence. Same modal, card, badges and button
style; no new colour, gradient, glass or emoji;
black sidebar and one accent unchanged, near-black
design preserved. DEMO `?scene=mcp-subscribe`
stages the watching card (simulated, labelled,
contacts nothing) with the idle-stream copy in the
scene message; screenshot
`docs/screenshots/mcp-subscribe.png` regenerated
and inspected at 1280×820. The round-197 design
remains preserved pending Nibal's screenshot
approval.

## Round 255 installed OAuth card

No new surface: the installed-server card gains the not-signed-in state catalog OAuth cards already had. An installed custom OAuth server reads "Installed from <source>, not signed in. Connect opens browser OAuth sign-in, then exposes its tools in desktop turns" with a primary **Sign in & connect** button; a Bearer-configured entry stays plain installed (no sign-in promised that will not happen), pending sign-in reuses the waiting state, and Disconnect/Sign out keep their existing places. Same modal, card, badges and button style; no new colour, gradient, glass or emoji; black sidebar and one accent unchanged, near-black design preserved. DEMO `?scene=mcp-installed` stages the connected trusted-layer card beside the not-signed-in `acme-docs` OAuth card and the legacy-SSE problem card (simulated, labelled, contacts nothing); screenshot `docs/screenshots/mcp-installed.png` regenerated and inspected at 1280×820. The round-197 design remains preserved pending Nibal's screenshot approval.

## Round 256 idle-stream reconnect copy

No new surface: the connected card's http-idle-stream delivery sentence gains "(a dropped stream reopens with Last-Event-ID, bounded)" and the DEMO `?scene=mcp-subscribe` message states bounded reconnect with replay as the server's to honour. Same modal, card, badges and button style; no new colour, gradient, glass or emoji; black sidebar and one accent unchanged, near-black design preserved pending Nibal's screenshot approval. Screenshot `docs/screenshots/mcp-subscribe.png` regenerated and inspected at 1280×820 (DEMO-labelled; reconnect copy asserted in the scene DOM, behind the modal as in round 254).

## Round 257 listChanged auto-refresh copy

No new surface: the connected card gains one sentence — "A list_changed notification auto-refreshes the named catalog (tools/resources/prompts) while this catalog is open; refreshed tools apply from the next turn" (DEMO-labelled simulated there) — and refreshed/failed outcomes land as lines in the card's existing notification list. Same modal, card, badges and button style; no new colour, gradient, glass or emoji; black sidebar and one accent unchanged, near-black design preserved pending Nibal's screenshot approval. Screenshot `docs/screenshots/mcp-subscribe.png` regenerated and inspected at 1280×820 (DEMO-labelled; auto-refresh sentence visible on the card, refreshed line asserted in the scene DOM below the card fold).

## Round 258 background polling copy

No new surface: the connected card's auto-refresh sentence now ends "polling continues in the background while a server stays connected (every 10s with this catalog closed)" (DEMO-labelled simulated there), the DEMO `?scene=mcp-subscribe` message states the same, and background outcomes reuse the existing toast + card notification lines. Same modal, card, badges and button style; no new colour, gradient, glass or emoji; black sidebar and one accent unchanged, near-black design preserved pending Nibal's screenshot approval. Screenshot `docs/screenshots/mcp-subscribe.png` regenerated and inspected at 1280×820 (DEMO-labelled; background-polling sentence visible on the card).

## Round 259 MCP OS-notification opt-in

One new Settings control in the existing Desktop section: a checkbox
(`notify-mcp-updates`, same hook-toggle style as turn-complete) with its
own muted status line and a short paragraph stating the separate opt-in,
fixed generic text, hidden/unfocused-only firing and 30s coalescing.
No new surface, colour, gradient, glass or emoji; black sidebar and one
accent unchanged, near-black design preserved pending Nibal's screenshot
approval. The DEMO `?scene=mcp-subscribe` message states the opt-in;
screenshot `docs/screenshots/mcp-subscribe.png` regenerated and inspected
at 1280×820 (DEMO-labelled; background-polling sentence visible on the
card, OS-notification copy asserted in the scene DOM).

## Round 260 global MCP timeout copy

No new surface: the existing Settings → Project context merged-config row gains the `mcp.timeout: startup …ms (from …), catalog …ms, execution …ms — per-server timeout overrides matching fields — project config cannot set MCP timeouts` segment (DEMO values labelled simulated there) and one prose sentence in the same row. Same modal, row, muted meta text and button style; no new colour, gradient, glass or emoji; black sidebar and one accent unchanged, near-black design preserved pending Nibal's screenshot approval. Screenshot `docs/screenshots/merged-config.png` regenerated and inspected at 1280×820 (DEMO-labelled; timeout prose visible in the row, values asserted in the scene DOM below the fold).

## Round 261 MCP server-field notes copy

No new surface or colour: installed/catalog MCP cards gain muted note lines under their state (core `notes()` — `codemode:true`/`pool:true` not applied, `protocol:auto` legacy fallback, remote `cwd` ignored), a disabled card keeps the standing do-not-connect copy with no Connect button, and `oauth: false` cards read `OAuth off · header/API key` instead of offering sign-in. Settings → Project context merged row gains one prose clause + per-server oauth-off/notes in its meta text. Same modal, cards, muted meta text and button style; black sidebar and one accent unchanged, near-black design preserved pending Nibal's screenshot approval. DEMO `?scene=mcp-installed` adds a disabled/oauth-off card; screenshot `docs/screenshots/mcp-installed.png` regenerated and inspected at 1280×820 (DEMO-labelled; disabled card + codemode/pool notes visible).

## Round 262 OAuth sign-in field notes copy

No new surface or colour: the installed custom OAuth card gains muted
note lines naming its configured `callback_port` (the number) and
`redirect_uri` / `auth_server_metadata_url` / `client_secret` by
presence only — never the redirect path, metadata URL or any secret
value — in the same mono note style as the round-261 field notes.
Settings → Project context merged row gains one prose clause. Same
modal, cards, muted meta text and button style; black sidebar and one
accent unchanged, near-black design preserved pending Nibal's
screenshot approval. DEMO `?scene=mcp-installed` stages the notes on
the `acme-docs` card; screenshot `docs/screenshots/mcp-installed.png`
regenerated and inspected at 1280×820 (DEMO-labelled; OAuth field
notes visible, secret note asserted in the scene DOM).

## Round 263 compaction buffer/keep copy

No new surface or colour: the Settings → Project context merged-config
row's compaction segment gains `buffer 12.5% (from …), keep.tokens
15000 (from …)` in the same muted meta text, and its prose clause now
reads `compaction auto/prune/reserved/buffer/keep.tokens`. Same modal,
row and button style; black sidebar and one accent unchanged,
near-black design preserved pending Nibal's screenshot approval. DEMO
merged-config scene stages the new fields; screenshot
`docs/screenshots/compaction-config.png` regenerated and inspected at
1280×820 (DEMO-labelled; buffer/keep.tokens segment visible in the
merged row).

## Round 264 compaction tail_turns copy

No layout/theme change (near-black round-197 design untouched, pending Nibal's screenshot approval): the Settings → Project context merged row gains one segment, `tail_turns 3 (from global (opencode))` in DEMO, beside buffer/keep.tokens, and the explainer lists `tail_turns` among the trusted-layer compaction fields. Screenshot `docs/screenshots/compaction-config.png` regenerated (DEMO) and inspected; segment visible in the merged row. Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Round 265 configured skills copy

No layout/theme change (near-black round-197 design untouched, pending
Nibal's screenshot approval): the Settings → Project context list gains
one DEMO configured skill row (`team-review`, source `configured`,
shared-directory path DEMO-labelled) in the same row style, and the
merged-config row gains a `skills:` segment naming the global
`~/shared/opencode-skills` and project `./team-skills` layers with
their trust, plus one explainer clause (explicit entries outrank
discovered sources, project entries confined to relative project
paths, URL catalogs not fetched). Same modal, rows and muted meta
text; black sidebar and one accent unchanged. Screenshot
`docs/screenshots/merged-config.png` regenerated (DEMO) and inspected
at 1280×820; skills segment visible in the merged row. Tauri shell
uncompiled on this VM (webkit2gtk/gtk).

## Round 266 nested skill grouping copy

No layout/theme change (near-black round-197 design untouched, pending
Nibal's screenshot approval): the DEMO configured skill row's path now
shows a nested grouping directory
(`~/shared/opencode-skills/teams/team-review/SKILL.md (DEMO)`) in the
same row style, matching OpenCode discovery; CLI help and the
`boc skills` empty hint name the nested form in the same plain text.
Same modal, rows and muted meta text; black sidebar and one accent
unchanged. Screenshot `docs/screenshots/merged-config.png` regenerated
(DEMO) and inspected at 1280×820; skills segment visible in the merged
row. Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Round 267 Models.dev catalog copy

No UI/layout/theme change (near-black round-197 design
untouched, pending Nibal's screenshot approval): this
round is CLI-only. The catalog listing uses the same
plain-text shape as `boc models` (provider line, muted
key-env line, indented models with price/limits/flags)
and states its limits in the header — read-only, no key
sent, nothing installed, $0 means catalog-priced.
Screenshot `docs/screenshots/models-catalog.png` is real
CLI output against the live catalog on the near-black
terminal ground, regenerated and inspected. Tauri shell
uncompiled on this VM (webkit2gtk/gtk).

## Round 268 desktop Models.dev catalog

Near-black round-197 design preserved (pending
Nibal's screenshot approval): the catalog modal
reuses the MCP modal shell, card grid, badges and
muted meta text; the only new chrome is the
explicit-fetch control row (search, $0-only,
Fetch catalog) in existing tokens. Copy states the
safety shape where the action is — opening fetches
nothing, Fetch sends no key/config, nothing is
installed or configured, $0 is catalog pricing.
Screenshot `docs/screenshots/desktop-catalog.png`
(DEMO) regenerated and inspected at 1280×820.
Tauri shell uncompiled on this VM (webkit2gtk/gtk).

## Round 269 hidden system agents

Near-black round-197 design preserved (pending
Nibal's screenshot approval): no new chrome —
the existing Settings small-model row gains one
sentence naming each configured title/compaction
agent job (or its disabled state) in existing
muted text. Screenshot
`docs/screenshots/small-model.png` (DEMO)
regenerated and inspected; both job lines
visible in the row. Tauri shell uncompiled on
this VM (webkit2gtk/gtk).

## Round 270 session summary

Near-black round-197 design preserved (pending
Nibal's screenshot approval): no new chrome —
`/summarize` renders the summary as a labelled
assistant-style Markdown block in the existing
transcript (model, covered messages, stale flag
in the head line), palette entries reuse the
existing action rows, and the Settings
small-model row gains the summary job sentence
in existing muted text. Screenshot
`docs/screenshots/session-summary.png` (DEMO)
regenerated and inspected at 1280x820; the
simulated summary is visible below the mock
reply. Tauri shell uncompiled on this VM
(webkit2gtk/gtk).

## Round 271 summaries in export/backup/fork

Near-black round-197 design preserved (pending
Nibal's screenshot approval): no new chrome —
the summary travels inside the existing export
files, and the only UI changes are toast/status/
Settings sentences in existing styles naming
that it is included/restored (or, on an older
shell, that it cannot be fetched). Screenshot
`docs/screenshots/export-import.png` (real CLI
output, fixture DB) regenerated and inspected;
summary included/restored lines visible in the
existing near-black terminal rendering. Tauri
shell uncompiled on this VM (webkit2gtk/gtk).

Round 273 adds no restyle: the usage panel's
by-kind line and recent rows gain a `subagent`
label in the existing muted type (DEMO mock
totals unchanged, turn split 10 + 2 child), and
the CLI usage screenshot was regenerated on the
#0a0a0b background. Real screenshots still
pending Nibal's approval. Tauri shell
uncompiled on this VM (webkit2gtk/gtk).

Round 272 adds no restyle: the usage panel
gains one muted by-kind line (only when a
title/compaction/summary job has recorded
usage) and a kind label prefix on recent job
rows, in the existing near-black type scale;
the CLI usage screenshot was regenerated on
the #0a0a0b background. Real screenshots
still pending Nibal's approval. Tauri shell
uncompiled on this VM (webkit2gtk/gtk).

Round 276 adds no restyle: the subagent child
card gains one `model` activity line (existing
muted subagent-line styles) only when a named
user/global agent's model applied, and the DEMO
tasks scene shows it labelled; the CLI dry-run
screenshot `docs/screenshots/child-model.png`
(real CLI output, fixture) uses the existing
near-black (#0a0a0b) terminal rendering. Sidebar
#050506 and the one blue accent are untouched.
Real screenshots still pending Nibal's approval.
Tauri shell uncompiled on this VM
(webkit2gtk/gtk).

Round 277 adds no restyle: the subagent child
card's DEMO tasks scene gains one
`[child sampling: …]` line in the existing
muted tool-output rendering, labelled DEMO,
and the CLI dry-run screenshot
`docs/screenshots/child-sampling.png` (real CLI
output, fixture) uses the existing near-black
(#0a0a0b) terminal rendering. Sidebar #050506
and the one blue accent are untouched. Real
screenshots still pending Nibal's approval.
Tauri shell uncompiled on this VM
(webkit2gtk/gtk).

Round 278 adds no restyle: the DEMO catalog card gains one
muted `reasoning options: … (read-only, not applied)` detail
line and the Settings merged-config row names declared variant
labels, both in existing rendering and labelled DEMO; the CLI
dry-run screenshot `docs/screenshots/model-variants.png` (real
CLI output, fixture) uses the existing near-black (#0a0a0b)
terminal rendering. Sidebar #050506 and the one blue accent are
untouched. Real screenshots still pending Nibal's approval.
Tauri shell uncompiled on this VM (webkit2gtk/gtk).

Round 279 adds no restyle: the Settings merged-config
row gains one `lsp: …` segment in the existing muted
meta rendering (DEMO mock states rust command
configured by user, typescript disabled by project,
labelled DEMO), and the CLI screenshot
`docs/screenshots/lsp-config.png` (real CLI output,
fixture) uses the existing near-black (#0a0a0b)
terminal rendering. Sidebar #050506 and the one blue
accent are untouched. Real screenshots still pending
Nibal's approval. Tauri shell uncompiled on this VM
(webkit2gtk/gtk).

Round 280 adds no restyle: the DEMO attachments
scene gains one `lsp` goToDefinition tool card in
the existing tool-card rendering (labelled DEMO,
outside-root omission stated), the DEMO permission
defaults gain the `lsp: ask` rule beside
`lsp_diagnostics`, and the CLI screenshot
`docs/screenshots/lsp-tool.png` (real CLI output,
fixture) uses the existing near-black (#0a0a0b)
terminal rendering. Sidebar #050506 and the one blue
accent are untouched. Real screenshots still pending
Nibal's approval. Tauri shell uncompiled on this VM
(webkit2gtk/gtk).

Round 281 adds no restyle: the DEMO merged-config
row gains one custom `pyright` server segment
(extensions stated, labelled DEMO, persists
nothing) in the existing muted meta rendering,
and the CLI screenshot
`docs/screenshots/lsp-custom.png` (real CLI output,
fixture) uses the existing near-black (#0a0a0b)
terminal rendering. Sidebar #050506 and the one
blue accent are untouched. Real screenshots still
pending Nibal's approval. Tauri shell uncompiled
on this VM (webkit2gtk/gtk).

Round 282 adds no restyle: the DEMO attachments
scene gains one `lsp` incomingCalls tool card in
the existing tool-card rendering (caller + call
site shown, labelled DEMO, persists nothing),
and the CLI screenshot
`docs/screenshots/lsp-calls.png` (real CLI output,
fixture) uses the existing near-black (#0a0a0b)
terminal rendering. Sidebar #050506 and the one
blue accent are untouched. Real screenshots still
pending Nibal's approval. Tauri shell uncompiled
on this VM (webkit2gtk/gtk).

Round 285 adds no restyle: the usage panel gains a
Stats slice section (window/project toggle buttons
in the existing small-button style, active state in
the one blue accent, slice card/table in the
existing usage type scale) on the near-black
(#0a0a0b) panel; sidebar #050506 untouched. DEMO
screenshot `docs/screenshots/usage.png` regenerated
and inspected (last-7-days this-project mock slice,
DEMO-labelled). Real screenshots still pending
Nibal's approval. Tauri shell uncompiled on this VM
(webkit2gtk/gtk).

Round 286 adds no restyle: the usage panel's Stats
slice gains a Tools table in the existing usage
table style (same type scale, error-% in the
existing amber unknown-pricing tone) on the
near-black (#0a0a0b) panel; sidebar #050506 and
the one blue accent untouched. DEMO screenshot
`docs/screenshots/usage.png` regenerated and
inspected (Tools table in the last-7-days
this-project mock slice, DEMO-labelled), and the
CLI screenshot `docs/screenshots/stats-tools.png`
(real CLI output, fixture) uses the existing
near-black terminal rendering. Real screenshots
still pending Nibal's approval. Tauri shell
uncompiled on this VM (webkit2gtk/gtk).

Round 287 adds no restyle: the usage cards and
Stats slice gain a cache/reasoning split line in
the existing usage sub-line type scale on the
near-black (#0a0a0b) panel; sidebar #050506 and
the one blue accent untouched. DEMO screenshot
`docs/screenshots/usage.png` regenerated and
inspected (split lines on the cards and the
last-7-days this-project mock slice,
DEMO-labelled), and the CLI screenshot
`docs/screenshots/stats-cost.png` (real CLI
output, fixture) uses the existing near-black
terminal rendering. Real screenshots still pending
Nibal's approval. Tauri shell uncompiled on this VM
(webkit2gtk/gtk).

Round 288 adds no restyle: the usage panel's Stats
slice gains a This year (UTC) preset button in the
existing small-button style (active state in the
one blue accent) beside All time/Today/7/30 days
on the near-black (#0a0a0b) panel; sidebar #050506
untouched. DEMO screenshot
`docs/screenshots/usage.png` regenerated and
inspected (preset visible, last-7-days
this-project mock slice, DEMO-labelled), and the
CLI screenshot `docs/screenshots/stats-year.png`
(real CLI output, fixture) uses the existing
near-black terminal rendering. Real screenshots
still pending Nibal's approval. Tauri shell
uncompiled on this VM (webkit2gtk/gtk).

Round 289 adds no restyle: the Settings
merged-config row gains a worktree.directory
line in the existing row type on the near-black
(#0a0a0b) panel; sidebar #050506 and the one
blue accent untouched. CLI screenshot
`docs/screenshots/worktree-directory.png`
(real CLI output, fixture repo) uses the
existing near-black terminal rendering. Real
screenshots still pending Nibal's approval.
Tauri shell uncompiled on this VM
(webkit2gtk/gtk).

Round 290 adds no restyle: the Settings
merged-config row gains a subagent_depth
line in the existing row type on the near-black
(#0a0a0b) panel; sidebar #050506 and the one
blue accent untouched. CLI screenshot
`docs/screenshots/subagent-depth.png`
(real CLI output, fixture config) uses the
existing near-black terminal rendering. Real
screenshots still pending Nibal's approval.
Tauri shell uncompiled on this VM
(webkit2gtk/gtk).

Round 293 adds no restyle: the Settings
merged-config row's depth line now names
`subagent_depth/experimental.subagent_depth`
in the existing row type on the near-black
(#0a0a0b) panel; sidebar #050506 and the one
blue accent untouched. CLI screenshot
`docs/screenshots/subagent-depth.png`
(regenerated, real CLI output, fixture config)
uses the existing near-black terminal
rendering. Real screenshots still pending
Nibal's approval. Tauri shell uncompiled on
this VM (webkit2gtk/gtk).

Round 295 adds no restyle: the Settings
merged-config row now also names disabled
models per trusted provider and the native V2
provider shape, in the existing row type on
the near-black (#0a0a0b) panel; sidebar
#050506 and the one blue accent untouched.
CLI screenshot `docs/screenshots/provider-v2.png`
(real CLI output, fixture config) uses the
existing near-black terminal rendering. Real
screenshots still pending Nibal's approval.
Tauri shell uncompiled on this VM
(webkit2gtk/gtk).


Round 296: **redesign approved** by Nibal
2026-12-18 11:17 Beirut. The near-black
design (#0a0a0b panels, sidebar #050506, one
blue accent, familiar layout) is no longer
pending approval; the design-after
desktop/chat/settings/commands screenshots
are current for it and were not regenerated.
This round adds no restyle: the DEMO mock
agent `off` now carries the V2-disabled-wins
warning (labelled, persists nothing), and the
CLI screenshot `docs/screenshots/v2-precedence.png`
(real CLI output, fixture) uses the existing
near-black terminal rendering. Windows proof
is CI only — he will not run it on his PC;
the Tauri shell remains uncompiled on this VM
(webkit2gtk/gtk) until the first CI run after
the publish go.


Round 297: no restyle. The approved near-black
design (#0a0a0b panels, sidebar #050506, one
blue accent, familiar layout) is untouched;
command variant surfaces reuse existing type:
Settings custom-command meta now appends
`variant: high` beside `model:`, the turn toast
names variant applied/not applied, and the DEMO
commands-json scene stages the split
model/variant labelled. Screenshots
`docs/screenshots/command-variant.png` (real CLI
dry-run output, fixture) and the regenerated
`docs/screenshots/commands-json.png` (DEMO
Settings) were inspected in the near-black
theme. Windows proof stays CI only; the Tauri
shell remains uncompiled on this VM
(webkit2gtk/gtk) until the first CI run after
the publish go.

Round 298: no restyle. The approved near-black
design (#0a0a0b panels, sidebar #050506, one
blue accent, familiar layout) is untouched; the
agent `name:` ID override reuses existing
surfaces — the picker/@menu show the effective
ID, picker titles and `boc agents` listings keep
showing the real source path beside it, and the
DEMO docs-writer is staged as explainer.md's
`name:` ID, labelled. Screenshot
`docs/screenshots/agent-name-override.png` (real
CLI `boc agents` output, fixture) was inspected
in the near-black theme. Windows proof stays CI
only; the Tauri shell remains uncompiled on this
VM (webkit2gtk/gtk) until the first CI run after
the publish go.

## Round 299 — env fallback chain


No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
chain reuses existing surfaces — Settings merged
row and custom-provider status append
"key env A → B (first set wins)" names-only,
DEMO stages the acme/custom chains labelled and
persists nothing, and
`docs/screenshots/env-fallback.png` (real CLI
output, fixture, only the fallback variable set)
was inspected in the near-black theme. Windows
proof stays CI only; the Tauri shell remains
uncompiled on this VM (webkit2gtk/gtk) until
the first CI run after the publish go.

## Round 300 — nested agents

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. A
nested agent reuses existing surfaces — the
picker and `@` menu show the slash ID
(`team/reviewer`) as plain text beside the
existing colour dot, listings keep the real
nested source path under the ID, and DEMO
stages `team/reviewer` labelled and persists
nothing. `docs/screenshots/agent-nested.png`
(real CLI `boc agents list`/`show` output,
throwaway fixture) was inspected in the
near-black theme. Windows proof stays CI only;
the Tauri shell remains uncompiled on this VM
(webkit2gtk/gtk) until the first CI run after
the publish go.

## Round 301 — ancestor discovery

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. An
ancestor agent/command/skill reuses existing
surfaces — picker, `@` menu, slash menu and
listings show the name beside the real ancestor
source path, so where a definition came from is
visible, and DEMO stages `repo-helper` from the
git root above the parser project root, labelled
and persists nothing.
`docs/screenshots/agent-ancestor.png` (real CLI
`boc agents list`/`commands list` run from
`repo/packages/web`, throwaway fixture) was
inspected in the near-black theme. Windows
proof stays CI only; the Tauri shell remains
uncompiled on this VM (webkit2gtk/gtk) until
the first CI run after the publish go.

## Round 302 — ancestor merged config

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched.
Ancestor merged-config layers reuse the existing
Settings merged-config row — permission,
instructions and skills layers name the ancestor
source by distance
(`ancestor project (../../opencode.json)`,
tighten only), and the ancestor shell warning
shows beside the project one; DEMO stages those
layers, labelled and persists nothing.
`docs/screenshots/ancestor-config.png` (real CLI
`boc doctor` run from `repo/packages/web`,
throwaway fixture) was inspected in the
near-black theme. Windows proof stays CI only;
the Tauri shell remains uncompiled on this VM
(webkit2gtk/gtk) until the first CI run after
the publish go.

## Round 303 — ancestor import

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
feature is CLI-only (`boc import --ancestors`);
the desktop surface is one staged DEMO warning
line in Settings → Project context naming the
explicit opt-in, labelled and persisting
nothing, beside the round-302 ancestor layers.
`docs/screenshots/ancestor-import.png` (real CLI
`boc import --ancestors --json` on a throwaway
monorepo fixture, plain-import contrast asserted
first) was inspected in the near-black theme.
Windows proof stays CI only; the Tauri shell
remains uncompiled on this VM (webkit2gtk/gtk)
until the first CI run after the publish go.

## Round 304 — variant stop persistence

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
fix is config persistence only; the desktop
surface is one staged DEMO warning line in
Settings → Project context naming that declared
variant stop sequences persist on re-save while
listings show names only, labelled and
persisting nothing. `docs/screenshots/variant-stop.png`
(real CLI import + unrelated re-save on a
throwaway fixture, listing absence asserted
first) was inspected in the near-black theme.
Windows proof stays CI only; the Tauri shell
remains uncompiled on this VM (webkit2gtk/gtk)
until the first CI run after the publish go.

## Round 305 — htmlbeautifier formatter

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
desktop surface is one DEMO formatter row in
Settings → Project context (`formatter:
htmlbeautifier .erb`, needs command available ·
stdin/stdout), staged as configured from global
so it shows beside prettier/biome/deno-markdown,
labelled and persisting nothing; a real shell
row shows the same mode text only for
stdin/stdout entries. `docs/screenshots/
htmlbeautifier.png` (real CLI `boc formatters
list` on a throwaway fixture, assertions first)
and the regenerated `formatters.png` (DEMO
scene) were inspected in the near-black theme.
Windows proof stays CI only; the Tauri shell
remains uncompiled on this VM (webkit2gtk/gtk)
until the first CI run after the publish go.

## Round 306 — custom formatter object order

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
desktop surface is the DEMO formatter listing in
Settings → Project context staging its customs in
config-object order (`formatter: zeta-notes`
before `formatter: deno-markdown`, not name
order) with the order note in the warnings,
labelled and persisting nothing; a real shell row
lists entries in the same matching order the core
returns. `docs/screenshots/formatter-order.png`
(real CLI `boc formatters list` on a throwaway
fixture, assertions first) and the regenerated
`formatters.png` (DEMO scene) were inspected in
the near-black theme. Windows proof stays CI
only; the Tauri shell remains uncompiled on this
VM (webkit2gtk/gtk) until the first CI run after
the publish go.

## Round 307 — `air` formatter self-identification

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
desktop surface is one DEMO formatter row in
Settings → Project context (`formatter: air .R`,
needs air command identifying as the R formatter)
with the self-identification note in the warnings,
staged as configured from global so it shows beside
prettier/biome/htmlbeautifier, labelled and
persisting nothing; a real shell row shows the same
requirement text from the core summary.
`docs/screenshots/air-formatter.png` (real CLI
`boc formatters list --json` excerpt on a throwaway
fixture, assertions first) and the regenerated
`formatters.png` (DEMO scene) were inspected in the
near-black theme. Windows proof stays CI only; the
Tauri shell remains uncompiled on this VM
(webkit2gtk/gtk) until the first CI run after the
publish go.

## Round 309 — provider timeouts

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
desktop surface is text only: the merged-config
row in Settings → Project context names acme's
timeouts (`timeout 600000ms, headerTimeout off,
chunkTimeout 60000ms`, DEMO-staged, labelled,
persisting nothing) and the custom-provider status
names its timeouts the same way, both validated
in the UI (whole in-range milliseconds or `off`)
before showing. `docs/screenshots/provider-timeouts.png`
(real CLI `boc models` on a throwaway fixture,
assertions first) was inspected in the near-black
theme. Windows proof stays CI only; the Tauri
shell remains uncompiled on this VM
(webkit2gtk/gtk) until the first CI run after the
publish go.

## Round 310 — provider setCacheKey

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
desktop surface is text only: the merged-config
row in Settings → Project context names acme's
`setCacheKey on` (DEMO-staged, labelled,
persisting nothing) and the custom-provider status
names it the same way, both validated in the UI
(boolean only) before showing; the derived key
value never reaches the UI.
`docs/screenshots/provider-set-cache-key.png`
(real CLI `boc models` on a throwaway fixture,
assertions first) was inspected in the near-black
theme. Windows proof stays CI only; the Tauri
shell remains uncompiled on this VM
(webkit2gtk/gtk) until the first CI run after the
publish go.

## Round 311 — provider body

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
desktop surface is text only: the merged-config
row in Settings → Project context names acme's
`body metadata, provider` (DEMO-staged, labelled,
persisting nothing) and the custom-provider status
names it the same way, both validated in the UI
(usable field names only) before showing; body
values never reach the UI.
`docs/screenshots/provider-body.png`
(real CLI `boc models` on a throwaway fixture,
assertions first) and the regenerated
`docs/screenshots/merged-config.png` were inspected
in the near-black theme. Windows proof stays CI
only; the Tauri shell remains uncompiled on this
VM (webkit2gtk/gtk) until the first CI run after
the publish go.

## Round 312 — per-model body/headers

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
desktop surface is text only: the merged-config
row in Settings → Project context names acme's
`model body/headers acme-1 body metadata;
headers X-Team` (DEMO-staged, labelled,
persisting nothing) and the custom-provider
status names `my-model-7b` the same way, both
validated in the UI (model id plus usable
body/header names only) before showing; values
never reach the UI.
`docs/screenshots/model-body-headers.png`
(real CLI `boc models` on a throwaway fixture,
assertions first) and the regenerated
`docs/screenshots/merged-config.png` were
inspected in the near-black theme. Windows proof
stays CI only; the Tauri shell remains
uncompiled on this VM (webkit2gtk/gtk) until the
first CI run after the publish go.

## Round 313 — per-variant body/headers

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
desktop surface is text only: the merged-config
row in Settings → Project context names acme's
`variant body/headers acme-1#deep body metadata;
headers X-Team` (DEMO-staged, labelled,
persisting nothing) and the custom-provider
status names `my-model-7b#deep` the same way,
both validated in the UI (model#variant plus
usable body/header names only) before showing;
values never reach the UI.
`docs/screenshots/variant-body-headers.png`
(real CLI `boc models` on a throwaway fixture,
assertions first) and the regenerated
`docs/screenshots/merged-config.png` were
inspected in the near-black theme. Windows proof
stays CI only; the Tauri shell remains
uncompiled on this VM (webkit2gtk/gtk) until the
first CI run after the publish go.

## Round 314 — model ID alias

No restyle: the approved near-black theme
(#0a0a0b, sidebar #050506) is untouched. The
desktop surface is text only: the merged-config
row in Settings → Project context names
`model ids acme-1 -> wire-acme-1` (DEMO-staged,
labelled, persisting nothing) and the
custom-provider status names
`my-model-7b -> wire-model-7b` the same way, both
validated in the UI (`alias -> wire`, usable
model ids only, capped) before showing.
`docs/screenshots/model-wire-id.png` (real CLI
`boc models` + chat dry-run on a throwaway
fixture, assertions first) and the regenerated
`docs/screenshots/merged-config.png` were
inspected in the near-black theme. Windows proof
stays CI only; the Tauri shell remains
uncompiled on this VM (webkit2gtk/gtk) until the
first CI run after the publish go.
## Round 315 — model metadata

No restyle: the approved near-black theme (#0a0a0b, sidebar #050506) is
untouched. The desktop surface is text only: the merged-config row in
Settings → Project context names `model metadata acme-1 (Acme One);
context 200000, input 180000, output 32000; cost in $2/M, out $10/M,
cache-read $0.2/M, cache-write $2.5/M; tools yes, temperature no, input
text+image, output text` (DEMO-staged, labelled, persisting nothing)
and the custom-provider status names `my-model-7b (My Model 7B); …`
the same way, both validated in the UI (bounded label charset, capped)
before showing. `docs/screenshots/model-metadata.png` (real CLI
`boc models` on a throwaway fixture, assertions first) and the
regenerated `docs/screenshots/merged-config.png` were inspected in the
near-black theme. Windows proof stays CI only; the Tauri shell remains
uncompiled on this VM (webkit2gtk/gtk) until the first CI run after the
publish go.
