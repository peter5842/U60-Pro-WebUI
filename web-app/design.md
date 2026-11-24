# Design — U60 Pro dashboard

A locked design system for the on-device dashboard. Every screen follows this
file; change the system here first, never per screen. Tokens live in
`src/index.css` (`:root` / `[data-theme='dark']`) and are exposed to Tailwind in
`tailwind.config.js`.

## Brief
- **Audience:** the device owner, technically fluent, usually on a phone next to the hotspot; sometimes a desktop over USB-C.
- **Use:** glance at link health (signal, carriers, throughput, battery), occasionally change radio, Wi-Fi or modem settings.
- **Tone:** a native phone app — calm, legible at arm's length, colour only where it carries status.

## Genre and theme
- Genre: **native-app grouped**. Theme: **Night**, modelled on the owner's reference (openu60's iOS app): a pure black page, raised grey cards with large radii, one system typeface, colour reserved for status, a floating capsule tab bar.
- Dark is the primary design; light is the grouped-paper variant of the same system (grey page, white cards). Both follow the OS by default (Auto / Light / Dark in System → Settings).
- Adopted 2026-11-24, replacing the Cobalt instrument-panel system (graphite readout band, mono UPPERCASE labels, 10/6/4 radii, underline tabs).

## Macrostructure (app pages)
- **Status row, large title, cards.** On a phone the top bar carries only status: a connection pill (dot + mode) and a freshness pill ("3 s ago"), plus the theme button. The group title follows as a large title that scrolls with the page. On desktop the sidebar names the app and the page renders its own title.
- **Cards, not a band.** Content sits in borderless cards on the page colour, 12 px apart. Home opens with the signal card, whose big coloured RSRP readout is the one bold element of the app; smaller stats sit in two-up tiles.
- Group pages: large title, one-line subtitle, pill tabs, then cards.
- Tables collapse to stacked rows below `sm`. Nothing scrolls sideways on a phone.

## Colour
Stored as sRGB channels for Tailwind's `<alpha-value>`.

| Token | Light | Dark | Role |
|---|---|---|---|
| `--bg` | 242 242 247 | 0 0 0 | page |
| `--surface` | 255 255 255 | 28 28 30 | cards, tab bar |
| `--surface-2` | 236 236 241 | 44 44 46 | wells, tracks, selected pill, hovers |
| `--line` | 60 60 67 | 235 235 245 | separators, used at /8–/15 |
| `--text` | 0 0 0 | 245 245 247 | ink |
| `--text-2` | 60 60 67 | 174 174 178 | secondary |
| `--text-3` | 100 100 105 | 152 152 157 | labels, meta (≥ 4.5:1 on every surface) |
| `--accent` | 0 102 214 | 10 132 255 | the one blue: links, active nav, focus ring, LTE |
| `--accent-fill` | 0 102 214 | 0 102 230 | solid primary buttons (white text ≥ 5:1) |
| `--nr` | 137 68 171 | 191 90 242 | 5G NR only |
| `--ok` / `--warn` / `--danger` | 28 122 50 / 169 90 0 / 215 0 21 | 48 209 88 / 255 214 10 / 255 69 58 | status, never decoration |
| `--danger-fill` | 215 0 21 | 215 0 21 | solid danger buttons |

Rules: blue covers < 5 % of any view. Status colours mark ratings, states and directions (download green, upload blue), never decoration. No gradients or glows. The floating tab bar is the only translucent surface (`backdrop-blur`); cards are opaque. Pure black is the dark page; pure white is the light card.

## Typography
- **One family: the system UI face** (SF Pro on Apple devices, Roboto on Android, Segoe UI on Windows) — zero bytes, native everywhere. No webfonts.
- **Large title:** 30 px bold, tracking −0.02em. **Card title:** 17 px semibold. **Readouts:** semibold with tabular figures (`tnum`), sizes `xl`–`5xl`.
- **Labels:** 13 px regular `--text-3`, sentence case (`.label`). No uppercase, no tracking.
- `font-mono` is the **readout face**: the same system font with tabular figures, used for measured values and identifiers (dBm, Mbps, IP, MAC, PCI). `font-code` is a true monospace, only for raw text a person reads character by character: the AT console and config/log dumps.
- **Scale:** `caption` 11 px · `meta` 12 px · `body` 13 px · `sm` 14 px · `base` 15–16 px · `xl`/`2xl`/`3xl`/`5xl` for titles and readouts. Nothing below 11 px.

## Shape and space
- Radii: cards 16 px (`rounded-panel`), controls 10 px (`rounded-ctl`), chips and pills fully round (`rounded-chip`).
- Cards have no border; separators inside them are 1 px `line/10`.
- Spacing: Tailwind's 4-pt scale; cards `p-4`, gaps `3`.

## Controls
- **Primary button:** solid `--accent-fill`, white text, one per view. Secondary: tinted (`accent/12` fill, accent text). Others: ghost. Danger is solid `--danger-fill` and always behind a confirm.
- **Tabs:** pill tabs — the active tab is a `surface-2` capsule with ink text; inactive tabs are `--text-2`. Semantics in § Selection.
- **Segmented:** iOS-style track (`surface-2`) with the selected option on a raised `surface` pill.
- **Chips:** fully round, tinted fill, no border, sans semibold. RAT badges (LTE / 5G SA) use the tinted chip in their colour.
- **Nav:** desktop sidebar on the card colour; phones get a floating capsule tab bar inset 12 px from the edges, whose active item sits in a `surface-2` capsule with an accent icon.
- Clickable labels never wrap (`whitespace-nowrap`).

## Motion and microinteractions
- No entrance or scroll animation. Colour transitions only (`transition-colors`), meters animate width.
- Focus ring: see § Focus. Instant, never animated.
- Toasts only for async device actions whose effect isn't visible; confirms only for irreversible or connection-dropping actions (see § Feedback and § Dialogs).
- Respect `prefers-reduced-motion`: spinners and meters stop animating.

## Focus
One treatment for every focusable element, set once in `src/index.css` (`:focus-visible`): **2 px solid `--accent`, 2 px offset, instant, no layout shift.** Fields keep their `focus:border-accent` but never `outline-none`.
- The 2 px offset is part of the rule. The gap — which shows the parent surface — is what separates the ring from a filled primary/danger button. Never use zero offset on a filled control.
- Unfilled controls inside an `overflow` container (tab strip, tab bar) use `.focus-inset` (offset −2 px) so the ring is not clipped.
- Compound controls (switch) draw the ring on the visible track, not on the larger touch hit area.

Contrast of the ring against what it touches (WCAG relative luminance of the stored sRGB channels; need ≥ 3:1):

| Ring on | Light | Dark |
|---|---|---|
| `--bg` | 4.86 | 5.76 |
| `--surface` | 5.42 | 4.66 |
| `--surface-2` | 4.61 | 3.82 |
| filled accent / danger button | via gap | via gap |

## Touch targets
Under `(pointer: coarse)` every interactive control has a hit area of **≥ 44 × 44 CSS px** (Tailwind variant `coarse:`): buttons (both sizes), tabs, segmented items, toggle chips, switches, nav items, icon-only buttons, toast/alert dismiss. Fine pointers keep the compact sizes (button 32/36 px, switch 24 × 40).
- Achieve it with real box size (`coarse:min-h-11 coarse:min-w-11`), or a wrapper button that contains the compact visual (the switch track stays 24 × 40 inside a 44 × 44 button). No invisible overlapping padding: neighbours keep their own hit areas, with a gap between them.
- Labels stay on one line; nothing may add horizontal overflow at 320 px.
- Icon-only controls always carry an `aria-label`.

## Dialogs
- One shared host (`confirm()` in `ui/feedback.tsx`) built on native `<dialog>` + `showModal()`. No per-screen modal copies. Background is inert; Tab and Shift+Tab wrap inside.
- `aria-labelledby` = title, `aria-describedby` = the body/details/consequence/recovery block.
- Initial focus is **Cancel** for `kind: 'danger' | 'connection'`, Confirm for `default`. Escape, Cancel and backdrop click resolve `false`; a click inside never dismisses; Confirm resolves `true` once.
- Layout, top to bottom: title; plain body; compact mono **details** list (operation, affected radio / profile / cell — never secrets); **consequence** (what will be interrupted, and whether that is Internet or dashboard access); **recovery** (the practical way back).
- Only one confirmation at a time. A second `confirm()` while one is open resolves `false` immediately; it never replaces the open one.
- Focus returns to the opener if it is still in the document, otherwise to `main`.
- The reviewed payload is frozen by the caller before `confirm()`; the dialog never reads live state.

## Selection
- **Tabs** (`Tabs` + `TabPanel`): named `tablist`, `aria-selected`, `aria-controls` / `aria-labelledby`, one tab stop, Left/Right wrap, Home/End, **manual activation** (arrows move focus, Enter/Space activates). Only the active panel is mounted. Use tab semantics only where a tabpanel exists, not for navigation.
- **Exclusive choice** (`Segmented`): named `radiogroup` of `role="radio"` items. By default arrows move selection and call `onChange`, like native radios, so a device-changing choice must be a **draft + Apply** (or separate action buttons with a confirm). `activation="manual"` keeps arrows as focus-only.
- **Multi-select** (`ToggleChip`): `aria-pressed` buttons. Never use fill colour as the only state — pressed adds a border and weight change, and the disabled state is a real `disabled`.
- **Switch** (`Toggle`): `role="switch"`; an accessible name is mandatory (`label` or `labelledBy`).

## Fields
- Every field has a persistent visible label tied to its control (`Field` wrapping, or `htmlFor` / `useFieldIds()` for ranges and number inputs). A placeholder or adjacent `<p>` is not a label.
- Hints and errors are linked with `aria-describedby`; errors use `text-danger`, `aria-invalid`, and are not `role="alert"` (the live-region policy below handles announcement).
- Units belong in the label or hint ("Timeout (seconds)").

## Feedback
- A persistent, mounted live-region host: a polite `role="status"` for success, an assertive `role="alert"` for errors. Both exist empty at load so additions are announced.
- **Errors persist** until dismissed (named dismiss button). Success toasts auto-dismiss after ~5 s. Identical consecutive messages collapse into one with a count, and do not re-announce.
- Toast only when the result is not otherwise visible. No success toast when the UI visibly shows it (a row disappearing after delete, a value updating).
- Reads that failed, stale data, and "accepted, verifying" states are **inline**, not toasts: `InlineStatus` (info / ok / warn / error / stale, optional retry). Do not announce the same fact through both an inline status and a toast.
- Empty values render `—` with a screen-reader label (`Unavailable`); loading uses `Skeleton` (decorative) inside a `Loading` region with an sr-only label.

## Signal ratings
- One policy, defined once in `src/data/signalQuality.ts`; classifiers, legends, Home and the Signal tables all derive from it. No thresholds in JSX.
- Boundaries are inclusive at the lower edge and identical for LTE and NR:

  | Metric | Excellent | Good | Fair | Poor |
  |---|---|---|---|---|
  | RSRP, dBm | ≥ −80 | −90 to −80 | −100 to −90 | < −100 |
  | RSRQ, dB | ≥ −10 | −15 to −10 | −20 to −15 | < −20 |
  | SINR, dB | ≥ 20 | 10 to 20 | 0 to 10 | < 0 |

- Excellent and Good use `--ok`, Fair `--warn`, Poor `--danger`. RSSI is never rated (it mixes signal, interference and noise). Unknown or unmeasured values are neutral `--text-3` with "Unavailable"; SINR 0 is a real reading.
- Every rating shows its word as well as its colour. Ratings are approximate link indicators, not throughput predictions, and the legend says so.
- Raw readings keep the firmware's value and units; a rating never alters or hides one.

## What every screen must share
The mark, the one system face, the token palette, the 16/10/round radii, borderless cards on the page colour, pill tabs, sentence-case labels, and the rule that numbers use tabular figures.
