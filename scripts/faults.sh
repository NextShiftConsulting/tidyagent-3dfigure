#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# The tests are only worth something if wrong code fails them. Each fault is made in a copy, never
# in the checkout; it must build, and then a test must fail.
# Run by hand, not in CI. Usage: bash scripts/faults.sh
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -R Cargo.toml Cargo.lock crates "$work/"
cp -R crates "$work/clean"

# Builds first: a fault that does not compile proves nothing. Old output is removed first.
run() { # name
  rm -f "$work/build.txt" "$work/out.txt"
  local args=(--locked --manifest-path "$work/Cargo.toml" --target-dir "$work/target" -p tidy-3dfigure)
  if ! cargo test "${args[@]}" --no-run > "$work/build.txt" 2>&1; then
    echo "DOES NOT BUILD: $1"; cat "$work/build.txt"; exit 1
  fi
  cargo test "${args[@]}" --no-fail-fast > "$work/out.txt" 2>&1
}

count=0
missed=0
fault() { # name, file, exact text, replacement
  local file="$work/crates/tidy-3dfigure/$2" text rest failed
  text=$(cat "$file"; printf x)
  text=${text%x}
  rest=${text#*"$3"}
  if [ "$rest" = "$text" ] || [[ "$rest" == *"$3"* ]]; then
    echo "FAULT NOT MADE: $1 (the text must be in $2 exactly once)"; exit 1
  fi
  printf '%s' "${text%%"$3"*}$4$rest" > "$file"
  count=$((count + 1))
  if run "$1"; then
    echo "NOT CAUGHT: $1"; missed=$((missed + 1))
  else
    failed=$(sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' "$work/out.txt" | sort -u | tr '\n' ' ')
    [ -n "$failed" ] || { echo "FAILED FOR ANOTHER REASON: $1"; cat "$work/out.txt"; exit 1; }
    echo "caught: $1: $failed"
  fi
  cp "$work/clean/tidy-3dfigure/$2" "$file"
}

run "unchanged" || { echo "the unchanged code fails its tests"; cat "$work/out.txt"; exit 1; }
echo "passes: unchanged"

f=src/lib.rs
fault "line numbers from 0" $f 'number: i + 1,' 'number: i,'
fault "a bad line not reported" $f 'report(Problem::LineUnparsed);' 'let _ = Problem::LineUnparsed;'
fault "bad letters not reported" $f 'report(Problem::NotUtf8);' 'let _ = Problem::NotUtf8;'
fault "an empty line reported" $f '"" => continue,' '"" => report(Problem::LineUnparsed),'
fault "two codes for one problem" $f 'Self::NotUtf8 => Self::ALL_CODES[0]' 'Self::NotUtf8 => Self::ALL_CODES[1]'
fault "a longer command taken for !KEYWORDS" $f '.filter(|list| list.starts_with(char::is_whitespace))' '.filter(|_| true)'
fault "a code missing from the list" outcomes.toml 'tidy.3dfigure/line.unparsed' 'tidy.3dfigure/line.unparsed2'
f=src/colour.rs
fault "red and blue swapped" $f 'let [_, r, g, b] = n' 'let [_, b, g, r] = n'
fault "five digits taken for RGB" $f '(digits.len() == 6).then' '(digits.len() >= 5).then'
fault "a plus sign taken for a digit" $f 'digits.chars().all(|c| c.is_digit(base))' 'digits.chars().all(|c| c.is_digit(base) || c == '"'+'"')'
fault "16 is an ordinary colour" $f '16 => Self::InUse,' '17 => Self::InUse,'
fault "24 takes the main colour" $f 'Ok(Colour::plain(current.edge))' 'Ok(Colour::plain(current.value))'
fault "five digits taken for a direct colour" $f 'let six = digits.len() == 6;' 'let six = digits.len() >= 5;'
fault "0x3 taken for a direct colour" $f 'text.strip_prefix("0x2")' 'text.strip_prefix("0x2").or_else(|| text.strip_prefix("0x3"))'
fault "a second definition counts" $f 'if table.colours.contains_key(&code) =>' 'if false && table.colours.contains_key(&code) =>'
fault "an unknown colour becomes the one in use" $f 'self.get(n).cloned().ok_or(Problem::ColourUnknown)' 'Ok(self.get(n).unwrap_or(current).clone())'
fault "an unknown edge becomes black" $f 'self.get(n).ok_or(Problem::ColourUnknown)?.value' 'self.get(n).map_or(Rgb([0; 3]), |c| c.value)'
fault "a colour is see-through by default" $f 'alpha.unwrap_or(255)' 'alpha.unwrap_or(0)'
fault "a tag may stand twice" $f 'if twice {' 'if twice && false {'
fault "small letters not read" $f 'tag.to_ascii_uppercase()' 'tag.to_string()'
fault "bad definitions not reported" $f 'Err(problem) => problems.push(problem),' 'Err(_) => {}'
fault "a capital X read in RGB" $f '.or_else(|| text.strip_prefix("0x"))?' '.or_else(|| text.strip_prefix("0x")).or_else(|| text.strip_prefix("0X"))?'
fault "an edge that is no number called unknown" $f 'match ColourRef::parse(text).ok_or(Problem::LineUnparsed)?' 'match ColourRef::parse(text).ok_or(Problem::ColourUnknown)?'
fault "an edge with no colour takes 16's" $f 'self.get(n).ok_or(Problem::ColourUnknown)?.value' 'self.get(n).or(self.get(16)).ok_or(Problem::ColourUnknown)?.value'
fault "an edge may name 16" $f 'ColourRef::InUse | ColourRef::InUseEdge => Err(Problem::ColourUnknown)' 'ColourRef::InUse => Ok(self.get(16).ok_or(Problem::ColourUnknown)?.value), ColourRef::InUseEdge => Err(Problem::ColourUnknown)'
fault "an edge may name 24" $f 'ColourRef::InUse | ColourRef::InUseEdge => Err(Problem::ColourUnknown)' 'ColourRef::InUseEdge => Ok(self.get(24).ok_or(Problem::ColourUnknown)?.value), ColourRef::InUse => Err(Problem::ColourUnknown)'
fault "another list exported" src/lib.rs 'include_str!("../outcomes.toml")' 'include_str!("../Cargo.toml")'
echo "$count faults, $missed not caught"
[ "$missed" -eq 0 ]
