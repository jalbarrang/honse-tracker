# Telemetry

A settled turn is published as one protobuf envelope over HTTP to a local
sidecar. Telemetry is **off by default**: a normal user is never affected, and
every entry point is a cheap no-op when it is disabled.

## What is sent

One payload per settled turn, mapping already-read career state onto the wire
schema. No game memory is touched here — the mapping is a pure function, so it
is unit-testable.

The payload carries what used to cross two independent envelopes: the full
snapshot channel, the full extras channel, and the coupling between them —
extras' evaluations pull facility and bond pressure from the snapshot's partner
placements, which now resolves inside one payload instead of across two.

Deliberately not sent: the Grand Masters event log. It only grows, and the
telemetry stream is one message per settled turn.

Two encoding facts a consumer depends on:

- the legacy snapshot payload stays on field 10 and extras on field 11 of the
  envelope; the settled-turn payload is the additive one-of member on field 12.
  The legacy variants remain decodable but are no longer emitted;
- a Grand Live token value is only meaningful alongside the ceiling it was
  measured against, because the ceiling rises during a run.

## Identity and deduplication

The caller creates the capture identity once: the career epoch plus a content
fingerprint. The encoded body is retained unchanged across delivery retries, so
at-least-once redelivery carries identical bytes and the sidecar can deduplicate
replays on that id. See `lifecycle-and-hooks.md` for when an identical
fingerprint suppresses a publish entirely.

## Configuration

`telemetry.json`, parsed into a config that defaults to disabled. Every field has
a default, so an older or partial file still loads, and any parse error yields
the disabled default: telemetry never breaks the plugin.

| Field | Meaning |
| --- | --- |
| `enabled` | master switch, default false |
| per-channel flags | each channel is gated independently of the others |
| endpoint | `http://host:port/path` only; other schemes are refused |
| `auth.token_file` | where to read the bearer token from |

**Authentication is optional and never stored here.** The token lives in a
per-install `install.json`; this crate reads `auth_token` from it and never
generates, rewrites or logs it. The token type has a redacted debug rendering, so
the secret cannot leak through logging or panic formatting. The default install
file is under `%LOCALAPPDATA%` in the vendor's data directory, and `None` when
`LOCALAPPDATA` is unset.

Initialisation reports an outcome rather than a boolean, because a misconfigured
setup must fail **visibly**:

| Outcome | Cause |
| --- | --- |
| Disabled | config missing, or `enabled=false` (the default) |
| InvalidEndpoint | enabled, but the URL is unusable |
| MissingToken | enabled, but no token could be read — carries the path tried, never the token |
| Enabled | running against the endpoint |

None of the variants carry the token. The caller is expected to log the outcome,
so a bad setup fails in the log rather than silently at the receiver.

## Delivery

`publish` is called from the Unity main thread and from hooks, so it must never
block. It encodes, enqueues onto a bounded FIFO with `try_send` (drop-on-full,
counted) and returns. One sender thread performs the blocking POSTs.

Retry policy is a classification, not a guess:

- a connect/IO failure or a 5xx means the sidecar may come back, so the head job
  is retained and the **identical body** is retried after a backoff pause;
- a 4xx means this body is rejected — bad token, malformed payload — and can
  never succeed on retry, so it is dropped and counted instead of retried
  forever;
- later jobs stay queued in FIFO order and are never drained or dropped by a
  head job backing off.

Queue depth is bounded at 256 with at least one full career of headroom: a
career settles about 78 turns, so 256 holds a whole career of settled-turn
payloads more than three times over before anything is dropped.

Durability is explicit: durable at-least-once delivery starts only after the
sidecar commits a payload. The in-process queue is process-lifetime best effort.
Under an unlimited backend outage the head job retries for as long as the process
lives, the queue fills, and further enqueues are dropped with the queue-full
counter.

Shutdown is bounded: it stops accepting jobs, interrupts any backoff wait
immediately, abandons the best-effort backlog, and lets at most one already
in-flight POST finish within the transport timeouts. It never retries forever.

Counters are kept for diagnostics: successful sends, retries of a failed head
job, drops for a full queue, drops because no publisher was running, and bodies
permanently rejected. Tests construct their own counter instance so assertions
stay deterministic.

## Transport

A hand-rolled blocking HTTP/1.1 POST over a plain TCP socket. The only
destination is the local sidecar with a fixed request shape, so pulling in an
HTTP/TLS client (and its API churn) buys nothing; connecting to localhost is
sub-millisecond and `Connection: close` keeps it stateless. The request head is
built by a pure function, so the header shape — including the bearer line — is
testable without a socket.

Only the status line is parsed: 2xx succeeds, 4xx is a permanent rejection of
this body, anything else is transient.

## Schema

The protobuf schema is compiled at build time with a pure-Rust compiler, so
building does not require a `protoc` binary to be installed. That matters for CI
portability more than for local builds.

## Hosted data

Two snapshot sets are downloaded from a published manifest (`filename -> blake3
hash`) into the host's data directory: the tracker's generated resources and the
icon sprites. The game's own static tables are not downloaded at all — they are
read from the client's `master.mdb`, which is described in
[master-data.md](master-data.md). Sync is hash-diff: only changed files are
downloaded, and the local manifest records the last successful hash per file.

Every set is cached in its own subdirectory, with the tracker resources flat in
the data root. Filenames are sanitised — no traversal, no nesting — and a
manifest key may be a `/`-separated relative path only where the set declares
that it is allowed. A download is validated as JSON where the snapshot is JSON;
binary snapshots are size-capped.

The client takes an injectable fetch seam, so unit tests supply an in-memory
implementation and never touch the network.

Base URLs can be overridden per set in config, which is how a local or
alternative mirror is pointed at without a rebuild. A missing set is not an
error: it is logged once and whatever the set would have supplied stays empty.
