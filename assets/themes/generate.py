# Usage: python generate.py <gpui-component default-theme.json> <out git-eze.json>
# Generates assets/themes/git-eze.json from four palettes (plus ten graph lane colours each), reusing gpui-component's own syntax
# highlight blocks, and checks WCAG contrast of the text tokens.
import json
import sys

src = json.load(open(sys.argv[1], encoding="utf-8"))
hl = {t["mode"]: t["highlight"] for t in src["themes"]}


def lum(h):
    h = h.lstrip("#")[:6]
    r, g, b = [int(h[i : i + 2], 16) / 255 for i in (0, 2, 4)]
    f = lambda c: c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)


def ratio(a, b):
    la, lb = sorted([lum(a), lum(b)], reverse=True)
    return (la + 0.05) / (lb + 0.05)


P = {
    "Git-eze Dark": dict(
        mode="dark",
        bg="#17191e",
        side="#1c1f26",
        panel="#20242c",
        border="#2c313b",
        fg="#e6e9ee",
        muted="#a0a8b4",
        hover="#252a33",
        active="#2a3d5c",
        activeb="#3d6fb8",
        primary="#e8763c",
        pfg="#17191e",
        ring="#3d6fb8",
        input="#606773",
        yellow="#e5be4a",
        green="#56c98f",
        red="#ff8f8f",
        blue="#62aefc",
        magenta="#c58af9",
        lanes=[
            "#4f9dff",
            "#e8763c",
            "#3fc58a",
            "#d36ad6",
            "#e5be4a",
            "#2ec4c4",
            "#ff6b8b",
            "#9b8cff",
            "#a3d65c",
            "#f29e4c",
        ],
    ),
    "Git-eze Light": dict(
        mode="light",
        bg="#ffffff",
        side="#f5f6f8",
        panel="#f8f9fa",
        border="#dadee4",
        fg="#1f2328",
        muted="#57606a",
        hover="#eef1f4",
        active="#dbe8fc",
        activeb="#2f6fd6",
        primary="#b84f1a",
        pfg="#ffffff",
        ring="#2f6fd6",
        input="#8c939c",
        yellow="#8c5e00",
        green="#166c2f",
        red="#b42228",
        blue="#0a63c9",
        magenta="#8250df",
        lanes=[
            "#0a63c9",
            "#c2571a",
            "#1a7f37",
            "#a33ea6",
            "#8c6400",
            "#0e7c86",
            "#c7254e",
            "#5b4fd6",
            "#4d7a12",
            "#b35900",
        ],
    ),
    "Midnight": dict(
        mode="dark",
        bg="#0e1525",
        side="#111a2d",
        panel="#142035",
        border="#223150",
        fg="#e4eaf5",
        muted="#98a6c0",
        hover="#18253f",
        active="#1e3a68",
        activeb="#4f8cff",
        primary="#5b95ff",
        pfg="#0b1220",
        ring="#4f8cff",
        input="#546483",
        yellow="#f2c84b",
        green="#4fd1a0",
        red="#ff7b86",
        blue="#6fb0ff",
        magenta="#d199ff",
        lanes=[
            "#6fb0ff",
            "#ff9f5a",
            "#4fd1a0",
            "#e07ee6",
            "#f2c84b",
            "#3fd0d6",
            "#ff7b9c",
            "#a99bff",
            "#b4e06a",
            "#ffb86b",
        ],
    ),
    "Paper": dict(
        mode="light",
        bg="#fbf8f1",
        side="#f3eee3",
        panel="#f7f3ea",
        border="#e0d8c7",
        fg="#2b2620",
        muted="#625949",
        hover="#efe8da",
        active="#eadcbf",
        activeb="#9a6a1f",
        primary="#80520f",
        pfg="#ffffff",
        ring="#9a6a1f",
        input="#978e7c",
        yellow="#7a5200",
        green="#25652a",
        red="#b0281f",
        blue="#1e5bb8",
        magenta="#7a3fb0",
        lanes=[
            "#1e5bb8",
            "#b04e14",
            "#2c7330",
            "#93368f",
            "#7a5a00",
            "#0b6f78",
            "#b0263f",
            "#5a48c2",
            "#4b6e10",
            "#9c4d00",
        ],
    ),
}
themes = []
for name, p in P.items():
    dark = p["mode"] == "dark"
    for k in ("fg", "muted", "yellow", "green", "red", "blue"):
        for bgk in ("bg", "side", "active"):
            r = ratio(p[k], p[bgk])
            need = 4.5
            if r < need:
                print(f"LOW {name} {k} on {bgk}: {r:.2f}", file=sys.stderr)
    # Non-text (WCAG 1.4.11): a field's outline and the scrollbar thumb at 3:1 on the page.
    if ratio(p["input"], p["bg"]) < 3.0:
        print(f"LOW input {name}", file=sys.stderr)
    for lc in p["lanes"]:
        if ratio(lc, p["bg"]) < 3.0:
            print(f"LOW lane {name} {lc}: {ratio(lc, p['bg']):.2f}", file=sys.stderr)
    print(f"{name}: primary text {ratio(p['pfg'], p['primary']):.2f}", file=sys.stderr)
    c = {
        "background": p["bg"],
        "foreground": p["fg"],
        "border": p["border"],
        "muted.background": p["panel"],
        "muted.foreground": p["muted"],
        "accent.background": p["hover"],
        "accent.foreground": p["fg"],
        "accordion.background": p["bg"],
        "caret": p["fg"],
        "group_box.background": p["panel"],
        "group_box.foreground": p["fg"],
        "list.background": p["bg"],
        "list.hover.background": p["hover"],
        "list.active.background": p["active"],
        "list.active.border": p["activeb"],
        "list.even.background": p["panel"],
        "list.head.background": p["side"],
        "list.highlight.foreground": p["blue"],
        "popover.background": p["panel"] if dark else p["bg"],
        "popover.foreground": p["fg"],
        "primary.background": p["primary"],
        "primary.foreground": p["pfg"],
        "primary.hover.background": p["primary"] + "e6",
        "primary.active.background": p["primary"] + "cc",
        "secondary.background": p["panel"],
        "secondary.foreground": p["fg"],
        "secondary.hover.background": p["hover"],
        "secondary.active.background": p["active"],
        "input.border": p["input"],
        "ring": p["ring"],
        "link": p["blue"],
        "link.hover": p["blue"],
        "link.active": p["blue"],
        "selection.background": p["activeb"] + "55",
        "sidebar.background": p["side"],
        "sidebar.foreground": p["fg"],
        "sidebar.border": p["border"],
        "sidebar.accent.background": p["hover"],
        "sidebar.accent.foreground": p["fg"],
        "sidebar.primary.background": p["primary"],
        "sidebar.primary.foreground": p["pfg"],
        "tab_bar.background": p["side"],
        "tab.background": "#00000000",
        "tab.foreground": p["muted"],
        "tab.active.background": p["bg"],
        "tab.active.foreground": p["fg"],
        "title_bar.background": p["side"],
        "title_bar.border": p["border"],
        "status_bar.background": p["side"],
        "status_bar.border": p["border"],
        "table.background": p["bg"],
        "table.head.foreground": p["muted"],
        "table.row.border": p["border"],
        "scrollbar.background": "#00000000",
        "scrollbar.thumb.background": p["muted"] + "b3",
        "scrollbar.thumb.hover.background": p["muted"] + "e6",
        "skeleton.background": p["panel"],
        "switch.background": p["input"],
        "drag.border": p["activeb"],
        "drop_target.background": p["activeb"] + "33",
        "window.border": p["border"],
        "overlay": "#00000055" if dark else "#00000022",
        "chart.1": p["lanes"][0],
        "chart.2": p["lanes"][1],
        "chart.3": p["lanes"][2],
        "chart.4": p["lanes"][3],
        "chart.5": p["lanes"][4],
        "success.background": p["green"],
        "success.foreground": p["pfg"] if dark else "#ffffff",
        "danger.background": p["red"],
        "danger.foreground": p["bg"] if dark else "#ffffff",
        "warning.background": p["yellow"],
        "warning.foreground": p["bg"] if dark else "#ffffff",
        "info.background": p["blue"],
        "info.foreground": p["bg"] if dark else "#ffffff",
        "base.red": p["red"],
        "base.red.light": p["red"] + "33",
        "base.green": p["green"],
        "base.green.light": p["green"] + "33",
        "base.yellow": p["yellow"],
        "base.yellow.light": p["yellow"] + "33",
        "base.blue": p["blue"],
        "base.blue.light": p["blue"] + "33",
        "base.magenta": p["magenta"],
        "base.magenta.light": p["magenta"] + "33",
        "base.cyan": p["blue"],
        "base.cyan.light": p["blue"] + "33",
    }
    h = json.loads(json.dumps(hl[p["mode"]]))
    h["editor.background"] = p["bg"]
    h["editor.active_line.background"] = p["hover"]
    h["created"] = p["green"]
    h["deleted"] = p["red"]
    h["modified"] = p["yellow"]
    themes.append(
        {
            "name": name,
            "mode": p["mode"],
            "colors": c,
            "highlight": h,
            "lanes": p["lanes"],
        }
    )
out = {"name": "Git-eze", "author": "Git-eze", "themes": themes}
json.dump(out, open(sys.argv[2], "w", encoding="utf-8", newline="\n"), indent=2)
