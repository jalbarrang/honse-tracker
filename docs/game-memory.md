# Game memory

How this plugin reads the game's state, and what is known about the shapes it
reads. Everything here is a fact about the game or about reading it safely, not
a description of where the code lives.

## What is read

| Area | Where it comes from |
| --- | --- |
| Career stats, energy, fans, turn, training levels, stat caps | the active career's trainee object |
| This turn's facility preview: failure rate, stat gains, support presence | the career's home/turn info |
| Support deck identity and friendship values | the trainee's equipment and evaluation lists |
| Acquired skills, skill hints, skill points | the trainee object and its skill list |
| Career conditions (`状態`) | the trainee's chara-effect id array |
| Races the player reserved | the career's race-reserve deck |
| Fired story events | the career's story-info dictionary |
| Independent Training timer | its own singleton, described below |
| Veterans (every trained character owned) | the account's trained-character store |
| Master data: text, races, music, shop rows, goddess groups | the master data manager |

## The access model

The plugin runs inside the game's process and holds raw pointers to live
managed objects. There is no ownership, no rooting and no borrow: a pointer is
valid only as long as the game keeps the object alive, and the garbage
collector can move anything it owns.

Three rules follow from that, and every read in the project obeys them.

**Read fields, do not call methods, wherever a field will do.** A managed
exception unwinding through an `extern "C"` frame is not catchable from Rust —
it aborts the process (`0xc0000409` is the code this produced). A field read
cannot throw, cannot allocate and cannot have side effects. Calls are reserved
for values that only exist as a return value, and those are made where a
failure costs a capture rather than the game.

**Call only simple property getters on the main thread.** `get_Speed`,
`get_Hp`, `get_IsPlaying` are getters over fields. `GetCurrentTurn`,
`GetFinalTurn`, `GetRemainTurnNum` and anything under `MasterDataManager` do
master-data lookups; called during an asset transition or off the main thread
they take the game down. The turn number is read directly from its obscured
backing field for this reason.

**Never let a bad pointer become a crash.** Reads null-check at every hop,
refuse implausible lengths (`List`/array counts beyond a few hundred for lists
the game keeps small), and are wrapped so a panic costs the capture, not the
process.

Thread contract: the Unity main thread, unless a doc says otherwise. The
garbage collector may move live objects on any other thread.

## Value types worth knowing

Offsets are 64-bit, from the game's own metadata.

### `System.String`

| Offset | Contents |
| --- | --- |
| `0x00` | object header: klass, monitor (16 bytes) |
| `0x10` | `int32` length in UTF-16 code units |
| `0x14` | UTF-16 data |

### Arrays

| Offset | Contents |
| --- | --- |
| `0x18` | element count |
| `0x20` | inline element buffer |

For reference-type element arrays each slot is an object pointer. For
value-type arrays the elements are inline, so the stride is the runtime's
element size, not a guessed size.

### `List<T>`

Storage is `_items` (a `T[]`, usually longer than the list) with the length in
`_size`. Reading both is equivalent to `get_Count`/`get_Item` without the two
managed calls. The documented field names differ across Unity versions
(`entries` and `_entries` both appear), so field lookups try both.

### `Dictionary<K,V>`

The backing `entries` array of the `Dictionary` is one field read and is what
gets walked; enumerating through the API would mean building a managed
enumerator and calling into game code with it. An entry is live when its
`hashCode` is positive — removed entries leave holes holding stale pointers.
`count` (how far `entries` has ever been written) is the bound to walk, not
`Count`, which stops short of entries past a hole. Entry stride and the
`hashCode`/`value` offsets come from the runtime's own metadata rather than
from a hardcoded layout.

For a reference-type value, `TryGetValue(key, out V)` is called with an
oversized output buffer and only the first word (the object pointer) is read.

### CodeStage `Obscured*` wrappers

The game deliberately obscures many fields.

| Type | Layout | Plaintext |
| --- | --- | --- |
| `ObscuredInt` | `i32 currentCryptoKey`, `i32 hiddenValue`, `bool inited`, `i32 fakeValue`, `bool fakeValueActive` (20 bytes) | `hiddenValue ^ currentCryptoKey` |
| `ObscuredLong` | the same shape in `i64` (40 bytes) | `hiddenValue ^ currentCryptoKey` |
| `ObscuredBool` | `u8 currentCryptoKey`, then `i32 hiddenValue` at the next 4-byte boundary (12 bytes) | one of two sentinels keyed by the byte key |
| `ObscuredString` | a class: a `System.String` key plus a `byte[]` of UTF-16LE code units | each code unit XORed against the key, cycling |

Two traps are recorded here because both produced plausible-looking wrong
numbers rather than failures:

- **`ObscuredBool` does not decode like the others.** It stores a sentinel, and
  its key is one byte wide even though it keys four. Widening the key to 32
  bits and comparing against zero reads every such field as the same value.
  That was the behaviour until 0.5.
- **The whole value type is copied, not the field you want.**
  `il2cpp_field_get_value` writes the entire struct, so the destination buffer
  has to fit the largest of the wrappers. Sizing it to the two fields that
  matter smashed the stack, and thousands of reads took the game down
  (`0xc0000005`). The buffer is 64 bytes, and a field whose runtime size
  exceeds it is skipped rather than overrun — the size is asked of the runtime,
  because a metadata dump is a fact about one build.

### Element stride

An obscured `int` array is *not* 8 bytes per element. `ObscuredInt` carries a
key, a hidden value, two flag fields and a fake value, so the stride is well
over 8. Striding by 8 decodes element 0 correctly — the two ints it needs come
first — and then reads across field boundaries, which yields convincing fake
data (element 1 came back as `fakeValue ^ inited`, i.e. a very plausible `1`).

The stride comes from the runtime. Ask about the *element* class, not the array
class: `il2cpp_class_array_element_size` handed an array class answers
truthfully and uselessly with 8, the size of a reference. The array's class has
to be resolved to its element class first.

## Field names

C# writes one field four ways depending on how it was declared:

| Declaration | Name in metadata |
| --- | --- |
| private field | `_viewerId` |
| auto-property | `<ScenarioId>k__BackingField` |
| public field | `Type` |
| any of the above | the bare name |

`WorkTrainedCharaData.TrainedCharaData` uses all four. Field lookups therefore
take a *logical* name (`viewerId`, `successionCharaList`, `upgradeHistoryList`)
and try each spelling, with the exact spelling tried first. Lookups from a
derived class resolve fields declared on a base class, which is why an
`AcquiredSkill` finds `_masterId` where `SkillDataBase` declares it.

A wrong field name does not fail. It returns zero, which reads as data — hence
the spelling search, and hence the tests that pin known values.

## The career chains

### Active career

```text
WorkDataManager (singleton)
  → SingleMode                      → WorkSingleModeData
      _isPlaying, _totalTurnNum
      HomeInfo                      → WorkSingleModeHomeInfo       (turn info)
      Character                     → WorkSingleModeCharaData      (the trainee)
      ScenarioLive                  → WorkSingleModeScenarioLive    (Grand Live)
      WorkScenarioFree              → WorkSingleModeScenarioFree    (Trackblazer)
      RaceReserveContext            → reserve deck
      StoryInfoListDic              → dictionary of played events
```

`WorkSingleModeCharaData` carries the stats, `_acquiredSkillList`,
`_skillTipsList`, `ScenarioVenus`, the evaluation list, the equipped support
cards, the chara-effect id array and the aptitude getters.

### Trainee outside a career

Both the active career and Independent Training end at a
`WorkSingleModeCharaData`, via two different hops:

```text
WorkDataManager
  <SingleMode>k__BackingField          → WorkSingleModeData
      <Character>k__BackingField       → WorkSingleModeCharaData
  <IdleSingleModeData>k__BackingField  → WorkIdleSingleModeData
      _workCharaData                   → WorkSingleModeCharaData
```

Callers cannot tell which mode answered. What they can tell is that the result
needs only field reads: identity, stats, aptitudes and the skill-point balance
are read off the trainee object, so they are available on a menu screen where a
full snapshot is not.

The result screens after an Independent Training run report `_isPlaying`
false and `_workCharaData` null; the last remaining place a trainee can be is
the `Character` field with `_isPlaying` off, which may be stale after a
finished career.

### Account veterans

```text
WorkDataManager
  → trainedCharaData                 → WorkTrainedCharaData
      dataDic                        → Dictionary<int, TrainedCharaData>
      allDataDic                     (also holds borrowed and ghost entries)
      _favoriteDataDict              → Dictionary<int, FavoriteData>
```

`dataDic` is the account's own collection; `allDataDic` also carries borrowed
and ghost entries the player does not own. An export reads `dataDic`.

`AddTrainedCharaArray` is handed the server's `Gallop.TrainedChara[]` when a
career finishes, so the finish hook can ask for exactly those entries instead
of walking the whole roster. Those ids are plain `System.Int32` fields on the
server type — not obscured, no key to decrypt.

`TrainedCharaData._favoriteData` is filled in as the list screen walks the
roster, so it is null until that screen has been opened; `_favoriteDataDict`
comes from the server response and is complete from the start.

### Master data

```text
Singleton<MasterDataManager>
  _<masterString>k__BackingField            → Gallop.MasterString
      GetText(Category category, Int32 index)   the localized text table
  masterSingleModeVenusSpiritGroup          → fragment id → goddess chara id
  masterSingleModeVenusSpiritEffect         → effect rows per effect group
  masterSingleModeLiveSquare                → lesson square name and cost
  masterSingleModeLiveSongList              → live id → song name
  masterSingleModeFreeShopItem              → shop item → effect group
  masterSingleModeFreeShopEffect            → effect group → effect type/value
  MasterSingleModeEvaluation                → bond target id → record
```

`text_data` is the same table as `master.mdb`, keyed by `(category, index)`.
Reading it live rather than shipping a copy means the text follows the player's
client, including a language the plugin has never heard of.

The runtime manager is for single lookups. The bulk static tables — a support
card's event chain and the skills behind a hint group — come from the client's
`master.mdb` file, described in [master-data.md](master-data.md).

**`MasterString.Category` has no literal values in the metadata dump.** A
caller either knows the integer (query `master.mdb`, whose `category` column
stores the same number) or discovers it. Category 469 is the Independent
Training completion line; category 6 is character names. The shop's
item-name category is discovered by probing integers and keeping the one that
resolves the most known item ids to non-empty names.

## This turn's facility preview

```text
WorkSingleModeData.HomeInfo              → WorkSingleModeHomeInfo
  TurnInfoListDic                        → Dictionary<CommandType, List<TurnInfo>>
    [Training]                           → this turn's five facilities
      CommandId                          → facility command id
      TrainingFailureRate                → plain int, percent
      ParamIncDecInfoDic                 → Dictionary<ParameterType, ParamsIncDecInfo>
      BonusParamIncDecInfoDic            → the same shape, bonus component
      TrainingHorseList                  → (target_id, is_guest) of supports present
```

A facility's displayed gain is base + bonus, summed per stat over four
components (`Value` and `BonusValue` in each of the two dictionaries). The
bonus dictionary holds the client-computed support-card and
scenario-amplifier gains; `ParamsIncDecInfo.BonusValue` is always 0, confirmed
in-game on an amplifier turn. Summing all four components keeps a future
non-zero `BonusValue` correct.

The flags are indexed by `ParameterType` (Speed, Stamina, Power, Guts, Wiz) —
the game spells the fifth `Wiz`, not Wits.

### Command ids identify the scenario

Each scenario numbers its five facilities differently. The Speed facility's
command id is the tell:

| Scenario | Speed facility command id |
| --- | ---: |
| URA Finale (base set) | 101 |
| Unity Cup / Aoharu set | 601 |
| Trackblazer | 1101 |

Training levels are read through `GetTrainingLevel(commandId)` with the set
that matched.

### Near-rainbow bond pressure

Bond 80 is where a support becomes *rainbow*-trainable. Near-rainbow pressure
is the plugin's own number in `0..=1`: it rises as a support's bond approaches
80, and is 0 once the support is already at or past it. Where several supports
sit on one facility the pressures combine as a soft-OR, `1 − ∏(1 − p_k)`,
over non-guest partners only.

## The career snapshot

One read assembles everything a panel or a telemetry frame can need: stats,
energy, fans, turn, motivation, skill points, per-stat caps (live, including
scenario raises — never a constant), the ten race aptitudes
(`RaceDefine.ProperGrade`: Null=0, G=1 … S=8), card star/rarity, training
levels per facility, this turn's failure rates, stat gains and bond pressure,
the trainee's card id, the active scenario's raw id, the scenario-specific
state, the trainee's chara-effect ids and the reserved races.

Two things are deliberately *not* in memory: the trainee's greeting line and
the overall evaluation rating. The first is a master-data lookup, the second is
computed.

A smaller variant exists for shop screens, which re-reads only what a purchase
can move: the five stats, energy, the skill-point balance and the active
scenario's state. Buying `Guts +5` for `Pa10` should move both sides of that
trade.

## Aptitudes, rarity, caps

- Ten aptitude grades come from `RaceDefine.ProperGrade` getters (0 args).
- Star/rarity is `get_CardRarityData().Rarity`, 1–5, and drives the unique-skill
  bonus multiplier.
- Per-stat caps are the live `MaxSpeed`/`MaxStamina`/… obscured fields. All-zero
  means unresolved, and callers must not print `0` as a denominator.

## Support deck and friendship

- Deck identity is `EquipSupportCard.<Position>` and `<SupportCardId>`, read as
  obscured fields. The conversion entry point that turns equipped cards into
  evaluation data **must not be called on a refresh cadence**: it mutates live
  equip and evaluation state and corrupts the career profile. Field reads are
  pure. Position matches the deck slot in the friendship list (1–6); when the
  position field is missing, array index + 1 is used.
- Friendship values come from the evaluation list on the trainee, which also
  carries `get_StoryStep` (support-card story progress) and
  `get_GuestCharaId` (0/`-1` for non-guests).
- Fired story events are
  `StoryInfoListDic`, a dictionary of lists of `EventInfo` with plain `Int32`
  `EventId`/`StoryId`/`CharaId`. Counting how many of a card's chain events
  have fired is what turns that list into progress.

## Skills, hints, points

- `_acquiredSkillList` holds the learned skills. Reading the ids alone needs
  only `_masterId` off each element and calls nothing, which is what the
  planner uses; resolving names costs a master-data lookup per skill and is the
  kind of call that has taken the game down on a screen that was still
  settling.
- `_skillTipsList` holds the shop discounts. A hint names a skill *group* and a
  rarity (`GroupId`, `Rarity`, `Level`, all obscured), never a skill id;
  `skill_id / 10` is the group, rarity 1 is white and 2 is gold, level 1–5 is
  the discount. A hint with no group is treated as unread rather than as skill
  id 0.
- The skill-point balance is a field read, so it works for a trainee who is
  not the active career's.
- A hint list that could not be read and a career that holds no hints are
  different answers, and stay different: the planner needs to know whether its
  discounts are missing.

## Reserved races

```text
WorkSingleModeData
  RaceReserveContext → SingleModeRaceReserve.Context
    ReserveRepository → SingleModeRaceReserveRepository
      GetActiveDeckEntity() → SingleModeRaceReserveDeckEntity
        DeckInfo → SingleModeReservedRaceDeck { race_array }
          SingleModeReservedRace[] { year, program_id }
```

Every hop is a property or field read, no master-data lookups. `program_id`
resolves to the concrete race on the display side.

## Independent Training

The game's `IdleSingleMode` feature: a trainee is sent off, a real-world timer
runs, and the run comes back when it lands. The montage screen is view 6600.

```text
WorkDataManager
  IdleSingleModeData → WorkIdleSingleModeData
    State, StartTime, EndTime
    CharaId            (a card id despite the name)
    PlayingState       (C# declaration order)
```

`EndTime` is what the in-game gauge counts down to, and it is known the moment
the session starts. That is why the plugin can say *when* the training lands
rather than noticing *that* it landed, from any screen.

`get_CharaId` returns a **card** id (101601), not a chara id (1016). The
countdown and the notification work without it, so it is bound optionally: a
rename should cost the trainee's name and nothing else.

The trainee's completion line is `text_data` category 469, one line per
character, shipped with the game rather than served. It is the same line the
mobile client puts in its push notification. Reading it on the arming path —
the screen transition into view 6600 — took the game down; the same call on a
quiet frame a minute later is fine. The moment matters, not the walk.

## Scenario dispatch

`get_ScenarioId()` returns `single_mode_scenario.id`, **not** release order.
See `scenario-ids.md` for the build evidence: 3 and 4 are swapped relative to
release, and dispatch must never use release order, probe order or the presence
of a work object.

There is no reader fallback: a reader that returns nothing stays nothing, and
an unknown id probes no reader at all.

### Grand Live (Our Grand Concert)

```text
WorkSingleModeData.ScenarioLive → WorkSingleModeScenarioLive
  Performance                   (a value-type field: five obscured ints)
  TotalMusicIdArray             (live ids of songs learned)
  tree squares, with names and costs from master data
```

- Tokens are Dance, Passion, Vocal, Visual, Mental — Mental is displayed as
  "Composure". Order is the display order.
- The per-token ceiling is **not a constant**: it rises as the run progresses
  and is read from the game every capture. All-zero means unresolved, and must
  not be printed as a `0` denominator.
- Concert ceilings, in order, are 200, 300, 400 and the closing Grand Concert,
  which raises the ceiling again but offers **no new songs**. Leaving that tier
  out made the concert readout vanish at cap 400.
- A square's affordability is the game's own `CanGetTreeSquare(squareId)`, not
  a comparison of cost against tokens. The game knows about prerequisites and
  per-turn limits; a cost comparison would silently disagree with it. Without
  that call, squares are reported and none is claimed affordable.
- Squares are returned in the game's own `GetSortId` order so the panel reads
  row for row against the screen behind it. Reordering by affordability broke
  that correspondence.
- Costs are stored as five `(PerfType, PerfValue)` pairs and assembled. `PerfType`
  is 1..=5 with 0 meaning "none".
- Learned songs come from `TotalMusicIdArray`, resolved through
  `MasterSingleModeLiveSongList.GetWithLiveId` — so a song is identifiable after
  purchase, when it is no longer on the tree.
- The song catalogue is static data transcribed from uma.guide. The tree tells
  you what is on offer now; planning in Junior year needs the whole catalogue.
  Name matching between the two sources lowercases and keeps only alphanumerics,
  because transcriptions differ on apostrophes (`'` vs `’`) and drop decorations
  like `☆` and `♪`. What the planner should compare is the per-token cost, and
  what it should show is the game's live number.
- Known technique requirements per concert window follow GameTora's observed
  lesson patterns: an initial prefix then a repeating cycle.

### Trackblazer (Make a New Track)

```text
WorkSingleModeCharaData.WorkScenarioFree → WorkSingleModeScenarioFree
  CoinNum, ShopId, SaleValue, WinPoints
  PickUpItemInfoArray → SingleModeFreePickUpItem[]
      shop_item_id, item_id, coin_num, original_coin_num,
      item_buy_num, limit_buy_count, limit_turn
  UserItemInfoArray   → the player's inventory
```

All plain `Int32` getters. Item names come from master data
(`SingleModeScenarioFreeItemName`) and effect values from the shop-effect
master table. Master data exposes raw `effect_type`/`effect_value` ints whose
meaning is not decoded, so the human-readable effect text and the editorial
worth tier are curated from uma.guide, keyed by `item_id` — the shop icon
filename `scenario_free_item_icon_0XXXXX` carries the same number. Unlisted
items fall back to the raw master value. Purchase caps of 0 mean unlimited;
`limit_turn` 0 means unknown.

### Grand Masters (Legacies Immortal)

```text
WorkSingleModeCharaData.ScenarioVenus → WorkSingleModeScenarioVenus
  SpiritInfoArray            { spirit_num, spirit_id, effect_group_id }
  VenusSpiritActiveEffectInfoArray { chara_id, effect_group_id, begin_turn, end_turn }
  VenusCharaInfoArray        { chara_id, venus_level }
  VenusRaceHistryArray       { race_num, turn, result_rank }

MasterDataManager
  masterSingleModeVenusSpiritGroup    Get(spirit_id) → chara id
  masterSingleModeVenusSpiritEffect   GetListWithSpiritEffectGroupId(g)
```

The four array names are the server packet's own, `Histry` included. They were
learned from a BepInEx sister plugin that reads the same chains through
Il2CppInterop; verify them against a class dump after a game update, because a
renamed field reads as a silent zero here.

The game sends a whole `venus_data_set` and the client works out the difference:
nothing on the scenario object says "you gained a fragment". Two consecutive
packets are what make an event, so Grand Masters tracking is stateful — it keeps
the previous packet per career and diffs against it.

Consequences worth knowing:

- The first packet of a run is the baseline, not a gain list. A fresh career's
  first packet already holds every fragment on the tree.
- A turn that goes backwards inside one run means the packet belongs to a new
  run.
- A new race-history row is the only packet change that identifies the action
  that produced it, and a target race always double-drops — that is the
  difference between one and two fragments per slot.
- A slot the master tables cannot name is skipped by the diff that first sees
  it, and every later diff compares against that same packet, so the fragment
  is missing for the rest of the career. That count is cumulative and must not
  drop back to zero.
- A table that has not loaded yet will answer next turn; a row that is not
  there will not. Caching the first as a miss loses a fragment, so table data
  is cached only when it is an answer.

The tree has 16 slots. Bottom slots carry fragments the master tables can name;
merged slots (8 and up) carry ids those rows do not describe. Effect types:
1..=5 are the five stats and 30 is skill points — the numbers are the master
row's, not an ordering, so they are matched rather than arithmetic.

Turn layout: Junior is 1..=24, Classic 25..=48, Senior 49..=72, and everything
after is the finale. That split is what the guide's 3-4-4-1 burst plan counts
against; check it if the game changes its turn layout.

## Verification notes

Facts above carry the build they were checked against, because they are facts
about one build:

- `il2cpp_classes.txt`, Global 2026-08-30 — field names, the trainee chains.
- `il2cpp_classes.txt`, Global 2026-09-03 — Independent Training.
- `il2cpp_classes.txt`, Steam Global 2026-09-08 — lesson squares.
- `il2cpp_classes.txt`, Global 2026-09-13 — server `TrainedChara`.
- `il2cpp_classes.txt`, build 2026-05-30 — Trackblazer shop chains.
- GameTora's lesson patterns, checked 2026-09-08.
- umadump's `json_encoders.py` / `game_structs.py` — the veteran chain and
  field selection, checked 2026-09-06.
- uma.guide — the song catalogue and the Trackblazer item notes.
- A live session, build 2026-09-03 — the card-id shape of `get_CharaId`.

What the plugin still guesses: the Trackblazer item effect meanings (curated,
not decoded) and the shop item-name category (probed at runtime). Both are
logged so a build that changes them shows up in the log rather than in the
panel.
