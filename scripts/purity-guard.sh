#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# tidy-3dfigure is a pure core: bytes in, values out.
# Fails if its source names the file system, the network, processes, the environment or the clock.
# Each file is read as one line, because rustfmt spreads a group over several. What is inside a
# group `std::{...}` is not worked out: the group is refused, and so are `std::*` and another name
# for std. Write one `use std::...;` per line.
# It finds honest mistakes, not code that hides: a comment between `std::` and `fs` gets past it.
# Usage: purity-guard.sh [repository directory]   (default: the directory above this script)
set -euo pipefail

dir="${1:-$(cd "$(dirname "$0")/.." && pwd)}"
src="$dir/crates/tidy-3dfigure/src"
start='(^|[^A-Za-z0-9_])'
end='([^A-Za-z0-9_]|$)'
pattern="${start}std ?:: ?((fs|net|process|env|time)$end|[{*])|${start}std as |${start}extern crate (self as )?std$end"

# A missing folder would pass in silence.
[ -d "$src" ] || { echo "no such folder: $src"; exit 1; }
list=$(find "$src" -name '*.rs')
[ -n "$list" ] || { echo "no Rust files in $src"; exit 1; }
bad=0
while IFS= read -r file; do
  text=$(tr -s '[:space:]' ' ' < "$file")
  # 1 is "not found"; anything above is a failure of grep itself.
  hits=$(grep -oE "$pattern.{0,40}" <<< "$text") || [ $? -eq 1 ]
  if [ -n "$hits" ]; then
    while IFS= read -r hit; do echo "$file: $hit"; done <<< "$hits"
    bad=1
  fi
done <<< "$list"
if [ "$bad" = 1 ]; then
  echo "tidy-3dfigure must not touch files, network, processes, environment or clock,"
  echo "and must name what it uses from std one by one (no group, no *, no other name)."
  exit 1
fi
echo "purity guard: ok"
