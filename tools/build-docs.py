#!/usr/bin/env python3
"""Regenerate the static handbook and search index using mistune==3.1.3."""
from pathlib import Path
import hashlib
import html
import json
import re
import tomllib
import posixpath
import mistune

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs"
REPO = "https://github.com/countradooku/hioke"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
markdown = mistune.create_markdown(escape=True, plugins=["table", "strikethrough"])
pages = []
targets = {}


def slug(value):
    return re.sub(r"[^\w -]", "", value.lower()).strip().replace(" ", "-")


def page(group, name, title, source, body):
    assert not any(name == x[1] for x in pages)
    pages.append((group, name, title, source, body))
    targets.setdefault(source, name)
    for heading in re.findall(r"^#{2,4} (.*)$", body, re.M):
        targets.setdefault(source + "#" + slug(heading), name + "--" + slug(heading))


def load(filename):
    return (ROOT / filename).read_text().partition("\n")[2].strip()


guide = re.split(r"^## (.+)\n", load("GUIDE.md"), flags=re.M)
page("Start here", "install", "Installation", "GUIDE.md", """Hioke is a GPU-accelerated terminal for Linux and macOS. Each pane has its own shell, working directory and scrollback.

## Linux

Install a recent stable Rust toolchain, a C compiler and a linker. You need a Vulkan driver, libxkbcommon and Wayland or X11. From a terminal, run

~~~sh
git clone https://github.com/countradooku/hioke.git
cd hioke
cargo build --release --locked
./target/release/hioke
~~~

To install for your account, use `make install PREFIX="$HOME/.local"` after building. Make sure `$HOME/.local/bin` is on your PATH. See [running Hioke](#run) for startup flags and desktop integration.

## macOS

Use the [macOS guide](MACOS.md) for the Metal app bundle, Command shortcuts and permissions.

## First steps

1. Open Settings with **Ctrl+,** on Linux or **Cmd+,** on macOS.
2. Select the theme row and type `mocha` to see a live preview. Choose your shell under **Terminal** and press **Save**.
3. Try a new tab or split with the [keyboard shortcuts](#controls). Enable **Workspace → Restore session** to bring the layout back on launch.

![Hioke settings](docs/images/settings.png)

Already using Ember? See [upgrade instructions](#upgrading-from-ember).
""")
page("Start here", "macos", "Hioke on macOS", "MACOS.md", load("MACOS.md"))
sections = dict(zip(guide[1::2], guide[2::2]))
for group, names in [
    ("Start here", ["Run", "Settings", "Controls"]),
    ("Workspace", ["Tab overview", "Sessions", "Live windows and inspector", "Quick terminal", "Global shortcuts"]),
    ("Terminal", ["Configuration", "Shell integration", "Progress, alerts and working directories",
                  "Copy and export", "Unicode and fonts", "Accessibility", "Graphics"]),
    ("Reference", ["Performance and limits", "Development", "Origins and licenses"]),
]:
    for title in names:
        key = slug(title)
        display = {"Run": "Launch options", "Controls": "Keyboard shortcuts",
                   "Progress, alerts and working directories": "Progress & alerts",
                   "Live windows and inspector": "Windows & inspector"}.get(title, title)
        page(group, key, display, "GUIDE.md", sections.pop(title))
        targets["GUIDE.md#" + key] = key
assert not sections, sections.keys()
page("Reference", "config-example", "Example configuration", "config.example.toml",
     "~~~toml\n" + (ROOT / "config.example.toml").read_text().rstrip() + "\n~~~")
page("Reference", "compatibility", "Linux compatibility", "COMPATIBILITY.md", load("COMPATIBILITY.md"))
page("Reference", "actions", "Ghostty action map", "docs/actions.md", load("docs/actions.md"))
page("Reference", "benchmarks", "Benchmarks", "BENCHMARKS.md", load("BENCHMARKS.md"))


def href(link):
    url = link[2]
    if url.startswith(("https:", "http:", "mailto:")):
        return link[0]
    dest, _, fragment = url.partition("#")
    path = posixpath.normpath(posixpath.join(posixpath.dirname(src), dest)) if dest else src
    ref = path + ("#" + fragment if fragment else "")
    if ref in targets:
        target = "#" + targets[ref]
    elif path.startswith("docs/images/"):
        target = path[5:]
        if link[1] == "src":
            return f'loading="lazy" src="{target}"'
    else:
        assert (ROOT / path).exists(), path
        target = REPO + ("/tree/main/" if (ROOT / path).is_dir() else "/blob/main/") + ref
    return f'{link[1]}="{target}"'


def text(value):
    return " ".join(html.unescape(re.sub(r"<[^>]*>", " ", value)).split())


nav, articles, index = [], [], []
previous = None
for i, (group, key, title, src, body) in enumerate(pages):
    title_html = html.escape(title)
    if previous != group:
        nav.append(f"<h3>{group}</h3>")
        previous = group
    nav.append(f'<a href="#{key}">{title_html}</a>')
    content = re.sub(r'(href|src)="(.*?)"', href, markdown(body))
    counts = {}

    def heading(match):
        h, label = match.groups()
        anchor = key + "--" + slug(text(label))
        n = counts.get(anchor, 0)
        counts[anchor] = n + 1
        if n:
            anchor += f"-{n}"
        return f'<{h} id="{anchor}">{label}</{h}>'

    content = re.sub(r"<(h[234])>(.*?)</\1>", heading, content)
    content = content.replace("<table>", '<div class="table" tabindex="0"><table>').replace("</table>", "</table></div>")
    # A query for a subsection such as Sixel should go directly to that heading.
    subsections = re.split(r'<h[234] id="([^"]+)">(.*?)</h[234]>', content)
    index.append([key, title, text(subsections[0])])
    for anchor, label, section in zip(subsections[1::3], subsections[2::3], subsections[3::3]):
        index.append([anchor, text(label) + " · " + title, text(section)])
    steps = []
    for k, label in [(i-1, "Previous"), (i+1, "Next")]:
        if 0 <= k < len(pages):
            steps.append(f'<a href="#{pages[k][1]}"><small>{label}</small>{html.escape(pages[k][2])}</a>')
    articles.append(f'<article id="{key}"><div class="crumb">{group} / v{VERSION}</div>'
                    f'<h1 tabindex="-1">{title_html}</h1>{content}<div class="steps">{"".join(steps)}</div>'
                    f'<a class="source" href="{REPO}/blob/main/{src}">View source on GitHub ↗</a></article>')

(OUT / "guide.html").write_text(f"""<!doctype html>
<!-- Generated by tools/build-docs.py. Edit the Markdown source. -->
<html lang="en">
<head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Hioke documentation</title>
<meta name="description" content="Installation, settings, keyboard shortcuts, terminal graphics and configuration for Hioke.">
<link rel="icon" href="assets/mark.svg">
<link rel="stylesheet" href="assets/site.css">
<script defer src="assets/site.js"></script>
</head>
<body>
<a class="skip" href="#manual">Skip navigation</a>
<header id="top"></header>
<main id="manual" class="wrap">
<details class="contents" open><summary>Browse documentation</summary>
<aside aria-label="Documentation">{''.join(nav)}</aside></details>
<div class="articles">{''.join(articles)}</div>
</main><footer></footer></body></html>
""")
(OUT / "assets/search.json").write_text(json.dumps(index, ensure_ascii=False))
print(f"Built {len(pages)} pages for Hioke {VERSION}")

# Keep a cached search index in step with the HTML and search implementation.
for asset in ["site.css", "site.js", "landscape.js"]:
    data = (OUT / "assets" / asset).read_bytes()
    if asset == "site.js":
        data += (OUT / "assets/search.json").read_bytes()
    stamp = hashlib.sha256(data).hexdigest()[:12]
    for name in ["index.html", "guide.html"]:
        dest = OUT / name
        before = dest.read_text()
        after = re.sub(r'assets/' + re.escape(asset) + r'(?:\?v=[0-9a-f]+)?"',
                       f'assets/{asset}?v={stamp}"', before)
        if after != before:
            dest.write_text(after)
