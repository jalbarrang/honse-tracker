# Career presentation

Turning numbers into the labels and badges the game shows. The tables live in a
crate shared by the in-game overlay and the career viewer, so the two cannot
disagree about what a number looks like.

## Turns to dates

A career turn maps to an in-game `(year, date)` label on the full career
calendar: Junior turns 1–12 are pre-debut at two turns per half-month
(April–June), 13–24 are normal (July–December), 25–48 Classic, 49–72 Senior, and
73 and beyond are the scenario finale. The finale stages have their own labels,
and the Trackblazer scenario overrides part of that tail.

## Stat value to badge

A stat value maps to a `statusrank` badge index in `0..=97`: G is 0, C is 8, SS
is 16, and past 1200 the index climbs ten per hundred points. The **index** is
the shared fact; each reader names its own sprite file from it, because the
overlay's icons are PNGs and the viewer's are webp under a different folder.

## Evaluation to rank label

The evaluation total maps to a badge tier on the full ladder from G up to the
U-range (U, then letter-plus-digit tiers such as `UG`, `UA3`). Thresholds mirror
the reference implementation's badge minima, which are the same numbers the game
shows, so the label is derived rather than parsed out of master data. The lookup
returns the highest tier whose threshold is at or below the value. Labels beyond
the U range have no sprite, and callers fall back to text.

## Career conditions

`状態` — the career conditions the game lists on screen. The trainee object
exposes only the active condition ids; the name table maps them to English names
and a polarity: positive conditions are orange in game, negative ones blue.

The table is generated from the game's master database (the condition table
joined with the relevant text category). An unknown id falls back to a generic
label with positive polarity so a new or unmapped condition still renders, and is
logged once so it can be added.

## Portraits

A trained outfit is identified by a card id, and a character id is the leading
four digits of it (card 101601 is character 1016). That derivation is the
catalogue-free half of a portrait lookup: the plugin asks its outfit catalogue
first, and the career viewer — which has no catalogue — has only the derivation,
which is right for every card observed so far.

## Where exports live

Pure paths from a home directory, so the rule is testable and the crate does no
I/O of its own:

```text
<home>\Documents\honse-tracker\idle-careers\<career files>.json
<home>\Documents\SavedIdleCareers\        (before the move)
```

The plugin no longer writes these files; the career viewer reads the ones earlier
builds left behind, from both locations. Nothing moves or deletes what is in the
old folder: deleting someone's exports to tidy a rename would be a poor trade.
