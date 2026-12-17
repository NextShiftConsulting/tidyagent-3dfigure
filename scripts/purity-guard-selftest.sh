#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Self-test for purity-guard.sh: planted outside access fails, plain code passes.
set -euo pipefail

guard="$(cd "$(dirname "$0")" && pwd)/purity-guard.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

expect() { # name expected-result expected-words
  local got=pass out
  out=$(bash "$guard" "$tmp/ws" 2>&1) || got=fail
  # The words too: a guard that stops for another reason has caught nothing.
  if [ "$got" != "$2" ] || [[ "$out" != *"$3"* ]]; then
    echo "selftest $1: expected $2 with \"$3\", got $got: $out"
    exit 1
  fi
  echo "selftest $1: $got (as expected): ${out%%$'\n'*}"
}

check() { # name expected-result rust-source
  local words="purity guard: ok"
  [ "$2" = pass ] || words="must not touch"
  rm -rf "$tmp/ws"
  mkdir -p "$tmp/ws/crates/tidy-3dfigure/src/deep"
  printf '%s\n' "$3" >"$tmp/ws/crates/tidy-3dfigure/src/deep/lib.rs"
  expect "$1" "$2" "$words"
}

check planted-fs fail 'let b = std::fs::read(p);'
check planted-use fail 'use std::net;'
check planted-clock fail 'let t = std::time::Instant::now();'
check planted-env fail 'let v = ::std::env::var("HOME");'
check planted-group fail 'use std::{collections::BTreeMap, process::Command};'
check planted-first-in-group fail 'use std::{env, fmt};'
check planted-nested-group fail 'use std::{sync::{Arc}, fs::File};'
# Exactly what rustfmt makes of `use std::{collections::{BTreeMap, BTreeSet}, fs};`.
check planted-rustfmt-group fail 'use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};'
check planted-split-path fail 'let b = std::
    fs::read(p);'
check planted-split-before fail 'let b = std
    ::fs::read(p);'
check planted-star fail 'use std::*;
fn f() { fs::read("x"); }'
check planted-other-name fail 'use std as s;
fn f() { s::fs::read("x"); }'
check planted-crate fail 'extern crate std as s;'
check plain-code pass 'use std::collections::BTreeMap; let environment = 1;'
check plain-group-below-std pass 'use std::collections::{BTreeMap, BTreeSet};'
check other-names pass 'use std::fmt; mod fs_names {} use my_std::fs;'
rm -rf "$tmp/ws"
expect no-folder fail "no such folder"
mkdir -p "$tmp/ws/crates/tidy-3dfigure/src"
expect no-source fail "no Rust files"
echo "purity guard self-test: ok"
