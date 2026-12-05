# Panels

The HUD is a set of panels drawn from one cached capture. This is what each one
shows and the rules they all share.

## The cache and the three faces

A capture is about 80 ms of game-memory reads that may only happen in the command
select state, so the render thread can never read memory to draw a frame. Instead
every settled capture leaves a copy in the plugin, and panels render from that at
whatever rate the game presents. That is what makes the dimmed face honest rather
than a loading state: the numbers on screen are real, they are simply the last
settled turn's.

| Face | Lifecycle | Look |
| --- | --- | --- |
| Live | command select, or a shop refresh landing | full opacity, filled dot |
| Holding | command in flight, assets moving, career loading, in-career menu | last settled turn, dimmed, hollow dot |
| Off | race, cutscene, no career | nothing drawn |

`Off` means no box at all, not an empty one. A panel with nothing to say paints
nothing and says so, which is why the panel registry asks each panel whether it
drew.

Panels that a light shop refresh keeps current — stats, energy, scenario state —
wear `Live` exactly while a refresh is landing, even though the career as a whole
is in the menu state. Training projections are not part of that refresh: nothing
re-derives gains and failure rates while the player is shopping, so they stay last
turn's, which is also the turn they next apply to.

A career ending clears the cache, so a finished run's numbers can never survive
into the next one.

## Shared rules

**Unknown is not zero.** A failure rate of `-1` means the turn carried no command
info, not that training is free; those rows show an em dash. Printing `0%` there
would be a lie that reads as "safe to train", the opposite of what the panel is
for. All-zero stat caps mean the getter did not resolve, so the panel prints the
token alone rather than `value / 0`. An unresolved slot count, a missing master
row, or a snapshot taken before the first diff print as what they are.

**The panel does not recommend.** It highlights the largest total gain and puts the
cost beside it; the trade stays the player's.

**The game's answer beats ours.** Wherever the game can say whether something is
available — a lesson square's prerequisites and per-turn limits, a burst gate — the
panel shows that answer. Anything computed here is only shown where nothing
exposes it, and is labelled as the shortfall rather than as a verdict.

**Order matches the screen behind the panel.** Rows follow the game's own sort
order. Sorting by usefulness read better in isolation and made the two impossible
to cross-reference.

## What each panel shows

**Training** — the five facilities: level, per-stat gains, failure rate and energy
cost. The biggest total gain is highlighted with its cost beside it. A stat hue
appears only as the 3 px identity bar at the left of a row, never as text or a
fill. Ties for the best gain keep the earlier facility so the highlight does not
flicker as unrelated numbers move. A turn with no command info at all keeps the
rows and turns every projection into a dash.

**Performance** (Grand Live only) — the five tokens against the ceiling each is
currently capped at, then what the plan for this concert still costs. It decides
"is this Grand Live" from the reader's own scenario state rather than from a
scenario id, so the id trap is decided in one place. A token at its ceiling is
called out, because further gains in it are wasted. When everything planned so far
is bought, the panel looks ahead to the next concert that offers songs — the
closing concert raises the cap but adds none, so it is never the forecast target.
Outstanding songs are listed, not just their total: saying how much is missing
without saying what it is for meant keeping the planner open to read three lines.

**Lessons** (Grand Live only, on the techniques shop) — every square on offer at
once, in the game's order, with the cost when it can be taken and the shortfall
when it cannot. A square priced within reach but still refused is a prerequisite
or a per-turn limit, which is deliberately not modelled: the game was asked, and
it said no.

**Planner** (opened by a hotkey) — one concert at a time, handleable entirely by
keyboard. It opens on the concert the live ceiling says the player is in, and
paging to another concert pins it. A song row has three states — bought, planned,
skipped — and totals count what is still needed rather than what the plan costs.
Left click plans a song, right click marks it bought, and clicks on the panel do
not reach the game while it is open. This is the only panel that takes the mouse.

**Grand Masters** (Grand Masters only) — insight levels per goddess with the burst
counts behind them (a level is capped, so the count is the honest number), the
spirit tree as a pyramid, whether the game is offering a burst, facility points
with the level they reach, and the guide's advisories with warnings keeping their
colour.

The pyramid draws the game's own art where it can. The tiles are UI sprites, not
files: the insight tree's icons live in the two atlases the scenario screen loads
(`SingleModeScenarioVenus` for its frames and buttons, `SingleModeScenarioVenusSpiritIcon`
for the fragments, spirits and venus spirits), and the game's own lookup builds a
sprite name from the spirit row and hands back the sprite. The plugin asks that
lookup for each slot the run reports — fragment below the eighth slot, spirit for
the merged nodes, venus above them — and copies the pixels out of the atlas it
lands in, caching one upload per atlas and drawing each tile from its own
rectangle. The answer comes from the run's rows, so the art is there without the
insight-tree screen having been opened. Nothing is extracted, downloaded or
redistributed — the pixels come from the copy the game already has in memory. A
tile the plugin has no art for keeps its colour fill, and a texture the engine
reports as unreadable is counted and skipped rather than guessed at, so the tree
degrades to colours and never to a hole.

The one look this does not reproduce is the animated variant: the screen builds a
timeline effect for an active-effect slot, which is a prefab rather than an atlas
sprite. Those tiles show the flat icon.

The evidence is `dump.cs` and the decompiled bodies from the Global build of
2026-12-01 (Unity 2022.3.62f2, `GameAssembly.dll` sha256 `b6477a3c…6598b`).
`AtlasSpritePath.SingleModeScenarioVenus` dispatches `GetSpiritIconSprite(spirit, slot)`
on the slot number: nine to fourteen is a spirit, below nine a fragment, above
fourteen the venus. Its one-argument siblings address a different family in the
other atlas by `id - 1`, which is why the slot number has to be carried through
rather than derived from the spirit id.

The pyramid is drawn in the game's own shape: eight fragment slots on the bottom
row, then four, two, and the goddess herself at the top — fifteen slots, matching
the game's screen, where the top node is the Divine Wisdom that becomes learnable
once it fills. Each parent sits in the gap between the two slots it merges, and a
tile carries the goddess colour its fragment was earned for. A faintly filled tile
is the crate's forecast of a merge the game has not filled in yet — the panel
never draws a prediction as if it were observed. A slot whose colour cannot be
resolved is left hollow rather than guessed.

The top tile is the burst: hollow until the game puts a goddess there, then solid
in her colour — the same moment the burst row changes from a prediction to
`ready`.

**Independent Training** — the only panel that ignores the career lifecycle, since
it answers a wall-clock question that matters on the home screen, in another mode,
anywhere. It is self-hiding: no session, no box. It prints both a countdown and the
clock time it lands at, because "26 minutes" says whether to wait while "14:32"
says what else fits. A session counting down with no notification armed says so,
because the readout looks identical either way.

**Debug** (off until asked for) — the whole chain from raw view id to visibility
decision: view id, the name for it if any, the lifecycle state, the face, and
whether the panel paints. It is the answer to "why did a panel just disappear".
Once on, it ignores `Off` — a panel that vanished exactly when you needed to know
why would be useless, and the interesting screens are the ones that hide the
others. Uncatalogued view ids are called out, because an unknown screen fails
closed and blacks out the HUD; those ids are the to-do list for the view table.

## Keys

Every binding is **Ctrl+Shift plus a key**, because the game has text fields and an
overlay chord must not be something a player could type. Ctrl+Alt is not an option
— it is AltGr on Windows, and on non-US layouts AltGr types everyday characters.

The modifier is not what stops the game seeing the key: the game reads keys without
checking modifiers, which is why the plugin swallows matching messages out of the
window procedure. See `overlay-and-input.md`. That swallowing is also why
navigation uses arrows and space: before it worked, a stray arrow would move a
selection and a stray space would commit it, so the bindings had to be letters.

Cursor keys repeat while held; nothing else does, because a toggle that repeats
flickers.

There is one recovery binding: put every panel back where it registered. Dragging
clamps a panel to the screen, but a saved position can outlive the screen it was
saved on — a smaller window, a different resolution — and nothing else on the
keyboard moves a panel.

## Layout persistence

Panels are positioned as a corner plus an inset, so a resolution change moves
nothing. Positions are saved to the config's layout section once a drag ends,
keyed by panel id. An entry for a panel that no longer exists is ignored, and a
panel with no entry keeps where it registered, so adding or removing panels never
corrupts a saved layout. Resetting the layout drops the entries entirely, returning
the file to "nothing has been moved" — the state a fresh install is in.

## The menu

The plugin contributes one section to the host's menu, drawn with host widgets, so
no egui crosses the boundary there. Settings are checkboxes rather than "Toggle …"
buttons: the old buttons never showed whether something was on, so the only way to
find out was to press it and read the log. Settings are saved as they land, not as
they were asked for — turning cut-in skipping on can fail if the hook will not
install, and a config claiming otherwise would be a lie that survives a restart.

One section rather than a pile of items: flat menu items for one-off
reverse-engineering tools and hotkey duplicates made a list that said nothing about
the plugin's state. A host too old to support sections gets the same actions as
flat entries rather than an empty menu.
