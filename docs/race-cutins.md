# Race cut-ins

A unique skill firing stops the race, plays a cinematic, and hands the race back.
The plugin can make it not play at all: the skill banner still appears and the
race carries on, which is what the mobile client does.

## Stop it being queued, not cut it short

A cut-in joins a reserve list when it is created, and the race asks that list
before entering the cut-in state. An empty list means the state is never entered
and every other piece of race code runs exactly as it always did.

The alternative — letting it start and then cutting it short — leaves a state
machine mid-flight, with the race UI hidden and race time paused by whoever
started it. Not worth it when the list is right there.

Assets may still be loaded: the reserve data also carries flags for rare and SSR
cut-ins, and whether those are set by the same call or alongside it is not visible
from a class dump. If so that is wasted loading, not a cut-in that plays.

## The game's own setting is not this

The game offers long, once-a-day and short cut-ins, and short is a real
improvement you can turn on in the options menu with no mod at all. What it does
not offer is off, which is the only reason this exists.

## Off by default, and honest when it fails

Every other hook in the plugin reports what the game did and changes nothing.
This one changes what the game does, so it stays off until asked for, and the hook
is not installed until the first time it is turned on.

Both overloads of the entry point must land: one overload left unhooked is a
cut-in that still plays, which reads as the feature being broken rather than
partly applied. If installation fails, the flag returns to off rather than
claiming something the game is not doing — a caller that persists the setting
reads the flag back rather than saving what it asked for.

Every category interrupts the race to play something, so every category goes; the
category is logged in case that ever wants to be finer.
