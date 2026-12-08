#!/usr/bin/env python3
"""Gömülü mağaza kataloğunun kurulum bilgileri Nova-Store ile aynı mı?

Nova-Store'da paket adları her hafta gerçek Arch / Ubuntu / Fedora /
Homebrew / nixpkgs listelerine karşı denetlenir (Package names iş akışı).
Nova ise kataloğun bir kopyasını `assets/store/` altına gömer. Kopya eski
kalırsa düzeltilmiş adlar Nova'ya hiç ulaşmaz (v0.3.3: pacman4console
`pacman -S` ile "hedef bulunamadı" verdi, oysa Nova-Store'da AUR olarak
düzeltilmişti).

Bu betik iki taraftaki ortak uygulamaların `install_method`,
`install_command` ve `install_notes` alanlarını karşılaştırır; fark varsa
1 ile çıkar. Yeni eklenen ya da silinen uygulamalar yalnızca bildirilir.
Düzeltmek için: `./tools/sync_store_catalog.sh`.

Kullanım:
  python3 tools/check_store_drift.py /path/to/Nova-Store
"""

from __future__ import annotations

import sys
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # pragma: no cover
    import tomli as tomllib  # type: ignore

ROOT = Path(__file__).resolve().parents[1]
FIELDS = ("install_method", "install_command", "install_notes")


def norm(value):
    if isinstance(value, str):
        return "\n".join(line.rstrip() for line in value.strip().splitlines())
    return value


def embedded() -> dict[str, dict]:
    apps: dict[str, dict] = {}
    for path in sorted((ROOT / "assets" / "store").glob("*.toml")):
        if path.name == "profiles.toml":
            continue
        with path.open("rb") as fh:
            for app in tomllib.load(fh).get("apps", []):
                apps[app["id"]] = app
    return apps


def upstream(store: Path) -> dict[str, dict]:
    apps: dict[str, dict] = {}
    for path in sorted((store / "apps").glob("*/*.toml")):
        with path.open("rb") as fh:
            app = tomllib.load(fh)
        apps[app["id"]] = app
    return apps


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    ours, theirs = embedded(), upstream(Path(sys.argv[1]))
    drift = 0
    for app_id in sorted(ours.keys() & theirs.keys()):
        for field in FIELDS:
            a, b = norm(ours[app_id].get(field)), norm(theirs[app_id].get(field))
            if a != b:
                drift += 1
                print(f"::error::{app_id}: {field} Nova-Store'dan farklı\n  gömülü:     {a!r}\n  Nova-Store: {b!r}")
    added = sorted(theirs.keys() - ours.keys())
    removed = sorted(ours.keys() - theirs.keys())
    if added:
        print(f"::notice::Nova-Store'da {len(added)} yeni uygulama var: {', '.join(added[:20])}")
    if removed:
        print(f"::notice::Nova-Store'da artık olmayan {len(removed)} uygulama: {', '.join(removed[:20])}")
    print(f"{len(ours.keys() & theirs.keys())} ortak uygulama, {drift} kurulum farkı")
    if drift:
        print("Düzeltmek için: ./tools/sync_store_catalog.sh", file=sys.stderr)
    return 1 if drift else 0


if __name__ == "__main__":
    sys.exit(main())
