# Honse Tracker

A HUD for the Honse game, as a plugin for [Hachimi-Edge](https://github.com/Hachimi-Hachimi/Hachimi).

It shows you what the game already knows but does not put on screen: what each
training facility is really offering this turn, — in Grand Live — where your
performance tokens are going and what you still owe for the songs you want, and
— in Grandmasters — which goddess your token tree is heading for and what the
burst economy owes you.

It reads the game and draws. It does not play it for you, and it does not
recommend: the trade stays yours.

## Install

1. Download `honse_tracker.dll` from the
   [latest release](https://github.com/jalbarrang/honse-tracker/releases/latest).
2. Put it in the `hachimi` folder inside your game folder — the same folder as
   `config.json`, not the game root.
3. Add it to `load_libraries` in `hachimi/config.json`:

   ```json
   { "load_libraries": ["hachimi\\honse_tracker.dll"] }
   ```

4. Restart the game. Edge loads plugins at startup only, so a running game will
   not pick it up.

You should see a "Training Tracker loaded!" notification, and the panels appear
once you are in a career.

The release is built for **Hachimi-Edge v0.26.4**. The overlay renders on its
own statically-linked egui, so it does not have to match the Edge binary's
compiler — but the plugin ABI does have to exist, so older Edge builds will not
load it.

## The panels

| Panel | Corner | What it shows |
| --- | --- | --- |
| **Training** | top-right | The five facilities: stat gains, failure rate, and energy cost. The biggest total gain is highlighted with its cost beside it. |
| **Performance** | top-left | Grand Live only. Your five tokens against their current ceiling, then the songs you still owe for and what they cost. |
| **Lessons** | bottom-right | Grand Live only, on the Techniques Shop. Every square on offer in the game's own order, and what the ones you cannot take are short by. |
| **Planner** | top-left | Opened with a key. Pick which songs you are saving for, per concert. |
| **Grand Masters** | top-left | Grandmasters only. The three goddesses' insight levels, the slots filled on the token tree and the colour it is heading for, what each facility has banked, and the guide's advice for this turn. |
| **Independent Training** | top-right | How long is left on the real-world timer, and the clock time it lands at. The only panel that shows outside a career. When it lands you get a Windows notification in your trainee's own words — the same line the mobile client uses, read from the game's text data. |
| **Debug** | bottom-left | Off by default. Which screen you are on and why panels are or are not painting. |

Panels dim when the numbers are not fresh, and disappear entirely during races
and cutscenes — there is no decision to support there. A dimmed panel is showing
the last settled turn, which is also the turn it next applies to.

## Shortcuts

Every shortcut is **Ctrl+Shift** plus a key. The game reads keys without
checking modifiers, so the plugin takes them out of the message stream before
the game sees them — a bound chord does not reach it.

| Shortcut | Does |
| --- | --- |
| `Ctrl+Shift+O` | Show/hide the whole overlay |
| `Ctrl+Shift+P` | Open/close the song planner |
| `Ctrl+Shift+D` | Show/hide the screen debug readout |
| `Ctrl+Shift+I` | Show/hide the Independent Training timer |
| `Ctrl+Shift+L` | Put every panel back in its default position |

### In the planner

| Shortcut | Does |
| --- | --- |
| `Ctrl+Shift+↑` / `↓` | Previous / next song |
| `Ctrl+Shift+←` / `→` | Previous / next concert |
| `Ctrl+Shift+Space` | Plan or skip the selected song |
| `Ctrl+Shift+B` | Mark the selected song bought, or un-mark it |
| `Ctrl+Shift+R` | Reset this concert to the default plan |

The mouse works too: **left-click** plans a song, **right-click** marks it
bought. Clicks only go to the planner while it is open — everywhere else they
reach the game as normal.

### Moving a panel

Grab a panel by its **title bar** — the top strip of the box — and drag it
anywhere on screen. The line under the title bar lights up while the bar is
under the pointer. A panel the game is not showing is not drawn at all, so it has
to be moved on a screen where it is up.

Positions are saved as a corner plus a distance in from it, so changing
resolution does not move anything. The corner is re-chosen as you drag, which is
what lets a panel cross the middle of the screen and settle anywhere.

A drag is clamped to the game window, so a panel cannot be parked off screen.
If a saved layout is still somewhere unhelpful — the window got smaller, or a
panel ended up over the thing it reports on — `Ctrl+Shift+L` puts every panel
back where it started and forgets the saved positions.

## The Hachimi menu

One **honse-tracker** section under Plugins, for things you set once rather
than press:

- **Export Veterans** subsection:
  - **Export Locally** — writes every trained character to `Documents\honse-tracker\veterans.json`.
  - **Export to uma.moe** — uploads the same umadump-compatible array using `uma-moe.api-key`
    and the roster's account ID. A missing key or account ID skips the upload with a notification.
- **Independent Training export** — see below.
- **Skip race cut-ins** — see below.
- **Debug → Dump IL2CPP classes** — writes `il2cpp_classes.txt` next to the
  game executable. Only useful if you are working on the plugin.

The overlay panels are not in the menu; they are on hotkeys —
`Ctrl+Shift+D` for the debug overlay, `Ctrl+Shift+I` for the Independent
Training timer.

## Settings

Everything the plugin remembers lives in one file, `hachimi/honse-tracker.json`:

```json
{
  "settings": {
    "skip_race_skill_cutins": false,
    "save_idle_careers": true,
    "idle_career_dir": ""
  },
  "hosted_data": {},
  "uma-moe": {
    "api-key": ""
  },
  "layout": {},
  "song_plan": {}
}
```

`layout` is where you dragged each panel and `song_plan` is what you are saving
for; both are written for you and there is no reason to edit them by hand. The
`settings` and `uma-moe` blocks are the parts worth opening the file for.

**`uma-moe.api-key`** — your uma.moe API key. Empty by default.

**`skip_race_skill_cutins`** — when a unique skill fires in a race, the game
stops to play a cinematic. Turn this on and it does not play: the skill banner
still appears and the race carries on. Off by default, and the hook is not even
installed until you turn it on, because it is the only thing here that changes
what the game does rather than reporting on it. The Hachimi menu toggles it
without a restart and remembers your choice.

The game has its own, gentler version of this in its options — **Cut-in Play
Mode**, with a **Short** setting. Worth trying first; this is for when you want
none at all.

**`save_idle_careers`** — when an Independent Training finishes, the server
sends the whole run in one response: every stat, every skill learned, the race
history, the succession factors, what each support card contributed. The game
shows you a summary and drops the rest. This writes the response to disk, as
pretty-printed JSON, so you can analyse it later — together with the trained
character the run produced, once the game has created it.

On by default — it only reads, and the data is gone once you have clicked
through the summary. Turn it off in the Hachimi menu if you do not want the
files.

**`idle_career_dir`** — where those files go. Empty means
`%USERPROFILE%\Documents\honse-tracker\idle-careers`. A relative path resolves under your
user profile, not under the game folder, so you cannot accidentally aim it
somewhere Windows will refuse to write.

Files are named `20260902_014233-card101302-end.json`: timestamp first so the
folder sorts chronologically, then the trainee's card id, then which of the
game's two result callbacks produced it: `end` when the run is finalised,
`result` when you open its log later. Same trainee, same payload shape; the
suffix keeps the two apart.

Inside, the game's response sits untouched under `response`, and everything
around it — when it was captured, which plugin build and callback wrote it,
anything the walk could not read, and the `vet` it became — is ours. The full
shape is in [`docs/idle-career-format.md`](docs/idle-career-format.md), with a
complete example next to it. Files written by 0.3 and 0.4 have an older shape;
the viewer still opens them.

## Exporting veterans

**Export Veterans → Export Locally** in the menu writes every trained character the account owns
to `Documents\honse-tracker\veterans.json` — stats, aptitudes, skills, the
support cards that trained them, race history, succession factors and their
upgrade history, and the inherited parents and grandparents.

The format is byte-for-byte the schema of
[umadump](https://github.com/Werseter/umadump)'s `trained_chara_data.json`, so
anything that already reads umadump output reads this file with no changes. A
few keys are always `0` — `chara_seed`, `route_id`, `race_cloth_id` and a few
more. They exist in the server's response but not in the client's memory;
umadump emits them as zeros too, and dropping them would change the shape of the
file for everything downstream.

The difference is how it gets there. umadump reads the game from outside:
pattern-scan for `MetadataRegistration`, parse `global-metadata.dat`, walk
hardcoded byte offsets. This plugin is already inside the process, so it asks
the IL2CPP metadata for each field by name — no offsets to go stale, no
metadata file, and no second program to run alongside the game.

One file, rewritten each time: the export is a snapshot of the account as it is
now, and a folder of near-identical snapshots is a folder nobody reads. Press it
from anywhere the account is loaded; the read runs on the game's own thread and
the writing does not, so it does not cost you a frame you would notice.

## Browsing saved careers

`cargo run -p career-viewer` opens a small local site at http://127.0.0.1:4173
that lists every exported career and shows one in detail — stats with their
rank badges, race history, support-card contributions, succession factors and
conditions — using the game's own art.

The art is linked straight from [hakuraku.moe](https://hakuraku.moe/), so the
pages need an internet connection to show it; nothing is copied into this repo.
Trainee, support-card and skill names come from the same site's `umdb.json`,
downloaded once a day into `%LOCALAPPDATA%\honse-tracker\umdb.json` — delete
that file to refresh it early. Offline, the pages still render, with raw ids and
blank art. `HAKURAKU_URL` points both at a mirror; `CAREERS_DIR` and `PORT`
override the rest.

It shares the rank ladder, stat sprites, career calendar and condition names
with the overlay (`crates/honse-career-meta`), so the two cannot disagree.

Race `program_id`, `chara_grade` and succession factor ids stay as raw numbers:
those come from tables (`single_mode_program` and friends) that nothing
publishes offline yet.

## Files it writes

- `hachimi/honse-tracker.json` — everything above, plus your panel positions and
  song plan. Deleting it is safe; you get the defaults back.
- `Documents\honse-tracker\idle-careers\*.json` — one file per finished
  Independent Training, if `save_idle_careers` is on. See `idle_career_dir`
  above.
- `Documents\honse-tracker\veterans.json` — every trained character on the
  account, written when you press **Export Locally**. See below.

Careers saved by 0.4.1 and earlier are in `Documents\SavedIdleCareers`. Nothing
moves them and nothing deletes them; the career viewer reads both folders, so
older runs stay in the list.

Upgrading from an older build, the first launch folds `honseTrackerConfig.json`,
`overlayLayout.json` and `songPlan.json` into the single file and says so in the
log. The three originals are left where they are rather than deleted, so
dropping back to an older DLL still finds its settings.

## Building it yourself

Windows, with the pinned toolchain in `rust-toolchain.toml`:

```
cargo build --release
```

The DLL lands at `target/release/honse_tracker.dll`. `scripts/deploy-windows.ps1`
copies it into the game folder for you, and refuses while the game is running
rather than half-writing a locked file.

That bare build produces only the plugin: the career viewer is outside the
workspace's `default-members`, so a deploy never compiles a web stack. Build it
on its own with `cargo build -p career-viewer`.

```
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --check
```

`--workspace` matters: a root package shadows it, so the bare forms check only
the root crate and skip everything under `crates/`.

`GLOSSARY.md` explains the terms — the game's, the host's and ours.

## Known rough edges

- **Owned songs are not always detected.** The planner reads which songs a run
  has learned, and that read has been unreliable. `Ctrl+Shift+B` marks one by
  hand; hand marks are added to what the game reports and never taken away, so
  a later fix cannot contradict your record.
- **Training projections go stale on shop screens.** Energy and stats stay
  current there, but gains and failure rates are last turn's — nothing
  re-derives them while you are shopping. The panel dims to say so.
