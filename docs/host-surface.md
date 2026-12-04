# The host surface

The plugin is a DLL loaded by Hachimi-Edge. Everything it can do to the host goes
through one resolved function-pointer table; everything it can do to the game goes
through IL2CPP through that table.

## The API

The host exposes a `get_api(name)` resolver over a fixed set of entry points —
around 66 of them in the version this targets. The plugin resolves every name once
at init into a process-wide table and fails visibly if init never ran.

The FFI types are transcribed from the host's own plugin API, not invented: they
are the compiler-checked statement of the ABI. Where the host declares something as
a typedef with constants rather than a Rust enum, that is what is transcribed — the
source wins over the task description.

Version is checked at entry: an older host is rejected rather than half-supported.

## Two kinds of ABI risk

**Function signatures** are the ordinary risk, and the transcriptions handle it.

**`repr(Rust)` layouts are the interesting one.** Anything that passes an
`egui::Ui` or `egui::Context` across the boundary — a UI pointer cast, a window
callback, a menu section that receives a UI — is only sound when the plugin and the
host were built from the *same* egui source and the *same* compiler. Layout is not
stable across compiler versions, so the workspace pins the exact rustc the targeted
host release was built with, and a script verifies the pin against the host's own
toolchain file.

No shipped plugin uses those paths any more: all of this project's UI renders on
its own overlay. If a caller is ever added, the lockstep contract applies to that
build again.

There is a lockstep-free way to draw a menu section, and it is preferred: the
callback receives the host's UI as an opaque pointer and hands it straight back to
host-drawn widget primitives (label, text, small print, rule, button, small button,
checkbox). Nothing with a Rust layout crosses the boundary, so it works on any
compiler. Each primitive is a no-op when the host does not export it — a missing
widget, never a crash. A checkbox reports its state by reading the value it was
handed, not by trusting which of "changed" or "clicked" the host chose to report.

## Windows

A host window is created decorated — title bar and close button — and the host
does not tell the plugin when the user closes it. It simply drops the window from
its own list and never invokes the plugin's callbacks again.

That produces a deliberate, bounded leak: the plugin's per-window data lives in a
registry keyed by window id and is reclaimed only when the plugin itself closes
the window. A window the user closed keeps one allocation for the process
lifetime, and the plugin can re-show it under a fresh host id reusing the same
registered closures.

## Layout of the surface

The plugin's own shim keeps the method surface the ported readers were written
against, so the moved code reads the same, while each method delegates to the host
API. The partition is a rule with a test behind it:

| Layer | Owns |
| --- | --- |
| edge-sdk | one-to-one wrappers over host entry points: IL2CPP lookup, hooking, paths, notifications, menu registration, symbol resolution |
| honse-services | higher-level host services: overlay, hotkeys, input swallowing, event dispatch, scene views, hosted-data sync, shell integration |
| plugin | one-off helpers that stay in the plugin |

Every method of the original surface belongs to exactly one of those, and the
dependency between layers is one-way: the low-level crate never depends on the
services crate. The services crate exists so a second plugin can be written against
the same host without repeating the overlay, the input swallowing or the event
machinery.

## Events

The host dispatches per-frame, view-change and shutdown events. Dispatch snapshots
the subscriber list under a short lock and invokes callbacks with the lock
released, so a callback may subscribe or unsubscribe while running. Each
invocation is contained, so a misbehaving subscriber cannot take down the render
thread.

Shutdown is special: every subscription gets a shutdown dispatch, and the window
procedure and tray icon are torn down before anything else. A DLL that unloads
while still owning a window procedure leaves a pointer into freed memory, and the
next keystroke takes the game down with it.

## Logging

The plugin logs through the standard `log` facade; the host adapter is installed at
init so records land in the host's log file. Diagnostics are written for someone
reading that file after a bug report, which is why they name the thing to look for
rather than just reporting that something failed.

## Paths

Two paths matter: the host's base directory (where the plugin's config lives) and
the host's data directory (where downloaded snapshots cache). Relative paths are
resolved under the data directory with absolute paths and `..` components rejected.
A host that does not expose the data path falls back to the base directory, and a
host that exposes neither leaves the plugin working for the session with nothing
persisted.
