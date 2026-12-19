#!/usr/bin/env python3
"""Build the static documentation site into site/ (no dependencies).

Sources are the Markdown files that already live in the repo
(README.md + docs/*.md + CHANGELOG.md + CONTRIBUTING.md); this script
renders them to plain HTML with a sidebar, copies the screenshots,
and fails the build if any internal link or image is missing.
The output works from file:// and from any static host. Nothing is
published by running this -- deploying site/ is a separate, parked
approval (see docs/RELEASING.md).

Usage: python3 scripts/build-docs-site.py [--check]
  --check  build into a temp dir and only validate links/images.
"""
import html
import re
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# (source markdown, output page, nav title) -- order is nav order.
PAGES = [
    (None, "index.html", "Overview"),  # generated landing page
    ("docs/ARCHITECTURE.md", "architecture.html", "Architecture"),
    ("docs/CUSTOM-COMMANDS.md", "custom-commands.html", "Custom commands"),
    ("docs/CUSTOM-TOOLS.md", "custom-tools.html", "Custom tools"),
    ("docs/TUI.md", "tui.html", "Terminal UI"),
    ("docs/SERVE.md", "serve.html", "Serve / web / attach / ACP"),
    ("docs/PROJECT-CONTEXT.md", "project-context.html", "Project context"),
    ("docs/DEPENDENCIES.md", "dependencies.html", "Dependencies & audit"),
    ("docs/SECURITY-AUDIT.md", "security-audit.html", "Security audit"),
    ("docs/RELEASING.md", "releasing.html", "Building & releasing"),
    ("docs/CODE-SIGNING.md", "code-signing.html", "Code signing policy"),
    ("CHANGELOG.md", "changelog.html", "Changelog"),
    ("CONTRIBUTING.md", "contributing.html", "Contributing"),
]
# Built and linkable, but not in the nav.
EXTRA_PAGES = [("examples/README.md", "examples.html", "Examples")]
# Markdown link targets (repo-relative) -> site page.
LINK_MAP = {src: out for src, out, _ in PAGES + EXTRA_PAGES if src}
LINK_MAP["README.md"] = "index.html"

CSS = """
:root{--bg:#0d1117;--panel:#161b22;--text:#e6edf3;--muted:#9aa7b4;
--accent:#58a6ff;--border:#30363d;--code:#1c2128}
@media (prefers-color-scheme:light){:root{--bg:#fff;--panel:#f6f8fa;
--text:#1f2328;--muted:#59636e;--accent:#0969da;--border:#d1d9e0;--code:#f6f8fa}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--text);
font:16px/1.65 -apple-system,"Segoe UI",Roboto,"Noto Sans Arabic",sans-serif}
a{color:var(--accent)}code{background:var(--code);padding:.1em .35em;
border-radius:6px;font-size:.9em;overflow-wrap:anywhere}
pre{background:var(--code);border:1px solid var(--border);border-radius:8px;
padding:14px;overflow:auto}pre code{background:none;padding:0}
.layout{display:grid;grid-template-columns:250px minmax(0,1fr);min-height:100vh}
nav{border-inline-end:1px solid var(--border);background:var(--panel);
padding:22px 18px;position:sticky;top:0;height:100vh;overflow:auto}
nav .brand{font-weight:700;font-size:1.05rem;margin-bottom:4px}
nav .sub{color:var(--muted);font-size:.85rem;margin-bottom:18px}
nav a{display:block;padding:6px 10px;border-radius:6px;color:var(--text);
text-decoration:none}nav a:hover{background:var(--code)}
nav a[aria-current]{background:var(--code);color:var(--accent);font-weight:600}
main{padding:34px 42px 70px;max-width:960px;width:100%;margin:0 auto}
table{border-collapse:collapse;display:block;overflow:auto;margin:16px 0}
th,td{border:1px solid var(--border);padding:8px 11px;text-align:start;
vertical-align:top}th{background:var(--panel)}
img{max-width:100%;border:1px solid var(--border);border-radius:8px}
.gallery{display:grid;grid-template-columns:repeat(auto-fill,minmax(280px,1fr));
gap:16px}.gallery figure{margin:0}.gallery figcaption{color:var(--muted);
font-size:.88rem;margin-top:6px}
.callout{border:1px solid var(--border);border-inline-start:4px solid var(--accent);
background:var(--panel);border-radius:8px;padding:12px 16px;margin:18px 0}
footer{color:var(--muted);font-size:.88rem;border-top:1px solid var(--border);
margin-top:44px;padding-top:16px}
@media (max-width:800px){.layout{grid-template-columns:1fr}
nav{position:static;height:auto}main{padding:22px 18px 50px}}
"""

SCREENSHOTS = [
    ("chat.png", "Chat, tool cards and diff pane (DEMO data)"),
    ("mcp.png", "One-click MCP catalog"),
    ("permission.png", "Permission approval modal"),
    ("plan.png", "Plan mode + @file mention"),
    ("tasks.png", "Task list, parallel subagents, Undo"),
    ("arabic.png", "Arabic interface (RTL)"),
    ("onboarding.png", "First-run onboarding wizard"),
    ("settings.png", "Settings: API keys in the OS keyring"),
    ("doctor.png", "boc doctor: read-only diagnostics (real CLI output, fixture config)"),
]


def slug(text):
    text = re.sub(r"<[^>]+>", "", text)
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-") or "section"


def rewrite_url(url):
    """Repo-relative markdown link -> site-relative link."""
    if re.match(r"^(https?:|mailto:|#)", url):
        return url
    path, _, frag = url.partition("#")
    path = path.removeprefix("./").removeprefix("../")
    if path in LINK_MAP:
        return LINK_MAP[path] + ("#" + frag if frag else "")
    if "/" not in path and ("docs/" + path) in LINK_MAP:
        # Sibling link from inside docs/, e.g. [x](SECURITY-AUDIT.md).
        return LINK_MAP["docs/" + path] + ("#" + frag if frag else "")
    if path.startswith("docs/screenshots/"):
        return "screenshots/" + path.removeprefix("docs/screenshots/")
    if path.startswith("docs/") and path.endswith(".md"):
        return LINK_MAP.get(path, path)  # unknown doc: link checker flags it
    return url


def inline(text):
    """Inline markdown -> HTML. Escapes first, then formats."""
    text = html.escape(text, quote=False)
    # Code spans first, held aside: link/image syntax inside
    # backticks is example text, not a link (the old changelog
    # entries showing `[text](url)` used to render as broken
    # internal references).
    code_spans = []

    def hold_code(match):
        code_spans.append(match.group(2))
        return f"\x00{len(code_spans) - 1}\x00"

    # A run of backticks closes at the same-length run
    # (multi-backtick spans quote single backticks).
    text = re.sub(r"(`+)(.+?)\1", hold_code, text)
    # Images, then links (image syntax contains link syntax).
    text = re.sub(
        r"!\[([^\]]*)\]\(([^)\s]+)\)",
        lambda m: f'<img src="{html.escape(rewrite_url(m.group(2)), quote=True)}" '
        f'alt="{html.escape(m.group(1), quote=True)}" loading="lazy">',
        text,
    )
    text = re.sub(
        r"\[([^\]]+)\]\(([^)\s]+)\)",
        lambda m: f'<a href="{html.escape(rewrite_url(m.group(2)), quote=True)}">'
        f"{m.group(1)}</a>",
        text,
    )
    text = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"(?<!\w)\*([^*\n]+)\*(?!\w)", r"<em>\1</em>", text)
    for index, code in enumerate(code_spans):
        text = text.replace(f"\x00{index}\x00", f"<code>{code}</code>")
    return text


def split_table_row(line):
    cells, cur, i = [], "", 0
    line = line.strip().strip("|")
    while i < len(line):
        if line[i] == "\\" and i + 1 < len(line) and line[i + 1] == "|":
            cur += "|"
            i += 2
        elif line[i] == "|":
            cells.append(cur.strip())
            cur = ""
            i += 1
        else:
            cur += line[i]
            i += 1
    cells.append(cur.strip())
    return cells


def render_markdown(md):
    lines = md.splitlines()
    out, i = [], 0
    para, list_items, list_tag = [], [], None

    def flush_para():
        if para:
            out.append("<p>" + inline(" ".join(para)) + "</p>")
            para.clear()

    def flush_list():
        nonlocal list_tag
        if list_items:
            out.append(f"<{list_tag}>")
            out.extend(f"<li>{inline(x)}</li>" for x in list_items)
            out.append(f"</{list_tag}>")
            list_items.clear()
            list_tag = None

    while i < len(lines):
        line = lines[i]
        if line.startswith("```"):
            flush_para(); flush_list()
            code = []
            i += 1
            while i < len(lines) and not lines[i].startswith("```"):
                code.append(lines[i]); i += 1
            out.append("<pre><code>" + html.escape("\n".join(code)) + "</code></pre>")
        elif re.match(r"^#{1,6} ", line):
            flush_para(); flush_list()
            level = len(line) - len(line.lstrip("#"))
            text = line[level + 1 :].strip()
            out.append(f'<h{level} id="{slug(text)}">{inline(text)}</h{level}>')
        elif re.match(r"^\s*\|.*\|\s*$", line) and i + 1 < len(lines) and re.match(
            r"^\s*\|[\s:|-]+\|\s*$", lines[i + 1]
        ):
            flush_para(); flush_list()
            head = split_table_row(line)
            i += 2
            rows = []
            while i < len(lines) and re.match(r"^\s*\|.*\|\s*$", lines[i]):
                rows.append(split_table_row(lines[i])); i += 1
            i -= 1
            out.append("<table><thead><tr>" + "".join(
                f"<th>{inline(c)}</th>" for c in head) + "</tr></thead><tbody>")
            for row in rows:
                out.append("<tr>" + "".join(f"<td>{inline(c)}</td>" for c in row) + "</tr>")
            out.append("</tbody></table>")
        elif re.match(r"^\s*(-{3,}|\*{3,})\s*$", line):
            flush_para(); flush_list(); out.append("<hr>")
        elif re.match(r"^\s*[-*] ", line) or re.match(r"^\s*\d+[.)] ", line):
            flush_para()
            tag = "ol" if re.match(r"^\s*\d", line) else "ul"
            if list_tag and list_tag != tag:
                flush_list()
            list_tag = tag
            item = re.sub(r"^\s*(?:[-*]|\d+[.)]) ", "", line)
            # Continuation lines of a list item (indented, not blank).
            while (
                i + 1 < len(lines)
                and lines[i + 1].strip()
                and re.match(r"^\s{2,}\S", lines[i + 1])
                and not re.match(r"^\s*(?:[-*]|\d+[.)]) ", lines[i + 1])
            ):
                i += 1
                item += " " + lines[i].strip()
            list_items.append(item)
        elif line.startswith("> "):
            flush_para(); flush_list()
            out.append(f"<blockquote>{inline(line[2:])}</blockquote>")
        elif not line.strip():
            flush_para(); flush_list()
        else:
            flush_list()
            para.append(line.strip())
        i += 1
    flush_para(); flush_list()
    return "\n".join(out)


def landing_html():
    shots = "\n".join(
        f'<figure><img src="screenshots/{name}" alt="{html.escape(cap)}" '
        f'loading="lazy"><figcaption>{html.escape(cap)}</figcaption></figure>'
        for name, cap in SCREENSHOTS
    )
    return f"""
<h1>Better OpenCode <span style="color:var(--muted);font-size:.55em">(name undecided)</span></h1>
<p>An open-source desktop coding agent — a friendlier OpenCode. The headline
feature: <strong>one-click MCP connect</strong>. Pick a server from the catalog,
sign in in your browser where OAuth is supported, done. No JSON config files,
no copy-pasting tokens into a terminal.</p>
<div class="callout"><strong>Honest status:</strong> this is an MVP under active
construction. The Rust core, CLI and UI are integrated and tested headlessly;
the Tauri desktop shell is written against the same core but has not been
compiled on the dev VM yet, so nothing that needs the desktop binary is
verified end-to-end. There is no release, no installer and no update channel
yet — see <a href="releasing.html">Building &amp; releasing</a>. Screenshots
below are the UI in clearly-labelled DEMO mode (mock data).</div>
<h2>What it does</h2>
<ul>
<li>Streaming agent loop with a permission gate (Allow once / Always / Deny)
and a read-only <strong>Plan mode</strong> enforced in the core.</li>
<li>Providers: OpenCode Zen (your own account/key for its free limits),
Inferway, UncensoredLabs, OpenRouter, or any OpenAI-compatible endpoint.
Keys live in the OS keyring, never in config files.</li>
<li>Sessions in SQLite with full-text search, <code>@file</code> mentions,
edit/regenerate, context compaction, task list, parallel read-only
subagents, undo/redo, per-hunk diff review, git worktree sessions,
PTY terminal tabs.</li>
<li>Markdown custom commands, AGENTS.md instructions, memory files, skills
and lifecycle hooks — see <a href="project-context.html">Project context</a>.</li>
<li>English/Arabic interface with RTL, light/dark themes, keyboard-first
command palette, accessibility pass (focus-trapped dialogs, contrast-tested).</li>
</ul>
<h2>Screenshots (DEMO mode)</h2>
<div class="gallery">{shots}</div>
<h2>Start here</h2>
<ul>
<li><a href="architecture.html">Architecture</a> — how core, shell and UI fit.</li>
<li><a href="releasing.html">Building &amp; releasing</a> — build locally today;
what is parked before any release.</li>
<li><a href="dependencies.html">Dependencies &amp; audit</a> — what is pinned,
what was checked, what is deliberately not upgraded yet.</li>
<li><a href="security-audit.html">Security audit</a> — parser hardening and
residual risks, stated plainly.</li>
</ul>
"""


def page_html(title, current, body):
    nav = "\n".join(
        f'<a href="{out}"{" aria-current=\"page\"" if out == current else ""}>{t}</a>'
        for _, out, t in PAGES
    )
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="description" content="Better OpenCode (name undecided) — open-source desktop coding agent with one-click MCP connect. MVP, not yet released.">
<title>{html.escape(title)} · Better OpenCode docs</title>
<style>{CSS}</style>
</head>
<body>
<div class="layout">
<nav aria-label="Documentation">
<div class="brand">Better OpenCode</div>
<div class="sub">name undecided · MVP · not released</div>
{nav}
</nav>
<main>
{body}
<footer>Generated from the repo Markdown by
<code>scripts/build-docs-site.py</code>. Static site — not published;
deploying it is a parked approval (see Releasing). MIT licensed.</footer>
</main>
</div>
</body>
</html>
"""


def build(out_dir):
    out_dir.mkdir(parents=True, exist_ok=True)
    shots_src = ROOT / "docs" / "screenshots"
    shots_dst = out_dir / "screenshots"
    if shots_dst.exists():
        shutil.rmtree(shots_dst)
    shutil.copytree(shots_src, shots_dst)
    for src, out, title in PAGES + EXTRA_PAGES:
        if src is None:
            body = landing_html()
        else:
            body = render_markdown((ROOT / src).read_text())
        (out_dir / out).write_text(page_html(title, out, body))
    # Validate every internal link/image in the generated pages.
    problems = []
    for _, out, _ in PAGES + EXTRA_PAGES:
        text = (out_dir / out).read_text()
        # Example markup inside code/pre is text, not a
        # reference (an escaped href="…" in a code span
        # is not a link to validate).
        text = re.sub(r"<(code|pre)>.*?</\1>", "", text, flags=re.S)
        for url in re.findall(r'(?:href|src)="([^"]+)"', text):
            if re.match(r"^(https?:|mailto:|#|data:)", url):
                continue
            target = url.partition("#")[0]
            if target and not (out_dir / target).exists():
                problems.append(f"{out}: missing {url}")
    return problems


def main():
    if "--check" in sys.argv[1:]:
        with tempfile.TemporaryDirectory() as tmp:
            problems = build(Path(tmp))
        mode = "check"
    else:
        problems = build(ROOT / "site")
        mode = "site/"
    if problems:
        print("docs site: broken internal references:")
        print("\n".join("  " + p for p in problems))
        return 1
    print(
        f"docs site ({mode}): {len(PAGES) + len(EXTRA_PAGES)} pages, "
        "all internal links/images OK"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
