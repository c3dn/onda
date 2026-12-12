# Onda — Obsidian Minimal Design System

## Visual Direction
**Obsidian Minimal** is a dark-first, editorial voice workspace inspired by analog studio hardware and quiet typographic tools. Surfaces stay flat and disciplined, hierarchy is carried by typography and spacing rather than nested boxes, and color is reserved strictly for live acoustic or AI signals.

## Color Tokens (Obsidian Dark — Primary)
| Role | Token | Value | Usage |
| :--- | :--- | :--- | :--- |
| Canvas | `--bg-canvas` | `#0A0A0C` | App shell, left rail, default stream backdrop |
| Surface | `--bg-surface` | `#121215` | Gently lifted active/newest transcript row, popover controls |
| Raised | `--bg-raised` | `#1A1A1F` | Secondary pill controls, active segmented tabs, hover states |
| Recessed Well | `--bg-well` | `#070709` | Inputs, dictation sandbox well, waveform troughs, segmented track |
| Primary Ink | `--ink-primary` | `#F5F4F0` | Warm bone headings, dictation prose, primary control labels |
| Secondary Ink | `--ink-secondary` | `#AAA8A2` | Supporting copy, metadata, inactive nav items (≥7.5:1 AA) |
| Tertiary Ink | `--ink-tertiary` | `#7D7B76` | Timestamps, placeholders, quiet hints (≥4.7:1 AA) |
| Primary CTA | `--cta-bg` / `--cta-ink` | `#F5F4F0` / `#0A0A0C` | Single bone-white monochrome pill action per view |
| Analog Amber | `--accent` | `#E8A458` | AI cleanup pills, focus rings, active processing signal, caret |
| Live Vermilion | `--signal-live` | `#F06458` | Active recording indicator, live waveform, destructive/error state |
| Studio Sage | `--signal-ok` | `#5AC890` | Ready/connected engines, inserted confirmation, healthy latency |
| Hairline | `--border-hairline` | `rgba(255, 255, 255, 0.065)` | Structural row dividers and rail seam |
| Subtle Border | `--border-subtle` | `rgba(255, 255, 255, 0.11)` | Input edges, keycaps, secondary pills |

A calibrated warm-bone light theme (`[data-theme="light"]`) preserves the same semantic roles when toggled.

## Typography
Three purposeful families loaded via Google Fonts (`index.html` and `pill.html`):
1. **Instrument Serif** (`400`, `-0.02em`, `text-wrap: balance`): Editorial page titles and greetings (`34–42 px`). Never paired with eyebrows or kickers.
2. **Geist** (`400`, `500`, `600`): All UI controls, navigation, and dictation prose (`13–14.5 px`, `1.55` line-height, `65–75 ch` measure).
3. **JetBrains Mono** (`400`, `500`, `font-variant-numeric: tabular-nums`): Reserved strictly for telemetry (`290 ms`), hotkeys (`Alt + Space`), timers (`0:04`), model sizes, VRAM, and ports. Never used decoratively on headings or prose.

## Craft Floor Rules
- **No eyebrows or kickers** above headings; headings carry their own hierarchy.
- **No decorative section numbers** (`01`, `02`, `03`).
- **No nested cards inside cards**: Flatten layouts with `1 px` hairlines and generous vertical rhythm. Only one active/newest stream entry lifts onto `--bg-surface`.
- **Single elevation declaration**: Surfaces use either a `1 px` hairline border or a soft offset shadow (reserved for the floating pill), never both.
- **Iconography**: Exclusive use of `lucide-react` icons at a uniform `1.75` `strokeWidth`. No Unicode glyphs or emojis as icon stand-ins.
- **Themed browser surfaces**: Custom `::selection`, `caret-color`, `:focus-visible` amber ring, `text-underline-offset`, and quiet slim scrollbars.
- **Motion**: GPU-composited (`transform`, `opacity`) micro-transitions with exponential ease-out (`cubic-bezier(0.22, 1, 0.36, 1)`) and full `prefers-reduced-motion` support.
