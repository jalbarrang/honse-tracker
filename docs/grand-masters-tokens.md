# Grand Masters tokens

The Grand Masters scenario — Venuses' "Legacies Immortal" — is an economy of
fragments, a pyramid tree of merges, three goddesses and their bursts. The tracker
is **event-sourced**: the run is a list of events, and all state — facilities,
goddess levels, the tree, pending merges — is rebuilt from that list. An event
list is therefore a saved run.

This crate is copied from a sibling repository at a pinned commit, which remains
the C ABI's home: the BepInEx plugin loads that repository's FFI crate because it
cannot link Rust, while this workspace uses the crate directly. The two copies are
independent from here: a fix in one is not a fix in the other.

The mechanics and their numbers are the community guide's (Lehan, Taiwanese
server). Every constant lives in one file, so a balance change is a one-file edit.

## Events

| Event | Meaning |
| --- | --- |
| training click | 2 facility points in that training |
| fragment gained | one fragment, with its colour, training and source |
| GM race completed | 8 points to every facility on a win, 4 on a loss |
| burst activated | consumes the completed tree and levels that goddess |
| phase started | the run entered a new career phase |

A double drop is two fragment events on one turn, so the source matters: the
rate tables are indexed by how the fragment arrived.

## The tree

Sixteen slots: 0..=7 are the bottom row of fragments, 8..=11 merge one adjacent
fragment pair each, 12..=13 merge one layer-2 pair each, 14 merges the two
layer-3 nodes, and 15 is the absorb — the top node that picks the burst colour.
The layout mirrors the game's own define (first slot past layer 2 is 8, past
layer 3 is 12).

The three goddesses are fixed chara ids: 9040 red, 9041 blue, 9042 yellow. The
absorb gate is the game showing a goddess in slot 15, which is also what the
prediction's colour is derived from.

Prediction exists because the tree's merge rules have two coin flips — training
inheritance and tie-breaking in the "PK" for the absorb. Those run on a seeded
random number generator, so the same event list predicts the same tree every
capture instead of reshuffling in front of the player. The PK rule: the layer-3
node backed by more bottom fragments of its own colour wins, and a tie falls to
the coin.

Predicted slots are a forecast, not a reading. The panel prefers what the packet
actually reports where the game has filled something in.

## Numbers

All from the guide:

- per-source chance of a second fragment (the goddess-event rate is an assumed
  placeholder the guide does not state);
- per-training fragment drop rates;
- a burst's rough energy value as a range;
- a soft ceiling on yellow bursts per run;
- the 3-4-4-1 burst plan by phase;
- per-level effect tables for each goddess: red gives an energy discount and a
  training bonus, blue gives a hint rate and event chance, yellow gives an event
  effect and chain chance;
- burst stat payouts, per-card payouts for a blue burst on that training, and the
  red burst's training-click payout;
- mid-run stat checkpoints (Speed, Stamina, Power, Guts, Wit), some of which are
  deck-dependent and therefore absent rather than guessed.

A career phase is derived from the turn layout (Junior 1–24, Classic 25–48,
Senior 49–72, after that the finale); it drives the burst plan and the year-end
rules.

## Advisories

The guide's rules of thumb are exposed as plain data with a severity, so the host
decides how to display them. Nothing in this crate draws.

## Reading it from memory

The scenario packet is a delta: the game sends a whole set and the client works
out the difference, so tracking keeps the previous packet per career and diffs.
`game-memory.md` covers the chains, the packet's own field names, the diff rules
and the master-data joins; `grand-masters.md` shares those facts. What this crate
owns is everything after the diff: what a new bottom slot, a new active-effect
row or a new race-history row *mean*.

The career's work object stores the scenario in private backing fields and
publishes them as properties with the same names minus the underscore
(`_spiritInfoArray` behind `SpiritInfoArray`, and the same for the goddess, the
active-effect and the race-history arrays). A field lookup by the property name
finds nothing — the surrounding object resolves, the four arrays come back empty,
and the tracker reports a run in which nothing ever happened. That is what four
turns of a real run showed before the names were corrected; the object being
non-null makes the failure look like an empty scenario rather than a miss.

`spirit_num` is **one-based**, while the game's own define counts zero-based:
eight bottom slots, four layer-2 nodes starting at 8, two layer-3 nodes from 12,
the top node at 14 and the absorb at 15. On the wire the bottom row is therefore
1 to 8 and the absorb is 16. The evidence is a captured run's own packets: at
turn 7 the tree held 1–5, 9, 10 and 13; turn 8 added 6 and 11; turn 10 added 8,
12, 14 and 15, which is exactly the shape eight fragments plus four plus two
plus one produces. Read against the zero-based constants, slot 8 is lost and
every node above the bottom row is misnumbered.
