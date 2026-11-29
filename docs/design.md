# The design

scx2 is an editor for one object: a black amplifier on a dark stage. The
interface is built the way that object is built — a few deliberate parts, each
one doing exactly one job, no decoration that does not change how the thing
works.

![The editor](screenshots/editor.png)

## The idea

Put the sound in the light and let everything else recede.

The amp is not a form to fill in. It is a physical thing with a front panel, a
grille and a pilot lamp, and the person using the software already knows how to
operate it. So the screen is not a dashboard. It is the amp, seen straight on,
in a dark room, with the library standing quietly at the left and the signal
chain lying at its feet like a pedalboard.

Two rules follow from that, and almost every decision in the UI is one of them:

1. **One object in the light.** On any screen there is exactly one thing the
   eye should land on. When a dialog opens, the stage dims and the dialog
   becomes that object.
2. **Nothing pretends.** No shadows on flat panels, no gradients on controls, no
   faux metal on the chrome. If a surface is cloth, it is cloth. If a part is a
   pedal enclosure with screws, the screws are where the real ones are.

## The stage

The window is black. Not dark grey: black, with the panels sitting on it as
slightly raised graphite (`#0F0F12`) separated by one-pixel hairlines
(`#1F1F24`). There is no border around the window's content, no toolbar strip,
no tab bar. The top of the window is a line of type.

- Header 78 pt: wordmark, the sound being edited, one amber action.
- Library rail 296 pt, fixed: search, then the three banks, numbered.
- The stage fills what is left, capped at 1200 pt so the amp never stretches
  into a billboard on a wide monitor.
- Status 36 pt: a lamp, one sentence, and the way out.

## Type

IBM Plex Sans and IBM Plex Mono, bundled with the app (`assets/fonts/`, SIL OFL)
so every machine renders the same object.

- Preset and voice names are set in **SemiBold** at 22 pt; they are the subject.
- Labels are 8.5–10 pt caps with 1.6–3.2 pt tracking, the way a front panel is
  silkscreened. Tracking is what makes small caps read as engineering rather
  than as a label.
- Every number that comes from the amp is mono. Values are data, not prose.
- Nothing is bold for emphasis. Emphasis is size, position, or the accent.

## Colour

A small palette, and a rule for each.

| Token | Value | Use |
| --- | --- | --- |
| Stage | `#030304` | the room |
| Rail | `#070709` | the library, a shade above the stage |
| Raised | `#0F0F12` | objects on the stage: menus, dialogs, the selected row |
| Hairline | `#1F1F24` / `#151519` | one-pixel rules |
| Text | `#F6F3EC` / `#A4A098` / `#6A665F` | primary, secondary, tertiary |
| Amber | `#FFB347` | the one action, the lamp, a live value |
| Red | `#FF6B5E` | errors only, never decoration |

Amber is the pilot lamp of a Fender amp, and it is used the way a lamp is used:
to show that something is on. If a second thing on screen is amber, one of them
is wrong.

The amp's eras are allowed to bring colour back — the silver or oxblood cloth,
the engraved plate, the lamp itself — because those are physical parts of the
object. The cabinet stays black in every era. One amplifier, many voices.

## The parts

**Header.** `SCX2` in tracked caps, a hairline, then the preset name and what
the amp is doing with it. On the right: `UNDO` / `REDO` as small tracked words,
a `···` menu for everything secondary, and the single amber button that writes
to the amp. The header never changes height and never gains controls as
features are added; features go into the menu.

**Library rail.** Search at the top with a hairline that turns amber when
focused (`Ctrl+F`, `Esc` to clear). Sections state their name, their count, and
the one action that belongs to them (`IMPORT`, `SAVE VOICE`, `SAVE FX`).
Rows are a number, a name, and the chain in one muted line. The selected row is
marked by a 2 pt amber rule at its left edge and a raised fill — no checkbox, no
pill, no arrow.

**Amp stage.** A flat panel carrying the real controls, then the cabinet below
it. Dials are drawn, not photographed: a track arc, a tick ring, a pointer, and
the value in mono under the label. The pilot is a ring, not a jewel — it glows
when the amp is connected. The grille carries one speaker, felt rather than
seen, the `SUPER CHAMP X2` silkscreen, and one engraved plate naming the voice:
the plate is also the control that changes it.

**Signal chain.** Four equal bays, one per effect slot. Each bay says what is
in it, what the key settings are, whether it is on, and how far along the chain
it sits, with a ghost numeral set large and quiet in the corner. The bay is an
index, not a control surface; the detailed pedal art belongs to the focused
editor that opens when you click a slot.

**Disclosures.** `EFFECT PARAMETERS` and `PARAMETERS` are hairlines with a
rotated caret and a one-line description of exactly what is inside. Raw bytes
are one click away, never on the stage.

**Dialogs.** One window, centred, on a dimmed stage. It states the consequence
in the first line (`Writes the live buffer into a stored slot.`), shows the
name and the slot as data, and puts the only amber button at the bottom right,
next to `Cancel`.

## Behaviour

- Editing the live buffer is the sound. There is no save for it; the knobs are
  the save. Writing to a slot is an explicit, checked operation.
- The primary action is a verb with an object: **Save to Amp**. Everything
  else is in the `···` menu, in the order a person needs it: preset, then
  workspace, then revert.
- Destructive operations say what they replace, before they replace it.
- Shortcuts: `Ctrl+Shift+S` save to amp, `Ctrl+S` save to file,
  `Ctrl+O` open, `Ctrl+Z` / `Ctrl+Shift+Z` undo and redo, `Ctrl+F` search.
- The amp's own knobs move the screen. If the hardware changes, the software
  follows, never the other way round.

## Verification

The design is checked the way it is used: a screenshot of the whole window with
the amp attached, and one of each modal state. The current captures are
`docs/screenshots/editor.png` (the stage), `chain.png` (the four bays) and
`save-to-amp.png` (a dialog over the dimmed stage).
