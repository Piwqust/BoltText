"""The text of a release: its page with pictures, if there is one, what CHANGELOG.md says about the version, and how to check a
download.

    python tools/release_notes.py 0.6.1 CHANGELOG.md > notes.md

The page is docs/releases/<version>.md, and its pictures lie in the folder of that name. There they have short names; for GitHub
they get whole addresses, at the commit that is released (GITHUB_SHA) or at its tag. A line `{downloads}` becomes the links to the files.
"""
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPO = "Piwqust/BoltText"
CHECK = """
---

`SHA256SUMS.txt` has the checksums of all files. That a file was made by this repository can be asked with
`gh attestation verify <file> --repo {repo}`. The first start on each system:
[docs/INSTALL.md](https://github.com/{repo}/blob/v{version}/docs/INSTALL.md).
"""


DOWNLOADS = (("Windows", "bolttext-setup.exe"), ("Mac", "bolttext-macos-universal.dmg"), ("Linux", "bolttext-linux-x86_64.AppImage"))


def in_one(text):
    """A paragraph and an item of a list in one line each: on the page of a release GitHub breaks a line where the file does."""
    out, code = [], False
    for line in text.split("\n"):
        fence = line.lstrip().startswith("```")
        begins = not line.strip() or fence or re.match(r"\s*([-*+] |\d+\. |#|>|\||<|---)", line)
        if out and out[-1].strip() and not (code or begins) and not re.match(r"\s*(#|\||<|---|```)", out[-1]):
            out[-1] += " " + line.strip()
        else:
            out.append(line)
        code ^= fence
    return "\n".join(out)


def page(version):
    """The page with whole addresses, or nothing. A picture that is not there stops the release, and not a reader."""
    file = ROOT / f"docs/releases/{version}.md"
    if not file.is_file():
        return ""
    at = f"https://raw.githubusercontent.com/{REPO}/{os.environ.get('GITHUB_SHA') or 'v' + version}/docs/releases/"

    def whole(found):
        if not (file.parent / found[2]).is_file():
            sys.exit(f"{file.name}: there is no {found[2]}")
        return f"{found[1]}{at}{found[2]}"

    text = re.sub(rf"""((?:src|srcset)="|\]\()({re.escape(version)}/[^")\s]+)""", whole, file.read_text(encoding="utf-8"))
    links = " · ".join(f"[{name}](https://github.com/{REPO}/releases/download/v{version}/{file})" for name, file in DOWNLOADS)
    return text.replace("{downloads}", f"**{links}**, or press **Update** in BoltText.").strip() + "\n\n"


def main():
    version, file = sys.argv[1], Path(sys.argv[2])
    text = file.read_text(encoding="utf-8")
    part = re.search(rf"^## \[{re.escape(version)}\][^\n]*\n(.*?)(?=^## |^\[[^\]\n]+\]: |\Z)", text, re.M | re.S)
    if not part or not part.group(1).strip():
        sys.exit(f"{file} says nothing about {version}")
    head = page(version)
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    print(in_one(head + ("## All that changed\n\n" if head else "") + part.group(1).strip()))
    print(in_one(CHECK.format(version=version, repo=REPO)), end="")


if __name__ == "__main__":
    main()
