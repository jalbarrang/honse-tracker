# Configuration

Everything the plugin remembers lives in one file, `honse-tracker.json`, next to
the host's own config: settings, panel positions and the song plan.

## Why one owner

The file used to be three. It is one document now, with one owner, because three
files in a folder you have to go looking for is worse than one you can read top
to bottom.

The ownership part is load-bearing, not cosmetic. The loader round-trips a whole
document: it deserialises the file into a struct and writes that struct back out.
Two owners sharing one path would erase each other's sections on every save —
which is the reason the split existed in the first place. Merging the file only
works if the ownership merges too, so every writer goes through one edit path and
no module holds its own handle to the file.

## Write policy

Nothing writes per frame. A panel is saved when a drag ends or an arrow key
lands, a song when a key is pressed, a setting when a menu item is chosen. The
whole document is a couple of kilobytes and the write is a temp file plus a
rename, so the cost is a rounding error against the actions that trigger it.

Saving on every edit rather than at shutdown: a crash mid-career must not cost
the player a plan or a layout.

The file may be hand-edited, so every section has a default. A dropped section, or
a file written before that section existed, still loads.

## Sections

| Section | Holds |
| --- | --- |
| settings | the things a menu item toggles |
| data | hosted-data URL overrides |
| layout | where each panel sits, keyed by panel id |
| song_plan | which songs are planned, and which were marked bought by hand |

The layout is keyed by panel id and each position is a named anchor plus an inset,
never an index — an index would renumber if the panel set grew, and an unknown
anchor name fails rather than defaulting so a typo surfaces.

### Settings

Two are worth calling out.

**Race skill cut-ins** are off by default, because every other hook in the plugin
reports what the game did while this one changes it — see `race-cutins.md`.
Turning it on uninvited would patch the game.

**The skills-screen button target** is a developer escape hatch rather than a
setting: it is not in the menu, and it exists so a local planner build can be
pointed at without rebuilding the DLL.

## Migration

The first run with no `honse-tracker.json` folds in whatever the older files held:
the separate layout, song-plan and settings files, and before those a single flat
config file whose fields now live in two sections.

Two rules:

- the old files are left on disk rather than deleted, because reverting to an
  older build should find its settings where it left them, and nothing here is
  worth removing someone's file over;
- each section is migrated independently. A corrupt layout file must not cost the
  player their song plan, so a section that will not parse falls back to its
  default and says so in the log rather than failing the whole migration.

The flat legacy shape is modelled as its own type rather than parsed loosely, so
the migration is a compile-checked mapping and can be tested against a real old
file. Losing someone's settings to a silent rename is the one failure this has to
avoid.

## Retired sections

A config that still carries a retired section must still load, or an upgrade
fails at startup. Retired sections are accepted and dropped on the next save.

The hosted-data section once carried a URL override for the GameTora catalogue
that the static game data used to come from, and a second one for an icon-sprite
set that no panel reads any more. A file that still has either loads, and the
field disappears the next time the file is written.
