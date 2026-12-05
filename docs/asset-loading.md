# How the game turns a name into a sprite

The overlay draws the game's own art: the insight tree's tiles. Getting from the
spirit row that names a slot to the pixels on screen crosses four systems the
client owns — the download manifest, the cached bundle file, the bundle loader and
the UI atlas layer — and then a fifth step that is Unity's, not the game's: making
a GPU texture readable. This page follows the whole chain, including the parts the
plugin only calls rather than implements.

| Step | Owner | Answer |
| --- | --- | --- |
| sprite name | `AtlasSpritePath` | a formatter over master ids |
| load path | `ResourcePath` | `Atlas/<type>/<type>`, or an asset path per icon family |
| file on disk | manifest row → `PathResolver` | `<base>/<hname[0..2]>/<hname>` |
| open the bundle | `AssetLoader` + `AssetBundleStream` | `LoadFromFile` when unmasked, `LoadFromStream` otherwise |
| asset in bundle | `AssetHandle` | `AssetBundle.LoadAsset` by lowercased name |
| sprite in atlas | `AtlasReference` | a name lookup over `Sprite[]` |
| pixels | Unity | blit → `ReadPixels` → `GetPixels32`, flipped |

## The index: a SQLite database called `meta`

Every loadable asset has a row. The index is not a JSON file or a binary blob: it
is a SQLite database named `meta`, opened through the game's own SQLite binding
(`LibNative.Sqlite3.Connection`), which is sqlite3mc — the file is encrypted and
the password comes from a project preference, so nothing outside the client can
open it without that key. The database carries a version row (`1.2` in this
build), a pool of connections and a journal sidecar.

The asset table, as the client creates it:

```sql
CREATE TABLE IF NOT EXISTS `a` (
  `i` INTEGER PRIMARY KEY,   -- row id
  `n` TEXT NOT NULL,         -- asset path, lowercase, e.g. chara/chr1061/chr_icon_1061_106150_02
  `d` TEXT,                  -- dependency data
  `g` INTEGER(4) NOT NULL,   -- group
  `l` INTEGER(8) NOT NULL,   -- size in bytes
  `c` INTEGER(8) NOT NULL,   -- content id
  `h` TEXT NOT NULL,         -- cache file name ("hname")
  `m` TEXT NOT NULL,         -- category, e.g. chara, atlas
  `k` INTEGER(1) NOT NULL,   -- kind: a byte
  `s` INTEGER(1) NOT NULL,   -- state: 0 missing, 1 present
  `p` INTEGER(4) NOT NULL DEFAULT 0,
  `e` INTEGER(8) NOT NULL DEFAULT 0)  -- per-asset bundle key
```

Six indexes sit on it — `(n, s)`, `(s)`, `(m, s)`, `(g, s)`, `(p)`, `(n, i)` — beside a
key/value table, a name→hname table and a range table with three indexes of its
own. The load path is answered by a prepared statement created once at startup:

```sql
SELECT `i`, `c`, `h`, `s`, `g`, `p`, `d`, `e` FROM `a` WHERE `n` = ?
```

So a path lookup costs one indexed equality. What comes back is everything needed
to load: the cache file name, the state, the dependency blob, and the key.

Two details decide behaviour. **State gates the load**: a request is only opened
when `s = 1`; `0` means the row is known but the file is not on disk. **Misses are
remembered**: the loader keeps a set of names it has already failed to find, and
consults it before the database, so a name that does not exist stays "not
existing" until the set is cleared.

The manifest is also where downloads are accounted for: the synchronizer fetches
new entries, the downloader writes bytes, and a state update flips `s` when a file
lands. There is one bypass — while the tutorial is running, the loader answers from
a separate request cache instead of the database.

## The file: a padded two-character fan-out

A row's `h` is a content-addressed file name, and the row's kind decides which base
directory holds it. `PathResolver.GetLocalPath` combines three strings:

```text
<base path for kind> / <hname, first two characters> / <hname>
```

which is why the cache looks like `dat/MI/MIWI6DXDNA3E6OMN2TMYTVPJG3MAMICZ`:
305,411 files in this build, ~130 MB, two-character fan-out, no extension. Downloaded
and preinstalled assets share that layout — a file sits in the cache under the same
fan-out as the `hname` its row names.

## Opening it: `LoadFromFile`, or a masking stream

The loader's per-bundle step is small and worth stating exactly (`AssetLoader`
`LoadOne`):

```text
if request.state != 1:                  nothing to do
filename = resolver.GetLocalPath(kind, hname)
if request.key == 0:
    bundle = AssetBundle.LoadFromFile(filename)          // plain UnityFS
else:
    stream = new AssetBundleStream(filename, key)        // FileStream, FileMode.Open, read, share read, 4 KiB buffer
    bundle = AssetBundle.LoadFromStream(stream)
handle.SetAssetBundle(bundle)
handle.refCount += 1
```

`AssetBundleStream` is a `FileStream` subclass that rewrites bytes on the way out.
In its constructor it builds an 88-byte key schedule:

```text
keys[i*8 + j] = baseKeys[i] XOR keyBytes[j]        i in 0..10, j in 0..7
```

`baseKeys` is an 11-byte static array in the build; `keyBytes` are the eight
little-endian bytes of the row's `e`. Its `Read` then XORs every byte whose
absolute offset reaches `0x100`:

```text
n = base.Read(buffer, offset, count)
start = Position - n                       // absolute offset of buffer[0]
for k in max(start, 0x100) ..< start + n:
    buffer[k - start] ^= keys[k % 88]
```

The first 256 bytes of the file are therefore plaintext — the UnityFS header and
the block table — and everything after them is masked. That single fact explains
two sources of confusion: the header reads fine in a hex editor while the payload
"looks encrypted", and a tool that decompresses the block table successfully and
then fails on the blocks is not seeing a cipher it can name, it is seeing masked
LZ4.

## Why the container still fights an ordinary reader

The cached files are ordinary UnityFS bundles (Unity 2022.3.62f2, LZ4HC). What
defeats off-the-shelf readers is the flag combination `flags = 0x243`:

| Bits | Meaning |
| --- | --- |
| `0x3F = 3` | LZ4HC compression |
| `0x40` set | block and directory info combined |
| `0x80` clear | blocksInfo is **not** at the end of the file |
| `0x200` set | blocksInfo starts at the next 16-byte boundary after the header |

So for a 24,980-byte icon bundle with `headerEnd = 50`, the blocksInfo is at 64 —
inside the plaintext prefix, which is why it decompresses on the raw file while the
block data (from 160 onward) does not.

## Inside the bundle: one handle per load path

`AssetLoader` keeps a dictionary from lowercased load path to `AssetHandle`, so a
path opened once is refcounted, not reopened. A handle holds the `AssetBundle`, an
object cache keyed by lowercased asset name, and the prefix and name cache used to
turn a requested name into the name the bundle stores. `LoadAsset<T>(name)`:

```text
name = name.ToLower()
if objectCache has name: return it
full = prefix + (nameCache[name] ?? name)
obj = bundle.LoadAsset<T>(full)
cache obj under name
```

Repeated requests for the same asset therefore cost a dictionary hit, and the same
atlas is never loaded twice while any code holds the handle.

## The UI atlas layer

UI art is not addressed one sprite at a time. It is grouped into atlases, and the
atlas is the unit that loads, caches and releases:

| Atlas type | Value | Holds |
| --- | --- | --- |
| `SingleModeScenarioVenus` | 44 | knowledge-table frames, venus level buttons, an indexed icon family |
| `SingleModeScenarioVenusSpiritIcon` | 45 | the fragments, spirits and venus spirits the tree tiles show |

An atlas path is built the same way every other path is —
`Atlas/<type>/<type>`, from `ResourcePath.GetAtlasPath` — and `UIManager.LoadAtlas`
resolves it through the resource loader, keeping a dictionary keyed by atlas type so
a second request returns the same reference. A screen that wants a fixed key instead
of the current view's can pin an override hash, which is what the training screens
do.

What comes back is a `ScriptableObject` of three fields: a `Material`, a `Sprite[]`,
and a `Dictionary<string, Sprite>`. `GetSprite(name)` is that dictionary lookup —
which is why a sprite is not a file and has no path of its own, only a rectangle of
the atlas texture. Every tile drawn from one atlas is therefore one texture upload
and one uv rectangle per sprite.

## Names, and the one trap in them

The tree's tile sprite comes from `AtlasSpritePath.SingleModeScenarioVenus`:

```text
GetSpiritIconSprite(spiritId, spiritNum):
    spiritNum > 14 -> venus spirit, by chara id (9040 -> _01, 9041 -> _02, 9042 -> _03, else _00)
    spiritNum <  9 -> utx_ico_fragment_{spiritId:D2}
    otherwise      -> utx_ico_spirit_{spiritId:D2}
```

The slot number — one-based, the same one the packet uses — is what selects the
family; the spirit id is only the index inside it. The same class also holds
one-argument lookups (`GetSpiritIconSprite(spiritId)`, `GetFragmentIconSprite(id)`)
that format `id - 1` into the *other* atlas. Feeding a spirit id to the wrong
family returns a neighbouring icon or null, with no error either way, and the two
families are distinguishable only by which atlas they read.

## Lifetime: a hash, two indexes and a refcount

Nothing above is freed because a caller is done with a sprite. Ownership is a hash:

| Range | Meaning |
| --- | --- |
| 0–9999 | view hashes |
| 10000–11999 | scene hashes |
| 12000+ | reserved: system, loading, shaders; UI atlases from 12288 |

`LoadOnView(path, viewId)` and `LoadOnScene(path, sceneId)` turn an id into a hash,
and a **zero id means "the view on top of the stack"** — the manager peeks its view
stack, falling back to the scene manager's hub view. That is what the atlas loader
passes, so an atlas a screen requests is owned by that screen and released when it
pops. `LoadOnHash(path, hash)` takes a hash the caller holds, which is what the
dialog-scoped hash accessors are for.

Bookkeeping after a successful load is two dictionaries: path → set of hashes and
hash → set of paths. `Unload(path, hash)` removes one edge and dereferences the
handle; the `UnloadAll*` statements walk a whole hash. A handle whose count falls
below one unloads, and its bundle closes with it.

The consequence for a third party is narrow but absolute: load under a hash you
own and release it, or borrow something already keyed to a screen and never release
it. Releasing a path another system loaded takes the object out from under it.

## Pixels, which is the step outside the game's design

A `Texture2D` that came out of a bundle is normally not CPU-readable: `isReadable`
is false and `GetPixels32` returns nothing useful. The copy that works is the GPU
one:

```text
rt   = RenderTexture.GetTemporary(width, height, 0, 0)
Blit(source, rt)
t    = new Texture2D(width, height, RGBA32, false)
ReadPixels(t, rect, 0, 0)
Apply(t)
pixels = t.GetPixels32()
RenderTexture.ReleaseTemporary(rt)
```

Two conversions come with it. The texture is the whole atlas, so the sprite's
`textureRect` has to be normalised into uv — and Unity's texture origin is
bottom-left while the overlay's is top-left, so both the row order and the v
coordinates are flipped on the way in.

A texture that *is* readable — imported with read/write enabled rather than as a
compressed bundle asset — takes the short path: `GetPixels32` directly, same flip.
Doing either only makes sense on the main thread, and never while holding a lock
the draw pass needs, because the read is a rendering operation and a bundle load
behind it can take long enough to see.

## What the plugin does with this chain

Once per settled turn, for each slot the run reports, it asks the game's own
chooser for that slot's sprite, copies the atlas texture the sprite belongs to,
records the rectangle, and keeps both until the run ends. The atlas is borrowed,
never loaded or unloaded by the plugin: the request goes through the UI manager's
cache under the screen's key, so nothing it does can release art the game still
wants. A tile with no art keeps its colour fill; a tile whose texture will not read
is counted and skipped rather than guessed at. A null sprite is remembered as a
miss *for that slot only* and retried next turn, because a null there means a load
that has not completed, not an asset that does not exist.

## Reading it yourself

The bundle half of this page — the manifest schema, the masking schedule, the padded
container — is enough to build an offline extractor, and that is where this page
stops, because nothing in this workspace reads a bundle. Everything an extractor
needs is re-derivable from the build rather than carried here: the schema and the
prepared statements are string literals in the assembly, the masking keys are a
static byte array in it, and the manifest password is a project preference the
client writes for itself. Two of those three change with a game update, so a tool
built on them has to be re-checked against the build it opens, never assumed.

Evidence: an IL2CPP dump of the Global build of 2026-12-01 (`dump.cs`, its
`stringliteral.json`, and decompiled method bodies), Unity 2022.3.62f2,
`GameAssembly.dll` sha256
`b6477a3c002d15ce88d88fe8bc124512f06755ca7243564f21b8b5754d65598b`. The cache
figures (305,411 files, ~130 MB) come from the same install.
