# Static game data

The tracker needs four static facts about the game: which support cards exist and
who owns them, which training events make up a support card's chain, which skills
belong to a hint group, and what a character is called. All four are in the
client's own `master.mdb`, which the game already keeps on disk.

## The file

```text
%USERPROFILE%\AppData\LocalLow\Cygames\Umamusume\master\master.mdb
```

It is a plain SQLite database, not an encrypted asset: opening a copy read-only
and running `SELECT` against it works with any SQLite client. The game itself
only ever reads it, so a reader can hold the file while the game runs.

The copy checked here was Global `1.36.0` (master marker `10008810`),
18,374,656 bytes, SHA-256
`1ebfbaf32f4886ef4beb4b6b52527e43ff8db70f21bbddefc9f1c0c33e98f3a6` — the same
bytes the game downloaded, and the same hash the resource manifest at
`uma.moe/resources/en/manifest.json` publishes for its own copy. A version check
that matters can compare those two hashes.

## What the tables answer

| Question | Table | Columns |
| --- | --- | --- |
| Which support cards exist, and which character owns each | `support_card_data` | `id`, `chara_id`, `support_card_type` |
| Which events form a card's training chain | `single_mode_story_data` | `story_id`, `support_card_id`, `support_chara_id`, `show_progress_1`, `show_progress_2` |
| Which skills sit in a hint group | `skill_data` | `id`, `group_id`, `rarity` |
| Names | `text_data` | `category`, `index`, `text` |

`support_card_type` is 1 for stat cards, 2 for friend cards and 3 for group
cards. A friend card's `chara_id` is in the 9xxx range (its owner is Tazuna at
9001), and every friend card of that owner shares one chain.

`text_data` categories used here are 6 for character names, 75/76 for a support
card's display name and title, 4/5 for an outfit's name and short form, and 47
for a skill name.

## The training chain

A support card's chain is the rows of `single_mode_story_data` belonging to that
card with `show_progress_1 > 0` (equivalently `show_progress_2 > 0`; both columns
mark exactly the same rows). They are ordered by the table's own `id`, which is
the order the events play.

Who a row belongs to depends on the card's type:

- a stat or group card owns rows whose `support_card_id` is its own id;
- a friend card owns no rows of its own — its rows carry `support_card_id = 0`
  and `support_chara_id` equal to the card's `chara_id`, so every friend card of
  that character reads the same chain.

The Global master checked here has 283 support cards, of which 198 have a chain:
185 stat cards, 10 friend cards and 3 group cards. The other 85 are R-rarity
cards, which have no training events at all.

Rows outside the chain — a card's date, special and random events — sit in the
same table with both progress columns at 0, which is why the filter is what
separates a chain event from an event a card can also fire.

## Hints

`skill_data.group_id` is the number a skill hint carries, and `rarity` is the
hint's rarity (1 white, 2 gold). A hint at a group and rarity names every skill
in that `(group_id, rarity)` pair; the game shows them as one hint. The Global
master has 910 such pairs over 1,007 skills.

The group is not inferred from the skill id here: `skill_data.group_id` holds it
directly (`200061`, `200062`, `200063` all carry `group_id` 20006).

## Why not the alternatives

- **`uma.moe/resources`** publishes JSON generated from this same file —
  characters, support cards, skills, names — but it does not publish the
  per-card event chains, and its SQL endpoint answers only to the site's browser
  proof (HTTP 403 without it).
- **`assets.uma.moe`** is the art tree (portraits, support-card images, skill
  icons, models), not master data.
- **`MasterDataManager` over IL2CPP** holds the same content at runtime and is
  already used for single lookups, but every call there does real work and must
  happen on the main thread; enumerating a thousand skills and nine thousand
  story rows per career is not something to do on the frame thread.

## What the values were checked against

- `master.mdb`, Global `1.36.0` — every table and count above, against the
  resource manifest generated 2026-12-04.
- A GameTora mirror of the same data (the private catalogue the plugin used
  before) — 196 of the 198 chains agree exactly, story ids and step counts; the
  two that differ are stat cards with one extra step in the client's master,
  not in the mirror.
- The same mirror's skill catalogue — 791 of 792 shared `(group, rarity)` pairs
  list identical skill ids; the one that differs is a group where Global has
  three variants and the mirror, being JP-complete, lists six.
