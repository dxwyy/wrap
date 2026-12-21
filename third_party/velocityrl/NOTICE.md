# VelocityRL (formerly RLItemMod)

- Project: https://github.com/bitsfdb/VelocityRL (https://github.com/bitsfdb/RLItemMod redirects there)
- Author: bits (@bitsfdb) and contributors
- Licence: GNU GPL v3.0 (see `LICENSE` in this folder)

## What Wrap reuses

| Wrap file | Origin |
|---|---|
| `src-tauri/resources/items.json` | Derived from `resources/items.json` by `tools/build_items.py` (8 categories kept, thumbnail URLs removed). VelocityRL's own app also pulls this list from https://github.com/CrunchyRL/RLUPKTools. |
| `src-tauri/resources/keys.txt`, `keys_map.json` | Copied unchanged from `src-tauri/resources/`. |
| `src-tauri/src/upk/*` | Package parsing, header decryption and name-table renaming, adapted from `src-tauri/src/upk/` (parser, crypto, nametable, compression, package, legacy_swapper). Each adapted file says so in its header. |

Audited commit: `4fac734`.
