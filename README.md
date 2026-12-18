# tidyagent-3dfigure

Builds 3D figures from their parts, and makes pictures and labels of them. A TidyAgents cookbook in Rust.

**Problem this solves:** a computer that is learning to recognise figures in photos needs many labelled pictures of each figure. This cookbook builds each figure from its part files, so the pictures and their labels come from repeatable code, not from hand work or an AI's guess.

> **Status: early.** It reads a part file's header, a list of colours, and the shape in a part file. It gathers every smaller file that a part is made of, and puts them together into one figure of triangles, each in its place and colour, with its outside known where the file says so. Writing 3D files comes next. There is no command to run yet.

## Layout

- `crates/tidy-3dfigure`: the engine. A pure core: bytes in, values out. It has no dependencies and opens no files, and CI keeps it that way.
- `crates/tidy-3dfigure-fs`: opens files for the engine, from an unpacked parts library in a folder you give it. CI checks that it depends on the engine only.
- `scripts/purity-guard.sh`: the CI check that the engine touches no files, network, processes, environment or clock. Its self-test plants each fault.

## Standalone

The cookbook runs on its own. You need only Rust: no server, no network and no TidyAgents runtime. Connecting it to TidyAgents comes later, and is optional.

## Checks, as run in CI

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
bash scripts/purity-guard.sh . && bash scripts/purity-guard-selftest.sh
```

`bash scripts/faults.sh` puts deliberate faults into a copy of the code and shows that a test catches each one. It takes some minutes and is run by hand.

## Our own code

This code is written from the published LDraw file format, and takes nothing from another program. Where a name is a word of that format (`VALUE`, `EDGE`, `PEARLESCENT`), we use the same word; the other names are ours.

## File format

The engine reads part files in the LDraw file format. LDraw is a trademark of the Jessiman Estate, and this project is not part of LDraw or connected to it. This repository does not contain LDraw library files or data made from them.

## License

Apache-2.0. See `LICENSE`.
