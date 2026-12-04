# Career viewer

A local web page that reads the Independent Training careers earlier builds
exported. Run it from the workspace and open the printed address.

## Why it is Rust and not the Node app it replaced

The rank ladder, the stat-rank sprites, the career calendar and the condition
names already existed in Rust, tested by this workspace's CI. A viewer in another
language meant a second hand-written copy of those tables that nothing checked and
that would drift the first time a condition id was added. They now live in a crate
shared with the plugin, so both readers cannot disagree — that is the reason it
moved, not tidiness about languages.

The crate is deliberately outside the workspace's default members, so a release
build — the one the deploy script runs — never compiles a web stack to ship a
plugin.

## Reading files

Each export is a career document; the shared crate owns the envelope, so the
viewer never parses a raw file. The payload inside is a reflection dump of a
server response and is read as **untyped JSON** rather than modelled with structs:
naming every field would make the viewer break whenever the game adds one, and the
whole point of dumping the response was to keep the parts nobody has decoded yet.

Only what a page renders is modelled, and each field is looked up defensively so a
payload that has moved on renders a dash instead of failing.

The list of careers needs no file contents: names are timestamp-prefixed, so
lexical order is chronological. A file that will not parse is skipped with a note
rather than failing the page — one bad export must not hide the rest. Files are
read from both the current export folder and the older one, because the folder
moved and nothing moved what was already there.

A URL segment resolving to a file has two gates: the name may not contain a path
separator or `..`, and the resolved path must still be inside the careers folder.
Refused and absent give the same answer, so the response does not confirm which
names exist.

## Names and art

Art is hotlinked from the public site the community uses, which publishes its
`public/` folder at the root, so a local checkout's paths exist as URLs. Nothing
is copied, served or checked: each lookup builds an address and the browser
fetches it.

Misses are the browser's problem. The asset set is incomplete, and a server cannot
cheaply ask a remote host whether a file exists before rendering every page, so
the templates handle a miss with an `onerror` attribute: big images become the
blank placeholder, small badges remove themselves, and `alt=""` keeps browsers
from drawing a broken-image glyph in the meantime.

Names come from a published master-data file, cached on disk and only re-fetched
once the copy is a day old. When the site cannot be reached the stale copy serves;
in a first run offline, every lookup misses and the pages show raw ids, which is
exactly what they showed before the module existed. A viewer that refuses to
start because it is offline would be worse than one that renders numbers.

Two lookups carry a trap worth knowing:

- **skill icons are keyed by the skill's own icon id, not the skill id.** Skills
  share icons; matching on the skill id resolves 0 of 714 in the real file;
- race `program_id` cannot be resolved at all here. Those are small ordinals from
  the game's program table, not the six-digit race-instance ids the published file
  carries, and there is no join between them. Races keep their raw id.

A trainee is shown as outfit title then character, joined through the card id's
leading digits. Either half alone still identifies the run, so a card the table
does not know falls back to whichever half it has.

Configuration is by environment: the careers directory, the base URL for art and
names (for a mirror), and the port. Missing directories are reported at startup
rather than rendering an empty page and leaving someone to guess where it looked.
