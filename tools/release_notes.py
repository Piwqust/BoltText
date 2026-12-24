"""The text of a release: what CHANGELOG.md says about a version, and how to check a download.

    python tools/release_notes.py 0.4.0 CHANGELOG.md > notes.md
"""
import re
import sys
from pathlib import Path

CHECK = """
---

`SHA256SUMS.txt` has the checksums of all files. That a file was made by this repository can be asked with
`gh attestation verify <file> --repo Piwqust/Letterpin`. The first start on each system:
[docs/INSTALL.md](https://github.com/Piwqust/Letterpin/blob/v{version}/docs/INSTALL.md).
"""


def main():
    version, file = sys.argv[1], Path(sys.argv[2])
    text = file.read_text(encoding="utf-8")
    part = re.search(rf"^## \[{re.escape(version)}\][^\n]*\n(.*?)(?=^## |^\[[^\]\n]+\]: |\Z)", text, re.M | re.S)
    if not part or not part.group(1).strip():
        sys.exit(f"{file} says nothing about {version}")
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    print(part.group(1).strip())
    print(CHECK.format(version=version), end="")


if __name__ == "__main__":
    main()
