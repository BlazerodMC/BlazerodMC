"""Counts docs/parity/, and writes what follows from it.

    python -I .claude/status.py

- the numbers of docs/PARITY.md;
- docs/images/status-light.svg and status-dark.svg, the bars of the README.

A behaviour counts as done only with status `done`; `wip` is drawn pale and is in no percentage.
Run from the root of a checkout, on `main`.
"""
import pathlib
import re

# Eight types at most: more colours are not told apart. The order of the colours is part of it.
TYPES = [
    ("Connection and settings", ["net", "config"], "#257de0", "#338ced"),
    ("World, light and saving", ["world", "light", "fluid", "storage"], "#f47230", "#e76624"),
    ("World generation", ["worldgen"], "#00b894", "#00a888"),
    ("Blocks and redstone", ["block", "redstone"], "#f2a600", "#d28e05"),
    ("Items and inventories", ["item", "inventory"], "#ee7fac", "#e24d8b"),
    ("Player", ["player"], "#008a17", "#0aac23"),
    ("Creatures", ["entity", "ai", "spawn"], "#6a4ce2", "#9887ef"),
    ("Commands and data packs", ["admin", "data"], "#ec4647", "#eb6263"),
]
# What few servers need, whichever file it stands in: grey bars of its own below the others, so that
# it does not hide how far the rest is. It counts in the number for all of vanilla as every line does.
# Each is looked for in the behaviour and its source.
RARE = [
    ("Worlds of older versions", r"util/(datafix|filefix|worldupdate)|datafix|filefix|forceUpgrade"),
    ("Remote management", r"jsonrpc|JSON-RPC|\bRPC\b|\brpc\.|management-server|\| Management\b"),
    ("Mojang's test framework", r"\| gametest/|gametest environment|` gametest|`TestBlock`|`TestInstanceBlock`|`(set_)?test_(block|instance)|`/test`"),
]
GREY = "#8b949e"
LOOKS = {
    "light": {"ink": "#1f2328", "soft": "#59636e", "track": "#e6eaef"},
    "dark": {"ink": "#f0f6fc", "soft": "#9198a1", "track": "#262c36"},
}
WIDTH, LEFT, BAR, ROW, GAP = 860, 218, 520, 30, 34
FONT = "-apple-system,BlinkMacSystemFont,'Segoe UI','Noto Sans',Helvetica,Arial,sans-serif"


def rows_of(domains):
    texts = (pathlib.Path(f"docs/parity/{domain}.md").read_text(encoding="utf-8") for domain in domains)
    return [line for text in texts for line in text.splitlines() if re.match(r"\| [A-Z]+-\d+ \|", line)]


def tally(lines):
    """All, done, in progress."""
    odd = [x.split("|")[1].strip() for x in lines if not re.search(r"\| (todo|wip|done) \|", x)]
    assert not odd, f"neither todo, wip nor done: {odd}"
    return [len(lines), sum("| done |" in x for x in lines), sum("| wip |" in x for x in lines)]


def rare(line):
    """Which of `RARE` a line belongs to, or none: by its behaviour and its source alone."""
    said = "|".join(line.split("|")[1:4])
    return next((name for name, what in RARE if re.search(what, said)), None)


def total(domains):
    return tally(rows_of(domains))


def percent(done, all_):
    """Rounded down: 100% is only said of what is finished."""
    return f"{done * 100 // all_}%"


def bar(x, y, height, parts, track, name):
    """A track with its parts, each a (width, colour, opacity), rounded as a whole."""
    out = [
        f'<clipPath id="{name}"><rect x="{x}" y="{y}" width="{BAR}" height="{height}" rx="{height / 2}"/></clipPath>',
        f'<g clip-path="url(#{name})"><rect x="{x}" y="{y}" width="{BAR}" height="{height}" fill="{track}"/>',
    ]
    at = x
    for width, colour, opacity in parts:
        out.append(
            f'<rect x="{at:.2f}" y="{y}" width="{width:.2f}" height="{height}" fill="{colour}" fill-opacity="{opacity}"/>'
        )
        at += width
    return out + ["</g>"]


def draw(mode):
    look = LOOKS[mode]
    rows = [
        (name, light if mode == "light" else dark, tally([x for x in rows_of(d) if not rare(x)]))
        for name, d, light, dark in TYPES
    ]
    every = rows_of([domain for _, domains, _, _ in TYPES for domain in domains])
    aside = [(name, GREY, tally([x for x in every if rare(x) == name])) for name, _ in RARE]
    all_, done, _ = tally(every)
    height = 92 + ROW * len(rows + aside) + GAP + 26
    alt = f"{percent(done, all_)} of vanilla's behaviours are done. " + ", ".join(
        f"{name} {percent(n[1], n[0])}" for name, _, n in rows + aside
    )
    text = lambda x, y, s, size, ink, more="": (
        f'<text x="{x}" y="{y}" font-size="{size}" fill="{look[ink]}" {more}>{s}</text>'
    )
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {height}" width="{WIDTH}" height="{height}" role="img" aria-label="{alt}" font-family="{FONT}">',
        f"<title>{alt}</title>",
        text(0, 36, percent(done, all_), 34, "ink", 'font-weight="600"'),
        text(0, 58, "of vanilla, all types", 13, "soft"),
        text(LEFT + BAR, 58, f"{done:,} of {all_:,} behaviours", 13, "soft", 'text-anchor="end"'),
    ]
    # Every type takes the share of the whole which it has done, with a thin gap between two.
    whole = []
    for _, colour, n in rows + [x for x in aside if x[2][1]]:
        width = n[1] / all_ * BAR
        whole += [(max(width - 1.5, 0.5), colour, 1), (1.5, look["track"], 1)]
    out += bar(LEFT, 20, 22, whole, look["track"], "all")
    line = 92 + ROW * len(rows) + GAP - 14
    out.append(text(0, line, "Few servers need these", 12, "soft"))
    for i, (name, colour, n) in enumerate(rows + aside):
        y = 92 + ROW * i + (GAP if i >= len(rows) else 0)
        out.append(text(0, y + 11, name, 14, "ink"))
        parts = [(n[1] / n[0] * BAR, colour, 1), (n[2] / n[0] * BAR, colour, 0.35)]
        out += bar(LEFT, y, 14, parts, look["track"], f"t{i}")
        out.append(text(LEFT + BAR + 14, y + 12, percent(n[1], n[0]), 14, "ink", 'font-weight="600"'))
        out.append(text(WIDTH, y + 12, f"{n[1]:,} / {n[0]:,}", 12, "soft", 'text-anchor="end"'))
    out.append(text(LEFT, height - 6, "Full colour: done and tested. Pale: in progress, not counted.", 12, "soft"))
    pathlib.Path(f"docs/images/status-{mode}.svg").write_text("\n".join(out + ["</svg>", ""]), encoding="utf-8", newline="\n")
    return done, all_


def recount():
    path = pathlib.Path("docs/PARITY.md")
    text = path.read_bytes().decode()
    names = re.findall(r"\| \[[^\]]+\]\(parity/([^)]+)\.md\) \|", text)
    drawn = [domain for _, domains, _, _ in TYPES for domain in domains]
    assert sorted(names) == sorted(drawn), "a domain is in the list or in the bars, not in both"
    for domain in names:
        n = total([domain])
        text = re.sub(rf"(\(parity/{domain}\.md\) \|) \d+ \| \d+ \|", rf"\1 {n[0]} | {n[1]} |", text)
    n = total(names)
    text = re.sub(r"(\| \*\*Total\*\* \|) \*\*\d+\*\* \| \*\*\d+\*\* \|", rf"\1 **{n[0]}** | **{n[1]}** |", text)
    path.write_bytes(text.encode())


if __name__ == "__main__":
    recount()
    draw("light")
    done, all_ = draw("dark")
    print(f"{done} of {all_}: {percent(done, all_)}")
