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
  local args=(--locked --manifest-path "$work/Cargo.toml" --target-dir "$work/target")
  if ! cargo test "${args[@]}" --no-run > "$work/build.txt" 2>&1; then
    echo "DOES NOT BUILD: $1"; cat "$work/build.txt"; exit 1
  fi
  cargo test "${args[@]}" --no-fail-fast > "$work/out.txt" 2>&1
}

count=0
missed=0
fault() { # name, file, exact text, replacement
  local file="$work/crates/$2" text rest failed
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
  cp "$work/clean/$2" "$file"
}

run "unchanged" || { echo "the unchanged code fails its tests"; cat "$work/out.txt"; exit 1; }
echo "passes: unchanged"

f=tidy-3dfigure/src/lib.rs
fault "line numbers from 0" $f 'number: i + 1,' 'number: i,'
fault "a bad line not reported" $f 'report(Problem::LineUnparsed);' 'let _ = Problem::LineUnparsed;'
fault "bad letters not reported" $f 'report(Problem::NotUtf8);' 'let _ = Problem::NotUtf8;'
fault "an empty line reported" $f '"" => continue,' '"" => report(Problem::LineUnparsed),'
fault "two codes for one problem" $f 'Self::NotUtf8 => Self::ALL_CODES[0]' 'Self::NotUtf8 => Self::ALL_CODES[1]'
fault "a longer command taken for !KEYWORDS" $f '.filter(|list| list.starts_with(char::is_whitespace))' '.filter(|_| true)'
fault "a code missing from the list" tidy-3dfigure/outcomes.toml 'tidy.3dfigure/line.unparsed' 'tidy.3dfigure/line.unparsed2'
f=tidy-3dfigure/src/colour.rs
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
fault "another list exported" tidy-3dfigure/src/lib.rs 'include_str!("../outcomes.toml")' 'include_str!("../Cargo.toml")'

f=tidy-3dfigure/src/shape.rs
fault "rows of the turn read as the shift" $f 'placing: Placing { turn, shift }' 'placing: Placing { turn, shift: turn[0] }'
fault "a field too many allowed" $f 'rest.trim().is_empty().then_some(piece)' 'Some(piece)'
fault "endless numbers taken" $f 'number.is_finite()' 'true || number.is_finite()'
fault "names keep their capitals" $f 'text.trim_ascii().to_ascii_lowercase()' 'text.trim_ascii().to_string()'
fault "two kinds of slash" $f ".replace('\\\\', \"/\")" ''
fault "a name may lead out" $f '["", ".", ".."].contains(&step)' '[""].contains(&step)'
fault "a drive allowed" $f "[':', '\\0']" "['\\0']"
fault "bad lines not reported" $f 'Err(problem) => report(problem),' 'Err(_) => {}'
fault "bad letters in a shape not reported" $f 'report(Problem::NotUtf8);' 'let _ = Problem::NotUtf8;'
fault "several files in one not reported" $f '"FILE" => report(Problem::ManyInOne),' '"FILE" => {}'
fault "guides read as ends" $f 'guides: [point()?, point()?],' 'guides: { let g = [point()?, point()?]; [g[1], g[0]] },'

f=tidy-3dfigure/src/gather.rs
fault "a missing file not reported" $f '(None, None) => Problem::FileMissing,' '(None, None) => continue,'
fault "a file inside itself only when straight" $f '(Some(None), _) => Problem::FileInItself,' '(Some(None), _) => { if part != step.name { continue; } Problem::FileInItself }'
fault "used twice taken for inside itself" $f 'self.levels.insert(name, Some(levels));' ''
fault "bad pieces kept" $f 'problem.is_none()' 'true'
fault "bytes not limited" $f 'bytes.len() > self.limits.bytes_per_file' 'false'
fault "one byte too few" $f 'bytes.len() > self.limits.bytes_per_file' 'bytes.len() >= self.limits.bytes_per_file'
fault "one line too few" $f '.count() > self.limits.lines_per_file' '.count() >= self.limits.lines_per_file'
fault "one file too many" $f 'self.files.len() == self.limits.files' 'self.files.len() == self.limits.files + 1'
fault "only the first way down counts" $f 'self.open.len() + levels > self.limit' 'false && self.open.len() + levels > self.limit'
fault "one level too few" $f 'if self.open.len() == self.limit {' 'if self.open.len() + 1 == self.limit {'
fault "only the last smaller part counts" $f 'above.below = above.below.max(levels);' 'above.below = levels;'
fault "a part met again does not count" $f 'step.below = step.below.max(*levels);' ''
fault "bytes together not limited" $f 'bytes.len() > limit - self.bytes' 'false'
fault "bytes together not added up" $f 'self.bytes += bytes.len();' ''
fault "one byte too few in all" $f 'bytes.len() > limit - self.bytes' 'bytes.len() >= limit - self.bytes'
fault "a file that nobody wanted taken" $f 'if !self.wanted.contains(name) {' 'if false {'
fault "the top's name kept in another spelling" $f 'library_name(top).unwrap_or_else(|_| top.to_string())' 'top.to_string()'
fault "another limit by default: bytes" $f 'bytes_per_file: 8 << 20,' 'bytes_per_file: 9 << 20,'
fault "another limit by default: bytes in all" $f 'bytes_in_all: 64 << 20,' 'bytes_in_all: 65 << 20,'
fault "another limit by default: lines" $f 'lines_per_file: 200_000,' 'lines_per_file: 200_001,'
fault "another limit by default: files" $f 'files: 20_000,' 'files: 20_001,'
fault "another limit by default: levels" $f 'levels: 32,' 'levels: 33,'
fault "the top's own pieces in the wrong order" $f 'shape.diagnostics.sort();' 'shape.diagnostics.reverse();'

f=tidy-3dfigure/src/shape.rs
fault "INVERTNEXT forgotten" $f 'invert_at = Some(line.number);' ''
fault "an unused INVERTNEXT not said" $f 'if let (Some(at), false) = (inverted, kind == "1") {' 'if let (Some(at), false) = (inverted, true) {'
fault "an INVERTNEXT at the end not said" $f 'if let Some(at) = invert_at {' 'if let Some(at) = invert_at.filter(|_| false) {'
fault "CERTIFY allowed after the first piece" $f 'if first && (started || certify || refused) {' 'if first && (certify || refused) {'
fault "CERTIFY allowed twice" $f 'if first && (started || certify || refused) {' 'if first && started {'
fault "a late winding certifies" $f 'if !started {' 'if true {'
fault "NOCERTIFY does not refuse" $f 'shape.certified = certify && !refused;' 'shape.certified = certify;'
fault "CW CLIP refused" $f ' | [w, "CLIP"]' ''
fault "INVERTNEXT does not certify" $f 'certify |= !started;' ''
fault "a part not known by its header" $f 'shape.part = ["Part", "Shortcut"].contains(&kind);' 'shape.part = false;'
fault "a shortcut is not a part" $f '["Part", "Shortcut"]' '["Part"]'
fault "an unofficial part is not a part" $f '.strip_prefix("Unofficial_")' '.strip_prefix("Unofficial-")'
fault "CW read as CCW" $f '"CW" => Some(CornerOrder::Cw),' '"CW" => Some(CornerOrder::Ccw),'
fault "turns not multiplied" $f '(0..3).map(|k| self.turn[r][k] * inner.turn[k][c]).sum()' 'inner.turn[r][c]'
fault "a shift not turned" $f 'let moved = self.apply(inner.shift);' 'let moved = [0, 1, 2].map(|i| inner.shift[i] + self.shift[i]);'
fault "y and z swapped in a turn" $f 'r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + s' 'r[0] * p[0] + r[1] * p[2] + r[2] * p[1] + s'

f=tidy-3dfigure/src/flat.rs
fault "a winding line ignored" $f 'FacingRule::Certify(Some(w)) | FacingRule::Order(w) => at.winding = w,' 'FacingRule::Certify(Some(_)) | FacingRule::Order(_) => {}'
fault "a winding counts in a file that is not certified" $f 'Piece::Facing(rule) if at.certified =>' 'Piece::Facing(rule) if true =>'
fault "NOCLIP ignored" $f 'FacingRule::NoClip => at.clip = false,' 'FacingRule::NoClip => {}'
fault "CLIP does not turn culling back on" $f 'at.clip = true;' ''
fault "a mirroring turn ignored" $f ' ^ (turn < 0.0)' ''
fault "INVERTNEXT ignored" $f '^ (*inverted && at.certified),' '^ (false && at.certified),'
fault "INVERTNEXT counts in a file that is not certified" $f '^ (*inverted && at.certified),' '^ *inverted,'
fault "inside out not passed down" $f 'at.inverted ^ (turn' 'false ^ (turn'
fault "the winding ignored when facing" $f 'let flip = (at.winding == CornerOrder::Cw) != at.inverted;' 'let flip = at.inverted;'
fault "inside out ignored when facing" $f 'let flip = (at.winding == CornerOrder::Cw) != at.inverted;' 'let flip = at.winding == CornerOrder::Cw;'
fault "a quad split the wrong way round" $f 'let (a, b, c) = (placed[0], next[0], next[1]);' 'let (a, b, c) = (next[0], placed[0], next[1]);'
fault "a file that is not certified is one-sided" $f 'at.above.certified && at.certified && at.clip;' 'at.above.certified && at.clip;'
fault "what is above not passed down" $f 'certified: at.above.certified && at.certified || shape.part,' 'certified: at.certified || shape.part,'
fault "no exception for parts" $f 'certified: at.above.certified && at.certified || shape.part,' 'certified: at.above.certified && at.certified,'
fault "NOCLIP above a part forgotten" $f 'culling: at.above.culling && at.clip && turn != 0.0,' 'culling: at.above.culling && turn != 0.0,'
fault "gathering not said" $f 'gathered.diagnostics.iter().cloned().collect();' 'BTreeSet::new();'
fault "a flat part is one-sided" $f 'at.clip && turn != 0.0,' 'at.clip,'
fault "a flat part not said" $f 'if turn == 0.0 {' 'if false {'
fault "a file that is not certified not said" $f 'if !shape.certified {' 'if false {'
fault "16 not passed down" $f '(ColourRef::InUse, _) => above,' '(ColourRef::InUse, _) => ColourRef::InUse,'
fault "24 takes the main colour" $f 'ColourRef::Given(listed.edge)' 'ColourRef::Given(listed.value)'
fault "24 of an unknown colour kept" $f 'let listed = colours.get(n).ok_or(Problem::ColourUnknown)?;' 'let Some(listed) = colours.get(n) else { return Ok(ColourRef::Listed(n)) };'
fault "24 of a direct colour not its own" $f '(ColourRef::InUseEdge, ColourRef::Given(rgb)) => ColourRef::Given(rgb),' '(ColourRef::InUseEdge, ColourRef::Given(_)) => ColourRef::InUseEdge,'
fault "edges not counted" $f '*count += 1;' ''
fault "an edge said every time" $f 'if *count == 1 {' 'if *count >= 1 {'
fault "every part line is a part of the top" $f 'let part = at.part.or_else(' 'let part = None.or_else('
fault "pieces not limited" $f 'if flat.pieces_placed > limits.pieces_placed {' 'if false {'
fault "one piece too few" $f 'if flat.pieces_placed > limits.pieces_placed {' 'if flat.pieces_placed >= limits.pieces_placed {'
fault "a determinant of the wrong sign" $f 'y[2] * z[0] - y[0] * z[2],' 'y[0] * z[2] - y[2] * z[0],'
fault "another limit by default: pieces" tidy-3dfigure/src/gather.rs 'const PIECES_PLACED: usize = 10_000_000;' 'const PIECES_PLACED: usize = 10_000_001;'

f=tidy-3dfigure-fs/src/lib.rs
fault "primitives before parts" $f '["parts", "p", "models"]' '["p", "parts", "models"]'
fault "models not looked in" $f 'const FOLDERS: [&str; 3] = ["parts", "p", "models"]' 'const FOLDERS: [&str; 2] = ["parts", "p"]'
fault "a file that cannot be read is called missing" $f 'Err(e) => return Err(unreadable(&path, e)),' 'Err(_) => continue,'
fault "a link may lead out" $f 'if !real.starts_with(&root) {' 'if false {'
fault "a folder taken for a file" $f 'real.metadata().map_err(|e| unreadable(&path, e))?.is_file()' 'true'
fault "a file for a folder stops it all" $f 'NotFound | NotADirectory | InvalidFilename' 'NotFound | InvalidFilename'
fault "a name too long stops it all" $f 'NotFound | NotADirectory | InvalidFilename' 'NotFound | NotADirectory'
fault "a whole large file read" $f '.take(most)' '.take(u64::MAX)'
fault "one byte short of the limit" $f '.saturating_add(1)' '.saturating_add(0)'
fault "no limit reads nothing" $f '.saturating_add(1)' '.wrapping_add(1)'
fault "two codes swapped in the folder" $f 'Self::OWN_CODES[0]' 'Self::OWN_CODES[1]'
fault "a code too many in the list" tidy-3dfigure/outcomes.toml '[[outcome]]
code = "tidy.3dfigure/file.unreadable"' '[[outcome]]
code = "tidy.3dfigure/file.other"
[[outcome]]
code = "tidy.3dfigure/file.unreadable"'

echo "$count faults, $missed not caught"
[ "$missed" -eq 0 ]
