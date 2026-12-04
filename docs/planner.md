# Planner, song plan and evaluation

Three things that answer "what should I still buy, and is it worth it": the song
plan the player edits, the hand-off to the external skill planner, and the
self-computed evaluation number.

## The song plan

The catalogue knows what every Grand Live song costs and which ones the
reference plan takes. What the player decides is stored as **overrides on top of
that default**, never as a stored set of planned songs.

That choice matters: storing "the planned songs" would mean a song added to the
catalogue later is silently absent from every existing plan — skipped by
omission, indistinguishable from a deliberate skip. Storing only the choices
actually made lets a new song arrive with the default, which is what a player
expects.

Bought marks are stored separately and unioned with what the game reports, never
subtracted. Detection improving later can only add; a stale mark costs a
keypress rather than a wrong total.

Scoping is a policy decision with a right answer:

- **one concert** — what the planner edits;
- **this concert and every one before it** — what is still owed.

Songs planned but never bought are assumed to stay purchasable, so any readout of
remaining cost uses the cumulative scope. Scoping a footer to the current window
alone drops last concert's debt the moment the cap rises, which under-reports —
the worse direction for a panel whose job is saying what to save for.

Resetting a concert's plan resets intent only. Bought marks are history, and
un-buying them would silently inflate the shortfall.

Ownership is decided in exactly one place, so no two panels can disagree about
whether a song is bought. Everything else — remaining cost, counts, totals — is
derived from that list, so a total can never disagree with the songs shown next
to it.

## Handing the run to the skill planner

The plugin exports a career to a URL for the external skill planner. The wire
format is **theirs**, not ours: version 1 of their share encoding, which their
decoder reads from a `?planner=<code>` parameter. This side is a writer only; a
test pins our output to codes their encoder produced, which is what catches the
two drifting apart.

The work splits three ways because it has to:

1. the click lands on the render thread;
2. the reads are only valid on the Unity main thread;
3. opening a browser belongs on neither.

The reads are fresh rather than reused from the panel, because the skill-point
balance and the learned-skill list are exactly what the last few clicks were
changing. Only career-lifetime work data is touched, never per-screen UI objects.

### What is encoded

- the ten aptitude grades, in wire order: distance short/mile/middle/long, then
  turf/dirt, then style nige/senko/sashi/oikomi. They are sent per field even
  though the planner collapses them to one value per group on import — the
  encoding has room, and the real grades cost nothing;
- strategy `1`–`5` (Front Runner through Runaway);
- mood `-2`–`+2`, which is the game's `1`–`5` motivation minus three. Anything
  outside the enum reads as Normal rather than as an invented extreme;
- skill points available;
- available skills with hint discounts, up to the encoding's caps. Everything
  past the caps is dropped rather than wrapped, because the count fields cannot
  describe more;
- owned skills, up to the same kind of cap.

A career has no settled running style — it is chosen per race — so the exported
strategy is the one the aptitudes suggest. It only affects which skills the
planner highlights, and the aptitudes it was derived from travel alongside it, so
one click in the planner corrects it. Ties go to the earlier style, so an unread
career reads as Front Runner rather than End Closer.

Out-of-range values take the decoder's own defaults rather than a clamp, so
unknown fields mean the same thing on both sides.

### Bit packing

Bits go in most-significant first into a big-endian bit vector, then the tail is
zero-padded to a multiple of six and Base64'd with the URL-safe alphabet. Because
of the padding a decoder has to guard on bits remaining rather than trust the
length. The known worst case — 159 bits of header plus 63 skills at 20 bits plus
127 at 23 bits — is 4,340 bits, i.e. 724 Base64 characters.

The 10% skill-cost discount is called Fast Learner by the planner. Its identity
is confirmed against the game's own master data (skill 201432, text category 47).

### Which hints survive the cut

A plan priced without its discounts looks right and is wrong, so both ways of
losing them are reported rather than left to the log: the hint list not reading
at all, and it reading but matching no catalogued skill.

When there are more hinted skills than the encoding can carry, the deepest
discounts are kept first, then by id. The id order is not cosmetic: the same
career must always encode to the same link.

## The skill catalogue

The plugin reads the JSON snapshots the host caches: skills, support cards,
character cards, and the training-event trees. Snapshots are stored in the
upstream provider's own shape, so only the fields actually used are modelled;
irregular trees and encoded dictionaries stay raw JSON.

Everything degrades gracefully. A missing host capability, a missing directory
or a malformed file yields an empty catalogue, logged once, never a panic.

Facts worth having:

- **A hint names a group and a rarity, never a skill id.** `group_id ==
  skill_id / 10` holds for all 712 rows of the game's own skill table (checked
  2026-09-06), so the index is arithmetic over the catalogue rather than a table
  we ship. A group at one rarity can hold several skills — group 20006 rarity 1
  is Kyoto Racecourse ○, ◎ and × — and all of them get the hint, which is how the
  game prices them: the white variants share one hint level, and the gold in the
  same group is a separate skill with its own.
- Where two hints reach the same skill, the highest level wins. The game charges
  the best discount it has, and so should the plan.
- **Positive recovery skills heal in basis points of max HP**, the game's native
  unit. The largest positive recovery effect in a skill's base effect groups is
  the heal; drains (negative values) are ignored. Global overrides are checked
  alongside the top-level groups and the larger wins.
- **A unique skill with an inherited variant is offered at the inherited value.**
  The inherited form has its own id (`9xxxxx`) and a reduced effect, which is what
  it runs at when inherited by a trainee who is not its owner. The owner's release
  gates both.
- Recoveries built into a trained outfit — its unique, innate and awakening
  skills — run at their full owner value, because the trainee owns them. They are
  deduplicated by name and kept at the highest value, since a card can list the
  same recovery across sets or as base plus evolved.
- A skill is treated as released on Global if it is reachable from a character or
  support card that has a Global release date.
- Event-chain and outing counts: stat cards use a rarity formula (R=0, SR=2,
  SSR=3), which is robust to event-tree lag for new or promo cards; pal cards
  count outings by character id and group cards by support id. The outing list is
  the last group in the event tree.
- A support card's rainbow facility is its specialty: Speed=0, Stamina=1,
  Power=2, Guts=3, Wit=4. Pal, friend and group cards never rainbow.

## The evaluation estimate

The game does not expose the overall evaluation live — it is computed in native
code at the career result. The plugin reproduces it, validated to about 0.3%
against real careers:

```text
total        = Σ stat_score(stat) + Σ skill_score + unique_bonus
skill_score  = round(grade_value × aptitude_multiplier)     per non-unique skill
unique_bonus = unique_level × (170 if star ≥ 3 else 120)
```

- `grade_value`, aptitude role and the unique flag come from a sidecar file
  (`skill_grades.json`) that the host downloads into the game data directory,
  with a copy next to the plugin for development. It is generated offline from
  the game's master database plus an affinity-role source, and published as data
  so it can be updated per game version without rebuilding the DLL.
- Aptitude multipliers use a bucket table; compound roles — a skill usable by
  several styles — take the best multiplier per category and multiply across
  categories.
- Stat scores use a reconstructed per-point cumulative curve over 0..=2500.
- Residual error is dominated by that stat curve, the one piece that cannot be
  read from the game.

A missing resource file means the number is unavailable, and the UI shows a dash
rather than a guess. The whole computation is a pure function of the skill-grade
table, so it is tested against real careers' ground truth — the stat curve, the
aptitude buckets, the unique bonus and the resource together.
