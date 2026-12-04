# Independent Training

The game's idle feature sends a trainee away on a real-world timer — three
quarters of an hour is normal — and the whole point is that the player goes and
does something else. So the notification has to survive nobody looking at the
game, which rules out anything driven by the screen they are on.

## Two clocks, one deadline

The session's end time is known the moment it starts. So the watcher does not
have to *detect* completion; it only has to remember the deadline and watch the
wall clock:

- a slow poll (every few seconds) reads the game's session on the Unity main
  thread and arms the deadline;
- the per-frame tick compares the deadline against the clock and needs no game
  memory at all, so it is free and safe on the render thread.

Consequently the poll interval only decides how quickly a *new or cancelled*
session is noticed. It never makes the notification late: that lands within a
frame of the deadline.

## Fail closed

Nothing arms unless the game reports the session as running, with an end time
that is both in the future and within a plausible lead. Independent Training runs
for well under a day; a value beyond that is not a long session, it is a unit
mismatch — milliseconds read as seconds — and arming on it would mean never
notifying while looking like it worked. Refusing it is what puts the problem in
the log instead.

A session already over when first seen — the player was away for it — never
notifies: the game's own result screen is waiting for them.

The game can leave the state at "running" past the end time until the player
opens the result, which must not re-arm a deadline that was already announced.
The next session is a different deadline and does arm.

Ordering matters in one place: a poll settles an already-due deadline *before*
folding in a fresh observation, because an observation whose end time has passed
disarms. Doing that to a deadline nobody has acted on yet would swallow the
notification. That is exactly the case where the game was minimised for ten
minutes and the poll wakes up well past the end.

## What the notification says

The line is the game's own text for the trainee — the same line the mobile client
puts in its push notification, shipped with the client rather than served. It is
titled with the character's name, so the toast is recognisable in the action
centre without opening it.

Three fallbacks, in order:

1. the trainee's own line and name;
2. the trainee's line with a title naming the feature, for a character the name
   table has not caught up with;
3. the plugin's own words, for an unreleased character or master data that would
   not answer.

An empty toast is never acceptable, so the last fallback always produces text.

The line is resolved *ahead of the deadline*, at a quiet moment, and never on the
render thread. Doing it at arm time took the game down: arming lands in the
middle of the transition into the montage view, and the master-data walk does not
survive there — the same walk on the home screen is fine, so it is the moment
that is wrong, not the walk. So the lookup waits for a poll where the career
lifecycle is idle — no cutscene, no asset transition, no career view in play,
which is exactly where a player sits while a session runs. One attempt per
deadline whether or not a line is found, so a trainee the table has nothing for is
not looked up again every poll.

The announcement reaches three surfaces: in the game if the player is watching
it, on the taskbar button if they are in another window, and in the notification
centre if they are not at the machine. The tray icon is created when a session is
armed rather than when it lands, because the shell refuses a balloon on an icon it
has not finished establishing.

One line carries both halves of the message in game: the training landed, and
this is what the trainee has to say about it. Whoever sees the overlay is already
looking at the result screen behind it.

## Countdown

The panel shows how long is left and how far along the session is. Progress is
measured against the game's own start and end pair rather than a duration that
would have to be hardcoded, so the bar matches the game's gauge. A session with no
span left to measure reads as finished rather than dividing by zero, and past the
end time the countdown sits at zero instead of going negative — "-0:04:11 left" is
nonsense on a panel.

## Diagnostics

Three questions are worth being able to answer separately, and the debug panel
asks them separately:

- **Is a notification armed?** Not the same as "is a session running": a session
  whose end time was refused as implausible still runs and still counts down on
  screen, but nothing will announce it.
- **Which outfit is out?** The session reports a *card* id, not a character id.
  "Nothing" covers three cases — not polled yet, no session, or a build that
  dropped the accessor — and the panel says which rather than leaving a blank row.
- **What line will be said, if any?** Until a deadline is armed with a resolved
  line, there is nothing to quote.
