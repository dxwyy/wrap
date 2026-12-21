#!/usr/bin/env bash
# Fails if the repository tracks something it must never contain:
#  - a binary file (executables, images, archives, fonts...), except PNG
#    screenshots in docs/screenshots/ used by the README;
#  - a file extracted from the game (packages, textures, sounds, models);
#  - minified code.
# Run from the repository root. Used by CI on every push.
set -euo pipefail

fail=0

game_ext='\.(upk|u|umap|udk|tfc|bnk|wem|pck|dds|tga|psk|pskx|psa|fbx|uasset|uexp|pak|utoc|ucas|bak)$'
game=$(git ls-files | grep -iE "$game_ext" || true)
if [ -n "$game" ]; then
  echo "Game files tracked:"; echo "$game"; fail=1
fi

# git's own binary detection: "-" in numstat means binary content.
binary=""
while IFS= read -r -d '' f; do
  # Only exception: README screenshots, and only if they really are PNGs.
  if [[ "$f" == docs/screenshots/*.png ]] && [ "$(head -c 8 "$f" | od -An -tx1 | tr -d ' \n')" = "89504e470d0a1a0a" ]; then
    continue
  fi
  if { git diff --no-index --numstat /dev/null "$f" 2>/dev/null || true; } | grep -q "^-"; then
    binary+="$f"$'\n'
  fi
done < <(git ls-files -z)
if [ -n "$binary" ]; then
  echo "Binary files tracked:"; printf '%s' "$binary"; fail=1
fi

# Minified code: a .js/.css line longer than 1000 characters.
minified=$(git ls-files '*.js' '*.css' | xargs awk 'length > 1000 { print FILENAME; nextfile }' || true)
if [ -n "$minified" ]; then
  echo "Minified-looking files tracked:"; echo "$minified"; fail=1
fi

if [ "$fail" -eq 0 ]; then
  echo "OK: no binary, no game file, no minified code."
fi
exit "$fail"
