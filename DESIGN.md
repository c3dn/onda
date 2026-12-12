# Onda — Obsidian Minimal Design System

## Visual Direction
**Obsidian Minimal** is a dark-first, editorial voice workspace inspired by analog studio hardware and quiet typographic tools. Surfaces stay flat and disciplined, hierarchy is carried by typography and spacing rather than nested boxes, geometry uses crisp architectural corners (zero full-round pill radii), and color is reserved strictly for live acoustic or AI signals.

## Color Tokens (Obsidian Dark — Primary)
| Role | Token | Value | Usage |
| :--- | :--- | :--- | :--- |
| Canvas | `--bg-canvas` | `#09090B` | App shell, left rail, default stream backdrop |
| Surface | `--bg-surface` | `#111114` | Active transcript selection surface, active nav item, floating HUD shell |
| Raised | `--bg-raised` | `#18181C` | Secondary controls, active segmented buttons, hover states (`--bg-raised-hover: #202026`) |
| Recessed Well | `--bg-well` | `#060608` | Inputs, dictation sandbox well, credential cards, segmented tracks, switch tracks |
| Primary Ink | `--ink-primary` | `#F4F3EE` | Warm bone headings, dictation prose, primary control labels |
| Secondary Ink | `--ink-secondary` | `#AAA8A1` | Supporting copy, metadata, inactive nav items (≥7.5:1 AA) |
| Tertiary Ink | `--ink-tertiary` | `#8C8982` | Timestamps, placeholders, quiet hints (≥5.1:1 AA across all four Obsidian tiers) |
| Primary CTA | `--cta-bg` / `--cta-ink` | `#F4F3EE` / `#09090B` | Single bone-white monochrome action per view (`--cta-hover: #FFFFFF`, `6 px` radius) |
| Warm Amber | `--accent` | `#E8A458` | Active tags, focus rings, checked switches, active processing signal, caret |
| Coral Live | `--signal-live` | `#F06458` | Active recording LED, live waveform, destructive/error state |
| Sage OK | `--signal-ok` | `#5AC890` | Ready/connected engines, inserted confirmation, healthy latency |
| Hairline | `--border-hairline` | `rgba(255, 255, 255, 0.065)` | Structural row dividers and rail seam |
| Subtle Border | `--border-subtle` | `rgba(255, 255, 255, 0.11)` | Input edges, keycaps, tags, secondary buttons |

A calibrated warm-bone light theme (`[data-theme="light"]`, `color-scheme: light`) preserves the same semantic roles with WCAG AA contrast overrides: Tertiary Ink `#605C54`, Accent `#94520C` (`hover #7D4409`), Live `#B83226`, and OK `#186A42`.

## Typography
Three purposeful families loaded via Google Fonts (`index.html` and `pill.html`, mapped via `@theme` and CSS custom properties):
1. **Newsreader** (`opsz 6..72`, `400`, `500`, `text-wrap: balance`): Editorial page titles and greetings — Hub tab `h1` unified at `36 px / 1.08 / -0.02em`; Onboarding `h1` unified at `42 px / 1.05 / -0.024em`. Never paired with eyebrows or kickers.
2. **IBM Plex Sans** (`400`, `500`, `600`): Studio UI default (`14 px / 1.55 / +0.005em`), dictation prose via `.prose-dictation` (`15 px / 1.60 / 68 ch / text-wrap: pretty`), section `h2` headings (`16 px / 1.30 / 600`), and wordmark (`15 px / 600 / +0.005em`).
3. **IBM Plex Mono** (`400`, `500`, `font-variant-numeric: tabular-nums`, `+0.01em`): Reserved strictly for telemetry (`290 ms`), timestamps, latency, hotkeys (`Alt + Space`), timers (`0:04`), counts, and model IDs. Never used on headings or prose mode labels.

## Architectural Radius Scale (Zero Pills)
Full-round capsule radii are banned across the entire UI. Every corner follows a strict four-step architectural scale:
- **`2 px`**: Hairline step/progress bars (`2 px` steps, `3 px` downloads), scrollbar thumb, toggle switch thumb (`14×14 px`), micro status LEDs (`6×6 px` / `8×8 px`), and harmonic waveform bar caps (`1 px`).
- **`4 px`**: Inline tags (`.onda-tag`, `.onda-tag-accent`), keycaps (`.onda-kbd`), toggle switch tracks (`36×20 px`), nested segmented buttons (concentric inside `6 px` track with `2 px` padding), and profile check squares (`16×16 px`).
- **`6 px`**: Buttons (`.onda-btn`, `.onda-btn-sm`, `.onda-icon-btn`, `.onda-row-delete`, HUD cancel `20×20 px`), inputs/selects/textareas (`.onda-input`), segmented tracks (`.onda-segmented`), sidebar navigation items (`.onda-nav-item`), hotkey presets, update banner, and inline sandbox status strip.
- **`10 px`**: Main recessed containers (`.onda-well`), floating dictation HUD shell (`268×38 px`), and empty-state microphone container (`40×40 px`).

## Craft Floor Rules
- **No eyebrows or kickers** above headings; headings carry their own hierarchy.
- **No decorative section numbers** (`01`, `02`, `03`).
- **No nested cards inside cards**: Flatten layouts with `1 px` hairlines and generous vertical rhythm.
- **Single elevation declaration**: Surfaces use either a `1 px` hairline border or a soft offset shadow (reserved for the floating HUD), never both.
- **Iconography**: Exclusive use of `lucide-react` icons at a uniform `1.75` `strokeWidth`. No Unicode glyphs, decorative star icons, or emojis as icon stand-ins.
- **Themed browser surfaces**: Explicit `color-scheme` per theme, custom `::selection`, `::placeholder`, `caret-color`, `:focus-visible` amber ring, `text-underline-offset`, styled native `<select>` options, and quiet `2 px` slim scrollbars.
- **Motion**: GPU-composited (`background-color`, `border-color`, `color`, `transform`, `opacity`) micro-transitions with exponential ease-out (`cubic-bezier(0.22, 1, 0.36, 1)`), explicit property transitions only (no catch-all transitions), and universal `prefers-reduced-motion: reduce` support.
