# Documentation

Facts about the game, the formats, the host and the decisions behind this project.
None of these pages point into the code: a path or a symbol name rots faster than
the fact it was pointing at, so they describe behaviour and evidence instead.

## Reading

| Page | About |
| --- | --- |
| [game-memory.md](game-memory.md) | how the game is read: IL2CPP layouts, the singleton chains, obscured values, thread and crash rules |
| [master-data.md](master-data.md) | the client's `master.mdb`: support-card chains, hint groups, skill grades, names, and why it is the source |
| [asset-loading.md](asset-loading.md) | the whole chain from a sprite name to pixels: the `meta` manifest, the masked cache file, the bundle loader, atlas types, load hashes, readback |
| [lifecycle-and-hooks.md](lifecycle-and-hooks.md) | the one safe state for reads, the hooks that drive it, capture scheduling and the diagnostics |
| [panels.md](panels.md) | what each HUD panel shows, the three freshness faces, keys, layout |
| [overlay-and-input.md](overlay-and-input.md) | the D3D11 pass, panel dragging, hotkeys, message swallowing, the theme |
| [planner.md](planner.md) | the song plan, the skill-planner export format, the skill catalogue, the rating estimate |
| [independent-training.md](independent-training.md) | the idle timer, the notification, and why the line is resolved early |
| [grand-masters-tokens.md](grand-masters-tokens.md) | the Venus token economy: fragments, the pyramid tree, goddesses, bursts |
| [race-cutins.md](race-cutins.md) | skipping race skill cut-ins, and why it is off by default |
| [configuration.md](configuration.md) | the single config document, migration, write policy |
| [career-presentation.md](career-presentation.md) | turns to dates, stat and rating badges, condition names, export paths |
| [host-surface.md](host-surface.md) | the plugin↔host ABI, its two lockstep hazards, events and paths |
| [build-and-ci.md](build-and-ci.md) | toolchain and dependency pins, gates, release |
| [comment-free-rust.md](comment-free-rust.md) | the no-comments rule and what replaces a comment |

## Reference and evidence

| Page | About |
| --- | --- |
| [scenario-ids.md](scenario-ids.md) | raw scenario ids, why release order is a trap, and the SQL to re-check it |
| [idle-career-format.md](idle-career-format.md) | the saved-career file format and its example |
| [glossary.md](glossary.md) | the words this project uses, grouped by where they come from |

## Not here

Where a fact is checkable by a machine, it belongs in a test instead of a page
here. A page that could be a failing test should be one.
