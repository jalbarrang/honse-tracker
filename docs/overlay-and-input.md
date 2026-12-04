# Overlay, input and theme

The HUD is drawn by this plugin, not by the host. It has its own egui context,
its own D3D11 pass and its own theme, driven from the host's present callback.
Nothing of the host's egui is touched, which is why the panels render whether or
not the host's menu is open.

## The render pass

**Nothing derived from the backbuffer survives a frame.** A cached render target
view holds a reference to the backbuffer, the game's `ResizeBuffers` then fails,
and the symptom is a resolution or fullscreen switch that silently stops working.
So every frame: get buffer 0, make the view, paint, drop it. The device, the
immediate context and the egui renderer are not backbuffer-derived and are
cached.

**Colour space.** egui blends in gamma space, so the render target must be
viewed as non-sRGB. The game's swapchain may well be sRGB, so the view is created
with the format explicitly downgraded rather than inherited, or every panel comes
out washed out.

**Pipeline state.** The egui pass overrides the input assembler, vertex and pixel
shader, rasterizer state, viewport and scissor, pixel-shader slot 0 SRV and
sampler, and the output merger's render targets and blend state — and puts none
of them back. The plugin paints from inside the game's `Present`, so anything left
altered is inherited by whatever the game does next. In practice the game rebinds
most of it at the start of its own frame, so omitting the backup usually looks
fine — right up until it does not, on one driver, in one scene. The state is
captured before the pass and restored by a guard that runs on `Drop`, so an early
return or a panic cannot skip the restore.

**Failure policy.** A resize or fullscreen transition reliably produces a few
transient failures; treating the first as fatal makes the HUD vanish on the first
alt-tab. Only a sustained run of failures disables the overlay for the session. A
failed frame also stops the overlay from claiming the pointer, because an overlay
that is not painting cannot know where the pointer is.

## Panels

A panel is a registered draw callback with a stable id, a corner anchor, an inset
and a width. The callback returns whether it drew anything, and the registry needs
that answer rather than an early return: a panel that painted nothing has no box,
so a title strip measured off one would be an invisible grab target sitting over
the game.

The panel paints its own chrome (background, border, rounding, padding) so it can
skip it. Drawing chrome in the registry left an empty box on screen for a panel
with nothing to say, which reads as a bug rather than as absence.

Positions are stored as a corner plus an inset, so a resolution change moves
nothing. Config files use the anchor's name, never an index, because an index
would renumber if the set grew. An unknown name fails rather than defaulting, so a
typo surfaces instead of silently moving a panel.

Insets are clamped non-negative: a panel pushed past its own corner would leave
the screen with no way to see it and drag it back.

### Dragging

The top strip of a panel is its handle, and it is the panel's own header row — the
registry draws no header of its own. The strip is a fixed height rather than
measured, because every panel opens with a one-line title in the same font.

A drag moves a rectangle; the stored form is a corner plus an inset. So the
placement is re-derived from the drawn rectangle every frame, with the corner
picked as the one nearest the panel's centre. That is what lets a panel be dragged
anywhere on screen instead of only inward from its starting corner, and the
position does not jump when the corner changes because the inset is measured
afresh from the same rectangle. The rectangle is clamped into the screen first, so
no drag can park a title bar off the edge where it cannot be grabbed again. What
egui drew is the truth, because it constrains the area to the screen — deriving
the stored placement from the drawn rectangle means a position saved at a
resolution the game no longer runs at corrects itself on the first frame.

The drag itself is owned by the registry; persisting where the panel landed
belongs to the plugin, which owns the config. A pointer to a panel parked over the
thing it was reporting on, or a saved position from another resolution, is
recoverable with one "reset layout" action that puts every panel back where it
registered.

### Taking the mouse

An overlay with nothing to click never takes a click. A panel claims its whole
area only while it has something to click, and the title bar is claimed
separately, from the rectangle it ended up with. Everything else reaches the game.

## Input

### Hotkeys

The host exposes no window-procedure hook, so chords are polled with
`GetAsyncKeyState` once per present tick: edge-triggered on the down transition,
gated on the game window being foreground. A chord held while the game is
unfocused resets its edge state, so it does not fire on refocus. Non-Windows
builds compile the registry and never fire, which keeps tests platform-free.

**The leader is Ctrl+Shift**, because an overlay chord must never be something a
player could type:

- a bare key or Shift alone types characters;
- **Ctrl+Alt is AltGr on Windows.** On non-US layouts AltGr is how everyday
  characters are typed — on a Spanish keyboard `AltGr+2` is `@` — so a Ctrl+Alt
  chord fires while the player types ordinary text.

Ctrl+Shift produces no character on any layout. Registration refuses anything
without Ctrl or Alt, deliberately: a binding that steals keystrokes from an
in-game text field is worse than no binding, and registering it silently surfaces
as the game "eating" characters for no visible reason.

Repeats are counted in present ticks rather than milliseconds, so the poll needs
no clock: roughly a 0.4 s delay then about 15 repeats a second at 60 fps. Repeats
are for nudging things (a cursor, a panel position), never for toggles — a toggle
that repeats flickers.

### Swallowing chords

Polling observes keys and consumes nothing, so every overlay chord is also
delivered to the game: `Ctrl+Shift+Down` moves the planner cursor *and* the
game's, and `Ctrl+Shift+D` reaches the game as `D`. No choice of key fixes that,
because the game reads keys without checking modifiers.

The only way to consume a keystroke is to be in the message path, so the plugin
subclasses the game window and drops the key messages matching a registered chord.
Two properties of that design are deliberate:

- **It swallows; it does not dispatch.** Hotkeys still fire from the poll. If the
  subclass fails to install, or the game reads the keyboard through Raw Input
  rather than window messages, the overlay keeps working as before — leaking keys,
  but working. Making firing depend on the subclass would fail closed into no
  hotkeys at all.
- **It chains, it does not replace.** The previous window procedure is called for
  everything not swallowed. The host hooks this window too, so replacing rather
  than chaining would break its menu.

Keyboard reaches the game through two paths, and swallowing only the legacy one
provably does nothing: `WM_KEYDOWN` and Raw Input (`WM_INPUT`). Both are filtered.
`WM_CHAR` is filtered on modifiers alone, since the virtual key is gone by then
and a chord reaching the character stage would type into a focused text field.
Keyboard messages are logged (bounded) so a run can prove whether the plugin is in
the message path at all: a key that never appears there means the game is not
reading the keyboard through this window's messages.

Mouse messages are always recorded and only sometimes eaten. Movement is never
dropped — the game's cursor would stick — and buttons are dropped only while the
overlay holds the pointer. Without `TrackMouseEvent` there is no `WM_MOUSELEAVE`,
so losing focus is the reliable moment the pointer stops being the overlay's. The
wheel reports in screen coordinates and carries no usable position, so egui keeps
the one the last move gave it.

The window that gets subclassed is the swapchain's output window, not a guess from
enumerating the process's windows: a process can own a splash, a helper or an
off-screen window, and hooking the wrong one installs successfully while
intercepting nothing.

### Mouse to egui

Recorded messages go into a bounded queue that the frame drains, because nothing
drains it while the overlay is not painting — a minimised game would otherwise
queue mouse moves until it ran out of memory. Consecutive moves collapse into the
latest one: egui needs where the pointer *is*, and a fast mouse can outpace the
frame rate several times over.

Positions are client pixels and nothing in the queue scales them. The window's
client area and the swapchain's backbuffer are not always the same size
(resolution scaling), so the conversion happens in the frame, which is the only
place that knows both.

One flag travels back the other way: whether the overlay is claiming the pointer.
It is set by a frame that found the pointer over an interactive panel, which means
the decision is one frame behind by construction — harmless, because the move that
establishes the hover always precedes the click.

Keyboard is never fed to egui. Hotkeys are polled, not typed.

## Theme

Design tokens live in one place, authored in OKLCH and converted once to sRGB,
with the OKLCH original recorded beside each value so the relationships stay
legible: the semantic accents share lightness and chroma and differ only in hue;
the five stat hues likewise. Re-derive rather than hand-nudge a hex value, or the
set drifts apart.

Two rules the theme enforces:

1. **Stat hues are identity, never meaning.** They appear only as the 3 px bar at
   the left of a row — never as text, never as a fill. Colouring a number by stat
   *and* by meaning at once is how a HUD stops being readable.
2. **No panel uses a light surface.** Panels are translucent over a very bright
   game, which only works while the surface stays dark. A plain D3D11 pass has no
   blur, so alpha does the work alone.

There are exactly three semantic accents (fresh/good, deadline, and
failure/trap), plus a dimmed variant for a value that was never read. The rest of
the palette is surfaces, text roles and the stat identity bars.

Type is addressed by role, never by size or family: panel title, section label,
row label, value, lead number, denominator/unit, badge, and empty-state prose.
Retuning the ramp — or swapping in the intended faces — happens in one place
because every call site names a role. Numbers use the mono family so columns line
up and digits do not reflow as they tick.

Widths: exactly two panel widths, one gap between stacked panels, and one
screen-edge safe margin.

Glyph coverage is a real constraint. egui's bundled fonts do not cover Dingbats
(`U+2700…`) or Arrows (`U+2190…`), so a check mark, a cross or an arrow renders as
a tofu box. Safe ranges confirmed on screen: Latin-1 (`·`, `×`), General
Punctuation (`—`, `›`), Geometric Shapes (`●`, `○`), Misc Symbols (`☆`, `♪`).
Anything else wants checking before it ships, or spelling as a word.

## Notifications

An in-game toast is the right surface while the game is in front. When it is not,
the toast paints into a window nobody can see, so the taskbar button is flashed
instead — and only when the game is not already focused, since flashing the window
someone is looking at just makes the title bar blink at them.
