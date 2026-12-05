# How the game turns a name into a sprite

The overlay draws the game's own art: insight-tree tiles, and nothing else yet.
Between a master id and the pixels the panel paints there are four steps the
client owns — building a sprite name, loading the atlas that holds it, copying the
sprite out, and making the copy readable. This is what each step does, and what
the plugin leans on when it asks.

## Names are built, not searched

No asset is looked up by glob or guess. A static atlas-path class formats a sprite
name from the ids the caller already has, and the tree's name comes from the
spirit row's own numbers:

| Family | Format | Numbering |
| --- | --- | --- |
| spirit icon | `utx_ico_spirit_{0:D2}` | the spirit id itself |
| fragment icon | `utx_ico_fragment_{0:D2}` | the spirit id itself |
| venus spirit | `utx_ico_venus_spirit_01`, `_02`, `_03`, `_00` | red 9040, blue 9041, yellow 9042, anything else the empty one |
| tree base frame | `utx_frm_knowledgetable_box_01_sl`, `_02_sl`, `_03_sl`, `_00_sl` | same three goddess ids |
| venus level button | `utx_btn_venus_lv_00`, `_01`, `_02` | same three goddess ids |

The tree's own chooser decides which of the first three applies from the slot
number: below nine a fragment, nine to fourteen a spirit, above fourteen the venus
herself. It is also the only place the numbering is unambiguous, because **the same
class holds a second family that indexes by `id - 1`** — those live in the other
atlas and are not what the tree tiles show. Passing a spirit id to the wrong one
yields a neighbouring icon or nothing at all, with no error either way.

The one fact worth stating plainly: the two families are told apart by the atlas
they load, not by the name they produce.

## The atlas is the unit that loads

Every one of those names is asked of an atlas, and the atlas is what the client
loads, caches and releases. A sprite is a sub-rectangle of one texture, so one
atlas is one texture upload no matter how many sprites are drawn from it.

The insight tree uses two:

| Atlas type | Holds |
| --- | --- |
| `SingleModeScenarioVenus` | the knowledge-table frames, the venus level buttons, the indexed icon family |
| `SingleModeScenarioVenusSpiritIcon` | the fragments, the spirits and the venus spirits the tiles show |

An atlas is addressed by its type, not by a file: the path is
`Atlas/<type>/<type>`. The UI manager holds a dictionary of atlases it has already
resolved, keyed by that type, and a request for an atlas it already has returns the
same reference instead of loading again. A screen that wants its art released on a
schedule of its own can pin loads to its own key instead of the view's.

## The load key decides the lifetime

Resources are keyed by a hash, and the key is what unloads them:

| Range | Meaning |
| --- | --- |
| 0–9999 | view hashes — a screen loads and is released with the view |
| 10000–11999 | scene hashes |
| 12000 and up | reserved: system, loading, shaders, and the UI atlases from 12288 |

A caller either loads against the view or scene it belongs to (`LoadOnView`,
`LoadOnScene`) or against a hash it holds and releases itself (`LoadOnHash`, and
the dialog-scoped hashes the client hands out and takes back). The plugin does
neither: it calls the game's own chooser, which goes through the UI manager's cache,
so the atlas it borrows is one the screen's own lifecycle already owns. Releasing
something the plugin did not load would take art out from under the screen.

A null sprite is a load that has not finished or an atlas that is not resident —
not a decision that the art does not exist. The tree asks again on the next turn
rather than recording the miss.

## What comes back is not readable

A texture out of a bundle is not CPU-readable, and the atlas texture is a bundle
asset. The reliable copy is a GPU one: blit the source into a temporary render
texture, read that back into a new texture, take its pixels, and release the
temporary. Unity's rows run bottom-up while the overlay's origin is top-left, so
the copy is flipped on the way in.

Doing this is only safe on the main thread, and not while holding a lock the draw
pass needs: the read is a rendering operation, and a bundle load behind it can take
long enough to be noticed as a stutter.

## What the plugin does with all this

Once per settled turn, for each slot the run reports, it asks the game's chooser
for that slot's sprite, copies the atlas the sprite belongs to, records the
rectangle, and drops the result with the run. A tile with no art keeps its colour
fill; a tile whose texture will not read is counted and skipped. Nothing is
written to disk, extracted, or redistributed.

## The offline route is documented elsewhere

The same art can be pulled out of the client's download cache without the game
running: the manifest is a sqlite3mc database whose key ships in plaintext, cached
bundles are ordinary UnityFS with the blocksInfo at a padded offset, and half of
each file is masked with a stream built from a constant and the manifest's
per-asset key. That whole path — with the extractor, the traps and the values — is
written up in the sibling asset-extraction notes (`re/ASSET_ICONS.md` and the
`umamusume-assets` skill of the honse-derby experiments), which is where it is
maintained. It is not reproduced here because nothing in this workspace reads a
bundle, and a constant like the mask base changes with a game update.

The evidence for everything above is `dump.cs` and the decompiled method bodies
from the Global build of 2026-12-01 (Unity 2022.3.62f2, `GameAssembly.dll` sha256
`b6477a3c002d15ce88d88fe8bc124512f06755ca7243564f21b8b5754d65598b`).
