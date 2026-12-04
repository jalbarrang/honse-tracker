# Lifecycle, hooks and the read gate

Reading game memory is only safe in one career state. Everything here exists to
make that state a fact the runtime enforces, not a hope.

## The one rule

**IL2CPP career reads are permitted in exactly one lifecycle state: the command
select screen after the game has finished rebuilding it.** Every other state
fails closed.

The state is a single atomic value. Unknown values decode as "idle", so
corruption or a missed event fails closed. Nothing but a post-original UI
completion hook can enter the permitted state — not a timer, not a screen
observation, not fresh server data.

There is no periodic career poll. A capture takes about 80 ms, and asset
unloading can start on another thread mid-read, so a timer-based capture races
use-after-free no matter what it checks before starting. Polling a tick is fine;
polling the career is not.

## States

| State | Means | Reads | Panels |
| --- | --- | --- | --- |
| Idle | no career view known | closed | hidden |
| CareerLoading | start/load data arrived, play-in not finished | closed | hidden |
| CommandSelectActive | command select rebuilt, player can act | **open** | visible |
| CommandInFlight | a command was submitted, its coroutine runs | closed | last capture |
| AssetTransition | fresh data may exist, assets/UI are being replaced | closed | last capture |
| RaceActive | paddock and race flow | closed | hidden |
| CutsceneActive | story, concert or other playback | closed | hidden |
| CareerMenu | in-career screen that is neither command select nor playback | closed | last capture |

`CareerMenu` is where shops, lists, the completion summary and the Quick-mode
story text live: nothing is covering the screen, so panels keep painting their
last settled capture, but assets can move underneath a read, so reads stay
closed. The dividing line against `CutsceneActive` is whether a panel would be
drawn over a video, not whether the player is idle.

`CareerComplete` is the exit, not the summary: the pre-complete screen is still
career mode and keeps its panels; the completed screen is done and stops.

## Edges

Hooks are passive. Each one advances the lifecycle by one state and, at most,
holds a capture request.

| Edge | When | Effect |
| --- | --- | --- |
| command submit | before the original submit runs | CommandInFlight |
| command-select setup returned | after `SetupCommandSelectStart*` completes | CommandSelectActive, holds a capture |
| command-view play-in completed | after `OnCompletePlayInCommandView` returns | CommandSelectActive, holds a capture |
| server response applied (`Apply*`) | after the game writes fresh server state | AssetTransition, holds a capture |
| view changed | per-frame view-id poll | classify by screen, holds a capture |
| career start / load | in the response set | CareerLoading |

Two details of the hooking layer matter:

- The command submit hooks wrap methods that return an `IEnumerator`. A `void`
  hook leaves garbage in the return register and the game crashes when the
  coroutine starts, so the trampoline's return value is forwarded. The `Apply*`
  methods all return `void`, which is why they carry no such trap.
- Original-first ordering: the lifecycle may only be announced after the
  original has run and the single-mode objects have been rebuilt.

The plugin does not hook the view-change method. The host already hooks that
address, and a second hook on one target is refused by the detour engine, so a
plugin hook there would always fail. The screen id is polled once per present
tick instead, and the resulting event is dispatched when it changes. Detecting a
transition one frame late is acceptable because the screen is only a classifier:
it cannot open reads.

## Capture scheduling

A capture request is a flag plus a small amount of bookkeeping. Requests are set
by the edges above and coalesce; they survive until a state that permits a read.

Per frame, an atomic pump decides whether to schedule the capture callback onto
the main thread. The conditions:

1. the lifecycle is `CommandSelectActive`;
2. no callback is already in flight (or the in-flight one looks lost, in which
   case its slot is reclaimed so capturing cannot wedge forever);
3. a request is held.

The callback re-checks the lifecycle before touching memory — the schedule-time
check is not the protection, the run-time one is — and consumes the request
before reading, so an edge that fires during the read re-requests and is not
lost. The read and the telemetry publish sit behind a panic guard: one bad frame
must not unwind across the `extern "C"` boundary and must not wedge the loop.

## The one read outside the gate

Shop screens only. Spending scenario currency and watching the numbers move is
the one place where the player is looking at a number that the last settled turn
cannot answer.

That refresh is deliberately narrow: it names exact screens rather than a
category, because a category silently widens as screens are catalogued. It reads
only what a purchase can move — the five stats, energy, the skill-point balance
and the active scenario's state — not skills, not evaluations, not the deck, and
not any master-data lookup that is not the scenario's own. It is rate-limited to
a few times a second, which is far more than a human buying things needs. It
never grants itself permission; the caller decides when it is safe, and the
screen is re-checked on the main thread immediately before the read.

## Capture identity and deduplication

Several edges can fire for one settled turn (a command completion and a view
return, for instance). Publishing each one would put three identical rows in the
telemetry stream, so:

- a completed turn's content is hashed **before** identity is stamped, so two
  reads of the same game state fingerprint identically;
- an identical fingerprint to the previous capture is suppressed;
- changed content on the same turn publishes under a new capture id.

A career epoch namespaces capture ids. A new epoch starts on the first capture of
an active career, on a deck change, and on a turn rewind — both of the latter
signal a new career even when the game keeps reporting the career as playing
across the transition. Because the epoch timestamp is part of the id, identical
content in two distinct careers (an untouched turn 1 of the same trainee and
deck) cannot collide on the store's primary key. Retries of an already-published
body reuse the identical encoded bytes, so at-least-once delivery is safe.

## Screen identity versus policy

These are two different questions and are answered separately:

- *Which screen is this?* One table of view ids to named screens, with an
  `Unknown` for uncatalogued ids. It says nothing about what the screen means.
- *What does that mean for reads and panels?* An exhaustive match over those
  screens.

The separation exists because the earlier design mapped ids straight onto
behavioural buckets, which discarded the identity at the first step: a
miscategorised id was invisible. View 1620 was labelled "concert" and hid the HUD
for months while actually being the Techniques Shop, and 1400 was labelled "race"
while actually being the Skills Shop. Neither was visible in a log, because by
the time anything was logged the identity was gone.

The policy match is exhaustive, so adding a screen does not compile until its
behaviour is decided. The regression that motivated the split — those two shops
must reach `CareerMenu`, which keeps reads closed but lets panels paint — is
pinned by a test.

No screen grants read permission. The choice each screen really makes is whether
panels keep painting.

## Diagnosing a lifecycle bug

A structured diagnostic line is emitted per passive edge:

```text
seq=<n> t_ms=<unix ms> hook=<name> phase=<before_original|after_original|event>
reason=<edge> state=<state> permitted=<0|1> turn=<n|na> view_id=<n|na> thread=<id>
```

`permitted` proves at a glance that no read happened in an unsafe window, `seq`
proves ordering across hooks, and `thread` correlates edges to the Unity main
thread. A turn is only read on a permitted post-original completion edge; every
other edge logs `na`.

## Teardown

On shutdown the plugin stops scheduling captures, drops held requests, disarms
the view poll, dispatches a shutdown event so every subscriber unhooks, and only
then lets the host free the module. A DLL that unloads while it still owns the
window procedure leaves a pointer into freed memory, and the next keystroke takes
the game down with it; a notification icon whose process is gone leaves a ghost
in the tray.
