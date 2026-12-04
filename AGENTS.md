# Agents

Honse tracker is a plugin for the Hachimi program for the "Honse Game" it's job is to allow users that are interested on it to keep track of data that happens behind the scenes of the game, and have values that you normally do by hand or using external tools in browser.

`honse-tracker` in general is a Rust workspace which it produces a DLL.

## Code Conventions

- Avoid formatting using PEP8, this is not a Python project.
- Rust sources carry **no comments**. Not line, block, doc or inner-doc.
  `cargo run -p comment-lint -- .` reports any; `--fix` removes them. The
  checker runs in CI, in the pre-push hook and as a test.
- Formatting is a gate, not a preference: `cargo fmt --check`.

## Where explanations go

The reasoning a comment would have carried belongs in one of three places,
chosen by what the claim is:

- **A name, a type, or an API shape** — if a caller could misuse a function,
  make the misuse impossible to write or impossible to compile.
- **A test** — anything a machine can check. If a paragraph says two encoders
  agree, a test should pin the codes one produced. If it says a screen must not
  black out the HUD, a test should fail when it does.
- **`docs/`** — the game's real structure, a format another project owns, the
  evidence and the build it was checked against, and the decisions that shaped
  the code. `docs/README.md` is the index; `docs/comment-free-rust.md` is the
  policy.

A docs page describes behaviour and evidence, never where the code is. No file
paths, no symbol names, no line numbers: they rot, and a reader who has found
the page can find the code.

Three rules for what goes on a page, because these are what made the old
comments dangerous:

- Name the source and the build — "`il2cpp_classes.txt`, Global 2026-08-30" — so
  the next reader knows what to re-check rather than what to trust.
- Do not assert what other code does. "The light refresh covers this screen"
  reads as a guarantee and rots the moment that code moves. Go and look.
- Describe what happens, not what it was meant to happen. A note promising that
  fields "are asked for by name, so a rename is followed rather than misread"
  sat above a reader that resolved nothing and exported zeros.

Empty is better than wrong. When there is nothing verifiable to say, say
nothing.
