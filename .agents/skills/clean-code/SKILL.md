---
name: clean-code
description: Write and review Rust in this repository without comments — self-documenting names, types and APIs, with explanations moved into docs/. Use when adding, refactoring or reviewing code here, when tempted to write a comment, or when deciding where a fact belongs.
---

# Clean code in this repository

The repositories using this skill forbid Rust comments. That is not a style
preference: a comment is a claim nothing executes, so it goes stale silently
while the code keeps running. This skill is the replacement.

Before writing anything explanatory, run `cargo run -p comment-lint -- .` to see
what the rule currently tolerates (nothing). `docs/README.md` indexes what has
already been written down.

## Route every explanation

Ask what kind of claim you are making, then put it where that kind lives.

| The claim | Home |
| --- | --- |
| "this function does X" | a name that says X, and a signature that says what it accepts |
| "callers must pass a live object" | the type (`&Live<T>`, a handle, a constructor that only produces valid ones) |
| "this must not be called before Y" | an API where Y is a precondition you cannot skip, or a state machine |
| "this is returning an error because…" | the error type and its variant name |
| "two implementations agree" | a test pinning the bytes both produce |
| "this screen must not hide the HUD" | a test that fails when it does |
| "the game stores this at 0x18, checked on build Z" | `docs/` |
| "this format belongs to another project" | `docs/` |
| "we tried X and it crashed" | `docs/` |

If none fits, the fact is probably not worth keeping. Empty beats wrong.

## Write code that needs no narration

- **Name for the effect, not the mechanism.** `read_obscured_int_field` says what
  it returns; `read_field2` does not. Boolean names read as assertions
  (`reads_permitted`, `is_captured`), not as nouns.
- **Make impossible states unrepresentable.** A struct that can only be built by
  a function that validates it removes the sentence "must be non-null".
- **Return the distinction callers need.** "Could not read" and "read, and the
  answer is empty" are different answers; collapse them and every caller guesses.
- **Prefer explicit `None`/`Option` to a sentinel**, and prefer a newtype to a
  bare integer whose units matter (basis points, turns, unix seconds, client
  pixels).
- **Keep functions one idea long.** If you need a paragraph to introduce the next
  block, the block wants to be a named function.
- **Make the risky path visible in the signature.** `unsafe` stays where it is
  needed, and the reason it is sound lives in `docs/`, not above the block.
- **Let the compiler carry the invariants.** Exhaustive matches, `#[non_exhaustive]`
  on public enums, `#[must_use]`, and workspace lint levels turned into errors in
  CI, so a forgotten case is a build failure rather than a comment asking nicely.

## Write docs that survive

When a fact belongs in `docs/`:

- state the behaviour and the evidence, not the location;
- no file paths, symbol names, line numbers or function names — they rot, and a
  reader who found the page can find the code;
- name the source and the build for anything observed in the game
  ("`il2cpp_classes.txt`, Global 2026-08-30"), so the next reader knows what to
  re-check rather than what to trust;
- never assert what other code does — a guarantee in prose is a bug report
  waiting to be filed against you;
- describe what happens, not what was intended;
- prefer a table or a short paragraph to a narrative, and stop when the useful
  facts are covered.

## Reviewing a diff

Reject:

- any `//`, `///`, `//!`, `/* */` in Rust;
- a comment-shaped statement smuggled into a doc page: "see the handler in…";
- a paragraph that promises behaviour no test checks — ask for the test or the
  deletion;
- a name that needs the diff to be understood (`stage2`, `do_work`, `handle`);
- a sentinel (`-1`, `0`, empty string) standing in for "unknown" when the caller
  must be able to tell.

Ask for:

- the test that would fail if the claim became false;
- the type that makes the wrong call impossible;
- the `docs/` page when the fact is about the game, a format, or a crash that was
  paid for.

## Gates that must pass

```text
cargo fmt --check
cargo run -p comment-lint -- .
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Two clippy lints are allowed workspace-wide because they demand comment text
(`undocumented_unsafe_blocks`, `missing_safety_doc`). Do not re-enable them;
write the reasoning into `docs/` instead.
