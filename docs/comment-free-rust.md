# Comment-free Rust

There are no comments in the Rust sources of this workspace. Not "few", not
"only where necessary": none. A checker enforces it.

## Why

A comment is a claim that nothing executes. It can be wrong on the day it is
written and nothing reports it when it stops being true — and in a project that
reads memory it owns, comments rot into plausible lies faster than code does. A
test pins what must stay true. A name states what a thing is. A type says what may
be passed. Everything a comment was doing here has a better home:

| Comment was doing | Do instead |
| --- | --- |
| explaining what a function does | name the function for its effect |
| explaining why this exists | state it in the name, the type, or the test |
| tracking a TODO | track it outside the code, or delete it |
| warning about a trap | encode the trap in the API so the wrong call does not compile |
| recording game layouts, formats and evidence | `docs/`, as a standalone page |
| justifying an `unsafe` block | `docs/game-memory.md`, with the build it was checked against |

## The check

```text
cargo run -p comment-lint -- .        report every comment, exit 1 if any
cargo run -p comment-lint -- --fix .  remove them instead
```

It walks every `.rs` file in the workspace and tokenizes with a real Rust lexer, so
`//` inside a string, a URL, a char literal or a raw string is not a comment and a
lifetime is not a char literal. `--fix` deletes whole comment lines, so a removed
field doc leaves no blank line behind.

It runs in CI, in the pre-push hook, and as a test, so `cargo test --workspace`
enforces it too.

## Consequences that are deliberate

**Doc comments are comments.** No `///`, no `//!`. Public items are documented in
`docs/`, not at the item.

**`#[must_use]`, `#[non_exhaustive]`, newtypes, exhaustive matches and names carry
the contract instead.** If a caller could get something wrong and no lint can see
it, the fix is an API that makes the wrong thing impossible, or a test that fails.

**Two clippy lints are allowed workspace-wide** — `undocumented_unsafe_blocks` and
`missing_safety_doc` — because they demand comment text. The reasoning they would
have asked for lives in `docs/game-memory.md`, once, instead of beside every block.

**Formatting is not negotiable.** With no comments to break up code, `rustfmt` is
the only thing keeping the shape readable, so `cargo fmt --check` is a gate.

## What still belongs in a text file

Only these:

- `docs/` — standalone pages about the game, the formats, the threats, the
  evidence, and the decisions. No code paths, no line numbers, no symbol links:
  those rot, and a reader who has found the doc can find the code themselves.
- `AGENTS.md` — the rules for working here.
- `README.md` — who the plugin is for.

Everything else that reads like an explanation and is not a name or a test is a
comment that has not been deleted yet.
