"""THIRD-PARTY-NOTICES.md: every crate that is compiled into BoltText on any of its systems, or into its installer for Windows (not
what only the tests need), its licence and the texts of the licences, and what the program carries besides crates. The texts are
read from the sources of the crates in the local Cargo registry: run `cargo fetch` first.

    cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc --filter-platform aarch64-apple-darwin \\
        --filter-platform x86_64-apple-darwin --filter-platform x86_64-unknown-linux-gnu \\
        --filter-platform aarch64-unknown-linux-gnu > meta.json
    python tools/third_party.py meta.json THIRD-PARTY-NOTICES.md
"""
import collections
import hashlib
import json
import re
import sys
from pathlib import Path

SHIPPED = ("bolttext", "bolttext-setup")
COPYRIGHT = re.compile(r"^\s*(copyright\b|\(c\)|©)", re.I)
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)([-_.].*)?$", re.I)

BUNDLED = """\
## Not from crates

| What | Where | Licence |
| --- | --- | --- |
| Inter and Inter Display, © 2016 The Inter Project Authors (https://github.com/rsms/inter) | `crates/app/assets/fonts/`, cut to fewer letters | SIL Open Font License 1.1 (`crates/app/assets/fonts/OFL.txt`) |
| Onest, © 2021 The Onest Project Authors (https://github.com/googlefonts/onest) | `tools/brand/`; its letters as shapes in the name, the icon and the icons of files | SIL Open Font License 1.1 (`tools/brand/OFL.txt`) |
| JetBrains Mono, © 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono) | `crates/app/assets/fonts/`, cut to fewer letters | SIL Open Font License 1.1 |
| Noto Serif, © 2022 The Noto Project Authors (https://github.com/notofonts/latin-greek-cyrillic) | `crates/app/assets/fonts/`, cut to fewer letters | SIL Open Font License 1.1 |
| KaTeX and its fonts, © 2013-2020 Khan Academy and other contributors | inside the crate `katex-native` | MIT; the fonts SIL Open Font License 1.1 |
| Lucide icons, © Lucide Icons and Contributors; those that come from Feather © 2013-present Cole Bemis | inside the crate `gpui-kit-assets` | ISC; the ones from Feather MIT |
| Definitions of languages for the colours of code, by their many authors | inside the crate `two-face` | MIT, BSD, Apache-2.0 and others: [the full list](https://github.com/CosmicHorrorDev/two-face/blob/main/generated/acknowledgements_full.md) |
| The window of Windows and the drawing with Direct3D, Metal and wgpu from GPUI, © Zed Industries and contributors, with small changes | `vendor/` | Apache-2.0 (the text stands in each folder) |
| The controls gpui-component from GPUI Kit, © Longbridge and contributors, with a change in the menus | `vendor/gpui-component/` | Apache-2.0 (the text stands in the folder) |
| The rope ropey, © 2023 Nathan Vegdahl, with one addition | `vendor/ropey/` | MIT or Apache-2.0 (the texts stand in the folder) |

The idea and the set of functions come from [MarkText](https://github.com/marktext/marktext) (MIT). No code of it is in here.
"""


def main():
    meta = json.load(open(sys.argv[1], encoding="utf-8-sig"))
    out = Path(sys.argv[2])
    pk = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    ws = set(meta["workspace_members"])
    roots = [i for i in ws if pk[i]["name"] in SHIPPED]
    seen, stack = set(), list(roots)
    while stack:
        i = stack.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            if {k["kind"] for k in d["dep_kinds"]} - {"dev"}:
                stack.append(d["pkg"])

    # A crate kept in vendor/ with a small change is still somebody else's.
    theirs = lambda p: p["source"] is not None or "vendor" in Path(p["manifest_path"]).parts
    crates = sorted((pk[i] for i in seen if theirs(pk[i])),
                    key=lambda p: (p["name"].lower(), p["version"]))
    local = sorted((pk[i] for i in seen if not theirs(pk[i])), key=lambda p: p["name"])

    by_text = collections.OrderedDict()   # sha -> (text, [crate names])
    missing = []
    for p in crates:
        root = Path(p["manifest_path"]).parent
        files = sorted(f for f in root.iterdir() if f.is_file() and LICENSE_FILE.match(f.name))
        if p.get("license_file"):
            lf = root / p["license_file"]
            if lf.is_file() and lf not in files:
                files.append(lf)
        if not files:
            missing.append(p)
        for f in files:
            text = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
            # Same licence, different copyright lines: the text is kept once and each crate's
            # own copyright lines are listed with it, so every notice is still reproduced.
            lines = text.split("\n")
            own = [ln.strip() for ln in lines if COPYRIGHT.match(ln)]
            body = "\n".join(ln for ln in lines if not COPYRIGHT.match(ln)).strip()
            key = hashlib.sha256(re.sub(r"\s+", " ", body).encode()).hexdigest()
            entry = by_text.setdefault(key, [body, []])
            who = f"{p['name']} {p['version']}"
            entry[1].append(who + (": " + "; ".join(own) if own else ""))

    lic_count = collections.Counter(p.get("license") or "see licence file" for p in crates)
    L = []
    L.append("# Third-party notices\n")
    L.append("BoltText itself is under the MIT License (`LICENSE`). The programs built from this repository contain what is "
             "listed below, each under its own licence. `tools/third_party.py` writes this file; run it again when the "
             "dependencies change.\n")
    L.append(BUNDLED)
    L.append(f"## Crates from crates.io ({len(crates)})\n")
    L.append("By licence expression (as each crate declares it):\n")
    L.append("| Licence | Crates |\n| --- | --- |")
    for lic, n in lic_count.most_common():
        L.append(f"| {lic} | {n} |")
    L.append("")
    L.append("<details>\n<summary>Every crate, its version and licence</summary>\n")
    L.append("| Crate | Version | Licence | Repository |\n| --- | --- | --- | --- |")
    for p in crates:
        L.append(f"| {p['name']} | {p['version']} | {p.get('license') or 'see licence file'} | "
                 f"{p.get('repository') or ''} |")
    L.append("\n</details>\n")
    if missing:
        L.append("Crates that ship no licence file of their own (their licence is the SPDX "
                 "expression above; the standard texts are in this file): " +
                 ", ".join(f"{p['name']} {p['version']}" for p in missing) + ".\n")
    L.append("## Licence texts\n")
    L.append("Each licence text as the crates ship it, given once, followed by the crates that "
             "carry it and their own copyright lines.\n")
    for n, (text, names) in enumerate(by_text.values(), 1):
        first = text.split("\n", 1)[0].strip()[:70] or "Licence"
        names = sorted(set(names))
        L.append(f"### {n}. {first}\n")
        L.append(f"Used by {len(names)} crate(s), with their copyright lines:\n")
        L.extend(f"- {x}" for x in names)
        L.append("")
        L.append("```text\n" + text.replace("```", "'''") + "\n```\n")
    out.write_text("\n".join(L), encoding="utf-8", newline="\n")
    print(f"{out}: {len(crates)} crates, {len(local)} local, {len(by_text)} distinct licence texts, "
          f"{len(missing)} crates without a licence file, {out.stat().st_size / 1e3:.0f} KB")


if __name__ == "__main__":
    main()
