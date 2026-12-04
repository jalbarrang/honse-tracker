# Build, CI and release

## Toolchain pin

The workspace pins one rustc version in `rust-toolchain.toml`, with rustfmt and
clippy, and both CI workflows pin the same number as an input. They must stay
identical: the toolchain action does not read the toml, so a drifting `stable` is
how the plugin once shipped built by 1.97.0 against a host built by 1.96.0 — a
boot crash.

That mismatch was fatal because a UI pointer crossed the plugin↔host boundary and
`repr(Rust)` layout is not stable across compiler versions. Since the plugin
started rendering its own overlay, nothing with a host layout crosses the
boundary, so the pin is now about reproducible builds rather than about the ABI.
The host-facing UI entry points still exist in the host surface crate; code that
calls them is back under the lockstep rule.

A script extracts the `rustc/<commit>` string embedded in Rust panic paths from
both DLLs and compares them. It is informational today, and becomes a hard gate
the day a host UI entry point is called again.

## Dependency pins

`egui` is pinned exactly (`=0.33.3`) to match the host's own lockfile, and it is
never taken from git — a registry pin is the only thing that can be compared to
the host at all. The DirectX11 egui renderer is pinned exactly too, because the
renderer's contract (what it clobbers, and the gamma-space render target it needs)
is what the overlay pass is written against.

## Workspace shape

The plugin is the workspace's default member, so a bare release build produces the
DLL and nothing else — that is what the deploy script runs, and a deploy has no
reason to compile the career viewer's web stack. CI passes `--workspace`
everywhere, so nothing escapes the gate.

Lint levels are workspace-wide: correctness denied, suspicious/style/complexity/
perf warned, and CI turns warnings into errors. Two lints that assume comments are
deliberately allowed workspace-wide — `undocumented_unsafe_blocks` and
`missing_safety_doc` — because this project forbids comments; safety reasoning
that would have been a comment belongs in these docs.

## The comment gate

A checker crate walks every Rust source in the workspace and fails on any comment:
line, block, doc or inner-doc. It tokenizes with a real Rust lexer, so `//` inside
a string, a URL, a char literal or a raw string is not a comment, and lifetimes
are not char literals. `--fix` removes comments instead of reporting them, and
takes whole comment lines with it so field and variant docs do not leave blank
lines behind.

It runs in CI and in the pre-push hook, and a test in the same crate scans this
repository, so `cargo test --workspace` enforces it too.

Rationale and the replacement policy are in `comment-free-rust.md`.

## CI

One Windows job, in this order:

1. `cargo fmt --check` — formatting is not negotiable, and it is the most common
   local failure;
2. the comment gate;
3. `cargo clippy --workspace --all-targets -- -D warnings`;
4. `cargo test --workspace`;
5. `cargo build --release`;
6. verify the export: `dumpbin /EXPORTS` (located through `vswhere`) must show the
   host entry point. This is the authoritative check that the DLL can actually be
   loaded, and it prefers the PE-native reader that ships with the MSVC tools over
   an extra install.

`--workspace` on clippy and test is load-bearing: a root package shadows the
workspace, so the bare form checks only the plugin and silently skips every crate
under `crates/`. A broken test sat in one of those crates for weeks that way.

## Hooks

The pre-push hook mirrors the static gates — fmt, comments, clippy — so a red CI
run becomes a few seconds locally. The commit-msg hook verifies conventional
commits, and both are enabled by pointing `core.hooksPath` at the repository's
hooks directory.

## Release

The release workflow builds the DLL with the pinned toolchain, runs the same export
verification, and uploads the DLL. The release body states which host version the
build targets, and that line has to be updated whenever the pins move.

## Licensing

The project is GPL-3.0-or-later. One crate is vendored from an MIT project and
keeps its own MIT terms rather than inheriting the workspace license: vendoring MIT
into a GPL project is permitted and does not change that crate's terms, and keeping
the provenance readable is worth more than the uniformity.
