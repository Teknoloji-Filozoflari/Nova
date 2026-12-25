#!/usr/bin/env python3
"""assets/content/packages.toml içindeki adları resmî listelerde arar.

winget kimlikleri Microsoft'un kaynağında, Homebrew formülleri Homebrew'un,
Termux paketleri Termux'un ana deposunda olmalı. Formül macOS için hazır
derlenmiş olmalı ve bırakılmış olmamalı. Termux dosya listesi de yayımladığı için paketin mağazadaki
programı gerçekten getirdiği de denetlenir.

Kullanım: python3 tools/check_packages.py
Yalnız standart kitaplık kullanır, listeleri indirir, hiçbir şey yazmaz.
"""

import gzip
import io
import json
import re
import sqlite3
import sys
import tempfile
import tomllib
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WINGET = "https://cdn.winget.microsoft.com/cache/source2.msix"
BREW = "https://formulae.brew.sh/api/formula.json"
TERMUX = "https://packages.termux.dev/apt/termux-main/dists/stable"
USR = "data/data/com.termux/files/usr/"


def download(url: str) -> bytes:
    with urllib.request.urlopen(url, timeout=60) as answer:
        return answer.read()


def winget_ids() -> set[str]:
    package = zipfile.ZipFile(io.BytesIO(download(WINGET)))
    with tempfile.TemporaryDirectory() as folder:
        index = Path(folder) / "index.db"
        index.write_bytes(package.read("Public/index.db"))
        base = sqlite3.connect(index)
        try:
            return {row[0] for row in base.execute("SELECT id FROM packages")}
        finally:
            base.close()


def brew_formulae() -> set[str]:
    """macOS'ta derlemeden kurulan, bırakılmamış formüller."""
    names = set()
    for formula in json.loads(download(BREW)):
        files = formula["bottle"].get("stable", {}).get("files", {})
        ready = any("linux" not in system for system in files)
        if ready and not formula["disabled"] and not formula["deprecated"]:
            names.add(formula["name"])
    return names


def termux_packages() -> set[str]:
    text = download(f"{TERMUX}/main/binary-aarch64/Packages").decode()
    return set(re.findall(r"^Package: (.+)$", text, re.M))


def termux_programs() -> dict[str, set[str]]:
    """Her paketin getirdiği programlar.

    `vim` gibi başka paketle aynı adı paylaşanlar `libexec/vim/vim` olarak
    durur; `bin` bağını kurulum sırasında `update-alternatives` koyar.
    """
    programs: dict[str, set[str]] = {}
    listing = gzip.decompress(download(f"{TERMUX}/Contents-aarch64.gz")).decode()
    for line in listing.splitlines():
        path, _, owners = line.rpartition(" ")
        path = path.strip().lstrip("/")
        if not path.startswith(USR):
            continue
        folder, _, program = path[len(USR):].rpartition("/")
        for owner in owners.split(","):
            name = owner.rsplit("/", 1)[-1]
            if folder in ("bin", f"libexec/{name}"):
                programs.setdefault(name, set()).add(program)
    return programs


def store_programs() -> dict[str, str]:
    programs = {}
    for file in (ROOT / "assets/store").glob("*.toml"):
        for app in tomllib.loads(file.read_text(encoding="utf-8")).get("apps", []):
            programs[app["id"]] = app.get("executable") or app["id"]
    return programs


def problems(packages, store, formulae, ids, names, programs) -> list[str]:
    found = []
    for app, name in packages["brew"].items():
        if name not in formulae:
            found.append(f"brew: {app}: {name} listede yok")
    for app, name in packages["winget"].items():
        if name not in ids:
            found.append(f"winget: {app}: {name} listede yok")
    for app, name in packages["pkg"].items():
        if name not in names:
            found.append(f"pkg: {app}: {name} listede yok")
        elif store.get(app) not in programs.get(name, set()):
            found.append(f"pkg: {app}: {name} paketinde {store.get(app)} yok")
    return found


def main() -> int:
    text = (ROOT / "assets/content/packages.toml").read_text(encoding="utf-8")
    packages = tomllib.loads(text)
    found = problems(
        packages,
        store_programs(),
        brew_formulae(),
        winget_ids(),
        termux_packages(),
        termux_programs(),
    )
    for line in found:
        print(line)
    if not found:
        counts = {name: len(names) for name, names in packages.items()}
        print("Hepsi yerinde:", counts)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
