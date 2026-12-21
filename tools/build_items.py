#!/usr/bin/env python3
"""Build src-tauri/resources/items.json from VelocityRL's resources/items.json.

Keeps only cosmetic categories (car bodies only when paintable: Wrap
paints them but never swaps them), drops the duplicated snake_case
fields and every thumbnail URL (third-party images are never used), and writes
one item per line so the file stays readable and diffable.

Usage:
    python3 tools/build_items.py path/to/VelocityRL/resources/items.json
"""
import json
import sys
from pathlib import Path

# Upstream slot name -> Wrap category id
SLOTS = {
    "Body": "body",
    "Wheels": "wheels",
    "Rocket Boost": "boost",
    "Goal Explosion": "goal_explosion",
    "Trail": "trail",
    "Antenna": "antenna",
    "Topper": "topper",
    "Decal": "decal",
    "Player Banner": "banner",
    "Avatar Border": "avatar_border",
}

KEEP = [
    "ID", "Product", "Slot", "Quality", "Paintable", "AssetPackage",
    "AssetPath", "ObjectName", "ObjectClass", "IsMultiAssetPackage",
    "CompatibleBodyId", "CompatibleBodyName",
]


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    src = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    items = []
    for it in src["items"]:
        cat = SLOTS.get(it.get("Slot"))
        if not cat or not it.get("AssetPackage") or not it.get("Product"):
            continue
        if cat == "body" and not it.get("Paintable"):
            continue
        row = {k: it.get(k) for k in KEEP}
        row["Category"] = cat
        items.append(row)
    items.sort(key=lambda r: (r["Category"], r["Product"].lower(), r["ID"]))

    meta = {
        "source": "https://github.com/bitsfdb/VelocityRL (resources/items.json, GPL-3.0)",
        "game_version": src.get("meta", {}).get("game_version"),
        "total_items": len(items),
    }
    out = Path(__file__).resolve().parent.parent / "src-tauri" / "resources" / "items.json"
    with out.open("w", encoding="utf-8", newline="\n") as f:
        f.write('{\n"meta": ' + json.dumps(meta, ensure_ascii=False) + ',\n"items": [\n')
        f.write(",\n".join(json.dumps(r, ensure_ascii=False) for r in items))
        f.write("\n]\n}\n")
    print(f"wrote {len(items)} items to {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
