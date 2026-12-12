# Onda Studio v2 — Design System & Component Blueprint

## Visual Direction
**Onda Studio v2** elevates Onda from a flat dark app into a **tactile desktop audio instrument** — Braun Atelier clarity meets Teenage Engineering field hardware meets Linear operational precision.

- **Dark Mode (Default — Studio Obsidian)**: Deep, imperceptibly warm anodized carbon (`#0A0A0C`) paired with warm archival bone ink (`#F5F3EC`), overhead micro-specular top-edge catches (`--bevel-top`), recessed matte instrument wells (`#070709` + `--well-inset`), and restrained warm studio-tungsten amber (`#E9A24E`).
- **Light Mode (Warm Archival Paper)**: Warm paper stock (`#F4F2EC`), travertine rail (`#ECE9E0`), milled porcelain panels (`#FCFBF8`), crisp recessed wells (`#E8E5DC`), carbon ink (`#161513`), and burnished amber (`#9A530A`) — every tier calibrated for WCAG AA/AAA legibility.
- **Five Signature Hardware Details**:
  1. **Sculpted Hardware Keycaps** (`.onda-kbd`, `.onda-kbd-accent`): Top light catch + bottom tactile ledge (`--kbd-shadow`) on `4 px` corners for every shortcut (`Alt + Space`, `Rechts-Strg`, `Strg + Shift + Space`).
  2. **Recessed Acoustic Instrument Wells** (`.onda-well`, `.onda-well-sm`, `.onda-meter-well`, `.onda-diff-well`, `.onda-engine-deck`): Deeply inset cavities (`--bg-well` + `--well-inset`) that receive voice input, live waveforms, raw transcript diffs, credentials, and hardware readouts.
  3. **Calibrated Architectural Tally LEDs** (`.onda-led`, `.onda-led-live`, `.onda-led-ok`, `.onda-led-accent`, `.onda-led-idle`): Sharp `6×6 px` (`2 px` radius — never circles) signal lamps seated in tight `2 px` soft housings (never blurry neon halos).
  4. **Studio Control Console & Telemetry Strips** (`.onda-console`, `.onda-telemetry-strip`): Top-lit hairline-divided instrument bars for Flow Stream dictation controls and Engine Rack status readouts.
  5. **Milled Floating Recording HUD** (`.onda-hud`, `270×40 px`, `10 px` radius): Precision floating capture bar with recessed waveform cavity (`.onda-hud-meter`), single-declaration semantic ring shadow, live tally lamp, and tabular elapsed clock.

---

## Color Tokens

All tokens live in `src/styles/app.css` (imported by `src/main.tsx` and `src/pill.tsx`). Every legacy token name is preserved backwards-compatibly.

### Studio Obsidian (Dark — `:root, [data-theme="dark"]`)
| Role | Token | Value | Usage |
| :--- | :--- | :--- | :--- |
| Canvas | `--bg-canvas` | `#0A0A0C` | Main content stage, window shell |
| Studio Rail | `--bg-rail` | `#0D0D10` | Left navigation deck (+1.5% lightness step) |
| Surface | `--bg-surface` | `#121216` | Studio console, active nav item, selected transcript slip, floating HUD |
| Surface Hover | `--bg-surface-hover` | `#16161B` | Quiet row hover plane |
| Raised | `--bg-raised` | `#1A1A20` | Secondary buttons, active segmented thumb, keycaps, tags (`hover: #23232B`) |
| Recessed Well | `--bg-well` | `#070709` | Inputs, waveform cavities, diff trays, switch/segmented tracks, Engine Deck |
| Primary Ink | `--ink-primary` | `#F5F3EC` | Warm bone headings, prose, primary values (≥16.8:1) |
| Secondary Ink | `--ink-secondary` | `#ABA89F` | Supporting copy, inactive nav labels (≥7.8:1 AA/AAA) |
| Tertiary Ink | `--ink-tertiary` | `#8D8A82` | Timestamps, units, placeholders, hints (≥5.4:1 AA across all dark tiers) |
| Quaternary Ink | `--ink-quaternary` | `#6B6862` | Decorative dots/dividers and disabled icons only (never body text) |
| Primary CTA | `--cta-bg` / `--cta-ink` | `#F5F3EC` / `#0A0A0C` | Single bone-white monochrome primary action per view (`hover: #FFFFFF`) |
| Tungsten Amber | `--accent` | `#E9A24E` | Focus rings, active switches, command mode, AI cleanup tag, caret (`soft 12%`, `ring 36%`) |
| Coral Live | `--signal-live` | `#F16357` | Active recording LED, live waveform, destructive confirm (`soft 13%`, `ring 34%`) |
| Sage OK | `--signal-ok` | `#56C98E` | Ready engines, inserted confirmation, healthy latency (`soft 12%`, `ring 32%`) |
| Hairline | `--border-hairline` | `rgba(245, 243, 236, 0.068)` | Row dividers, rail seam, well edges |
| Subtle Border | `--border-subtle` | `rgba(245, 243, 236, 0.115)` | Inputs, buttons, panels, keycaps |
| Emphasis Border | `--border-emphasis` | `rgba(245, 243, 236, 0.22)` | Hover/selected perimeter borders |
| Top Bevel | `--bevel-top` | `rgba(255, 253, 247, 0.075)` | Subtle `inset 0 1px 0` overhead studio light catch |
| Well Inset | `--well-inset` | `inset 0 1px 2px rgba(0, 0, 0, 0.56)` | Recessed cavity depth for wells, inputs, tracks |

### Warm Archival Paper (Light — `[data-theme="light"]`)
| Role | Token | Value | Contrast / Notes |
| :--- | :--- | :--- | :--- |
| Canvas / Rail | `--bg-canvas` / `--bg-rail` | `#F4F2EC` / `#ECE9E0` | Warm archival paper + soft travertine rail |
| Surface / Raised | `--bg-surface` / `--bg-raised` | `#FCFBF8` / `#FFFFFF` | Milled porcelain panels + crisp lifted control caps |
| Recessed Well | `--bg-well` | `#E8E5DC` | Clearly inset matte cavity against paper & porcelain |
| Inks | `--ink-primary` / `-secondary` / `-tertiary` | `#161513` / `#514E47` / `#5C5850` | ≥5.4:1 AA even on `--bg-well` |
| Signals | `--accent` / `--signal-live` / `--signal-ok` | `#9A530A` / `#BA2F23` / `#166B41` | Burnished amber ≥5.3:1, crimson ≥5.7:1, emerald ≥6.1:1 |
| Hairlines | `--border-hairline` / `-subtle` / `-emphasis` | `rgba(22,21,19, 0.085 / 0.145 / 0.26)` | Crisp archival ink rules |

---

## Typography

Three intentional families loaded in `index.html` and `pill.html`:
1. **Newsreader** (`.font-editorial`, `opsz 6..72`, `400`, `text-wrap: balance`):
   - Hub tab `h1`: `36 px / 1.06 / -0.022em`
   - Onboarding `h1`: `42 px / 1.04 / -0.024em` (Step 0 hero `44 px`)
   - Never paired with eyebrow/kicker labels above the heading.
2. **IBM Plex Sans** (default UI + prose):
   - UI body: `14 px / 1.55 / +0.004em`, `-webkit-font-smoothing: antialiased`
   - Section `h2`: `15.5 px / 1.3 / 600 / -0.01em`
   - Dictation prose (`.prose-dictation`): `15 px / 1.62 / 68 ch / text-wrap: pretty`
   - Hierarchy via **weight + ink tier** (`600 primary` > `500 secondary` > `400 tertiary`), never size-only mush.
3. **IBM Plex Mono** (`.font-mono-num`, `font-variant-numeric: tabular-nums`, `+0.01em`):
   - Reserved strictly for telemetry (`250 ms`, `112 WPM`, `2.7×`), elapsed timers (`0:04`), hotkeys, percentages, model IDs, ports, and counts. Never used on prose headings or decorative labels.

---

## Strict Architectural Radius Scale (Zero Pills)

**`rounded-full` (`9999px` / `50%`) is strictly forbidden everywhere** — including badges, buttons, switches, status dots, and waveform bars. Every corner obeys concentric nesting (`innerRadius = outerRadius - padding`):
- **`2 px` (`--radius-xs`)**: Tally LEDs (`6×6 px`), progress/step bars (`2–3 px`), switch thumb (`14×14 px`), scrollbar thumb, waveform bar caps (`1 px`).
- **`4 px` (`--radius-sm`)**: Tags (`.onda-tag*`), hardware keycaps (`.onda-kbd*`), preset chips (`.onda-preset-chip`), switch tracks (`36×20 px`), segmented buttons inside `6 px` track (`2 px` padding), HUD recessed meter well (`.onda-hud-meter`), profile check squares (`16×16 px`).
- **`6 px` (`--radius-md`)**: Buttons (`.onda-btn*`, `.onda-icon-btn`, `.onda-row-delete`, `.onda-chip-toggle`), inputs/selects (`.onda-input`), segmented tracks (`.onda-segmented`), nav items (`.onda-nav-item`), recessed meter wells (`.onda-meter-well`), transcript diff trays (`.onda-diff-well`).
- **`8 px` (`--radius-lg`)**: Studio consoles (`.onda-console`), telemetry strips (`.onda-telemetry-strip`), mounted panels (`.onda-panel`), selected transcript slips (`.onda-entry`), onboarding profile surfaces (`.onda-profile-row`), callouts (`.onda-callout*`), Engine Deck (`.onda-engine-deck`), compact wells (`.onda-well-sm`).
- **`10 px` (`--radius-xl`)**: Primary recessed wells (`.onda-well`), floating studio HUD shell (`.onda-hud`), floating update dialog (`.onda-floating-dialog`), empty-state mic housing (`40×40 px`).

---

## Craft Floor & Non-Negotiable Constraints

- **Zero `impeccable detect` findings (`[]`)**: No `rounded-full`, no eyebrows/kickers, no decorative `01/02/03` numbers, no gradient text, no `feTurbulence` noise, no side-stripe accent bars (`border-left: 3px solid ...` on rounded boxes), no neon glow halos, no `transition: all`, no hardcoded hex colors in `.tsx`.
- **Single Elevation Declaration**: Flat/mounted panels use `1 px` hairline borders (+ inner top bevel `inset 0 1px 0 var(--bevel-top)`); floating overlays (`.onda-hud`, `.onda-floating-dialog`) combine a `1 px` semantic ring inside `box-shadow` with a soft offset shadow — never `border` + wide drop `box-shadow` together.
- **macOS Native Traffic Lights**: `WindowTitlebar.tsx` MUST remain untouched — top-left native macOS traffic lights (`76 px` clearance) and ZERO top-right window buttons on macOS.
- **Iconography**: Exclusive `lucide-react` at uniform `1.75` `strokeWidth` (check icons inside tiny boxes may use `2`–`2.25`). No emojis or Unicode glyph stand-ins.
- **Motion & Hover Restraint**:
  - Frequent hovers (nav items, stream rows, presets): fast `80–110 ms` `var(--ease-out)`.
  - Tactile press: `active:scale-[0.97]` (`100 ms`) on buttons/chips/icons; `scale(0.985)` on wide nav rows.
  - Stateful transitions (switches, HUD states, dialogs): `160–200 ms` `cubic-bezier(0.23, 1, 0.32, 1)`. Never animate from `scale(0)`. Always honor `prefers-reduced-motion: reduce`.

---

## Reusable CSS Primitives (`src/styles/app.css`)

| Category | Classes |
| :--- | :--- |
| **Buttons** | `.onda-btn`, `.onda-btn-primary`, `.onda-btn-secondary`, `.onda-btn-ghost`, `.onda-btn-danger`, `.onda-btn-record` (`data-recording="true"`), `.onda-btn-sm`, `.onda-btn-xs`, `.onda-icon-btn`, `.onda-chip-toggle`, `.onda-row-delete` |
| **Navigation & Rail** | `.onda-rail`, `.onda-nav-item` (`data-active="true"`), `.onda-engine-deck` |
| **Controls** | `.onda-segmented`, `.onda-segmented-btn` (`data-active` / `aria-pressed`), `.onda-switch`, `.onda-switch-thumb`, `.onda-input`, `.onda-preset-chip` (`data-active`) |
| **Studio Surfaces** | `.onda-console`, `.onda-telemetry-strip`, `.onda-telemetry-cell`, `.onda-panel`, `.onda-well`, `.onda-well-sm`, `.onda-meter-well`, `.onda-entry` (`data-selected`), `.onda-diff-well`, `.onda-profile-row` (`data-selected`), `.onda-callout`, `.onda-callout-accent`, `.onda-callout-ok`, `.onda-callout-live` |
| **Indicators & Copy** | `.onda-led`, `.onda-led-ok`, `.onda-led-accent`, `.onda-led-live`, `.onda-led-idle`, `.onda-tag`, `.onda-tag-accent`, `.onda-tag-ok`, `.onda-tag-live`, `.onda-tag-sans`, `.onda-kbd`, `.onda-kbd-accent`, `.onda-progress-track`, `.onda-progress-fill` (`data-done`), `.onda-step-bar` (`data-state="active"\|"done"`), `.onda-scroll-fade-y` |
| **Floating Overlays** | `.onda-hud` (`data-state="idle"\|"listening"\|"handsfree"\|"command"\|"processing"\|"done"\|"error"`), `.onda-hud-meter`, `.onda-floating-dialog` |

---

## Component & Layout Blueprints (Wave 2)

### 1. HubApp (`src/components/HubApp.tsx`) — Owner: `ui-hub`
- **Shell & Sidebar Rail**:
  - Apply `.onda-rail` to the `214 px` `<aside>` (seamless hairline vertical seam aligned with `WindowTitlebar sidebarSeam` — do NOT modify `WindowTitlebar.tsx`).
  - Use clean `.onda-nav-item` classes without redundant inline Tailwind bg/border overrides; keep `data-active={active ? "true" : "false"}`. Active icon uses `var(--accent)` or `var(--ink-primary)` for subtle studio clarity (reserve `var(--accent)` sparingly — e.g. a crisp `4×4 px` `2 px`-radius right indicator dot on active nav or primary ink icon).
  - Replace the plain bottom text block with **`.onda-engine-deck`**: top row shows `.onda-led` (`.onda-led-live live-dot-pulse` when recording, `.onda-led-ok` when healthy, `.onda-led-accent` when attention needed) + `providerShortLabel` (`12 px font-medium`), second row shows hardware/VRAM telemetry in `.font-mono-num text-[11px]` (`var(--ink-tertiary)`). Keep update notice button above it using `.onda-callout-accent` compact styling (`6 px` radius).
  - Add `.onda-scroll-fade-y` to the `<main>` scroll container so scrolled content dissolves gracefully at the edges.
- **Flow Stream (`activity` tab)**:
  - **Editorial Header**: Keep the crisp Newsreader greeting (`36 px`), paired with a quiet single-line **Studio Rhythm Telemetry** strip directly beneath or inline using tabular figures (`words`, `WPM`, `× schneller`, `Ø ms` — values in `font-semibold text-[var(--ink-primary)]`, units in `text-[var(--ink-tertiary)]`).
  - **Studio Live-Dictation Control Console (`.onda-console`)**: Mount the quick controls (Cleanup segmented control, Language `<select>`, Flüstern `.onda-chip-toggle`, and primary Live Dictation button `.onda-btn .onda-btn-record .onda-btn-sm` with `data-recording={isRecording ? "true" : "false"}`) inside one cohesive `.onda-console` bar (`px-3 py-2.5 flex flex-wrap items-center justify-between gap-2.5`). Left side holds the capture pipeline selectors (Cleanup `.onda-segmented` + Language + Flüstern toggle); right side anchors the single focal `.onda-btn-record` trigger.
  - **Transcript Feed**: Render each dictation as `<article className="onda-entry group px-3.5 py-3.5" data-selected={isSelected ? "true" : "false"}>`. Selected entry lifts into a mounted studio slip with top-edge highlight; its raw-vs-cleaned diff sits inside a recessed `.onda-diff-well` with tabular STT/Cleanup latency readout and ghost undo toggle. Use `.onda-tag .onda-tag-sans` for app context badges and `.onda-tag-accent .onda-tag-sans` for `Befehl`.
  - **Empty State**: Centered `40×40 px` (`10 px` radius) recessed `.onda-well` mic housing with crisp `.onda-kbd` shortcut hint.
  - **Anchored Bottom Hotkey Bar**: Crisp hairline footer with sculpted `.onda-kbd` keycaps for dictation + command mode hotkeys and quiet mode link.
- **Wörterbuch, Snippets & Stil & Apps**:
  - Keep unified `36 px` Newsreader `h1` + tabular mono count on the right.
  - Creation forms live in recessed `.onda-well p-3.5` trays with clean alignment and single bone-white `.onda-btn-primary` submit.
  - Style rule rows (`StyleRuleRow`): clean hairline rows with `.onda-segmented` tone selector, inline `.onda-btn-xs` edit actions, and recessed `.onda-input` instruction field.
- **Modelle & Engine (`models` tab)**:
  - Upgrade the 3-column engine telemetry strip into **`.onda-telemetry-strip grid-cols-1 sm:grid-cols-3`** with three `.onda-telemetry-cell` compartments (Whisper-Server, Cleanup-Engine, Streaming / VRAM), each headed by `.onda-led-*` + `12 px` secondary label, `13.5 px font-medium` status value, and `11.5 px font-mono-num` model/port/unload readout.
  - Model rows: use `.onda-tag-accent` for `Aktiv`, `.onda-tag` for `Installiert`, `.onda-btn-danger` for inline delete confirmation, and `.onda-progress-track` / `.onda-progress-fill` for active downloads.
- **Einstellungen (`settings` tab)**:
  - Use `.onda-well-sm p-4` for Groq / OpenRouter credential trays and release-notes blocks.
  - Use `.onda-tag-ok` / `.onda-tag-accent` for version & macOS accessibility status tags, `.onda-callout-live` for error states, `.onda-btn-danger` for destructive confirmation, and clean `.onda-switch` / `.onda-switch-thumb` without inline style overrides (let CSS handle checked colors cleanly!).

### 2. OnboardingWizard (`src/components/OnboardingWizard.tsx`) — Owner: `ui-onboarding`
- **Stage Canvas**: Use `background: var(--stage-ambient), var(--bg-canvas)` (no hardcoded rgba in JSX — works in both Dark and Light themes!). Keep `WindowTitlebar` untouched, using `.onda-step-bar` (`data-state={active ? "active" : done ? "done" : "pending"}`) inside its `center` slot. Add `.onda-scroll-fade-y` to the scrollable stage wrapper.
- **Step 0 — Speed-Profil & Hardware**:
  - Hardware telemetry readout badge at top: `.onda-panel` compact inline strip (`px-2.5 py-1 rounded-[6px]`) with `.onda-led .onda-led-ok` + `Cpu` icon + `gpuTelemetry` in `.font-mono-num`.
  - Keep Newsreader hero `h1` (`44 px / 1.03 / -0.024em`) — no eyebrow text above it.
  - Upgrade the 3 speed profiles into `.onda-profile-row` (`data-selected={profile === ...}`) stacked with `space-y-2.5` (each `p-4`), featuring a crisp `16×16 px` (`4 px` radius) hardware check square, `.onda-tag-accent` (`Empfohlen`) / `.onda-tag` (`Zero-Cloud`, `Ideal beim Gaming`), right-aligned tabular latency/VRAM readout (`~250 ms`, `0 MB VRAM`), and an expanded recessed `.onda-well-sm p-3.5 mt-3.5` configuration drawer when selected.
- **Step 1 — Einrichtung & Downloads**:
  - Wrap the deployment summary inside a crisp `.onda-panel p-5 space-y-5` studio deck showing active stack, target backend/models in `.font-mono-num`, `.onda-tag-ok` (`Bereit & Aktiv`) or `.onda-btn-primary`, `.onda-progress-track` / `.onda-progress-fill` download bars, and `.onda-callout-live` for any install error.
- **Step 2 — Mikrofon & Hotkey**:
  - Mount Eingabegerät + live waveform inside clean hairline sections; upgrade the live mic VU container to `.onda-meter-well h-10 px-3` so the 16-bar waveform sits inside an unmistakable recessed studio meter cavity.
  - Keep Flüstermodus `.onda-switch`, Auslösemodus `.onda-segmented`, and `HotkeyRecorder` cleanly aligned; macOS Accessibility prompt uses `.onda-callout-ok` (granted) or `.onda-panel` (action needed).
- **Step 3 — Live-Sandbox**:
  - Prominent recessed `.onda-well p-5 space-y-4` dictation tray with spoken sample prompt clearly quoted above in `var(--ink-primary)` and `.onda-kbd` hotkey cue.
  - Action rail beneath textarea: `.onda-btn .onda-btn-record` (`data-recording={isHoldingRecord ? "true" : "false"}`), inline `.onda-meter-well` live HUD preview (`h-[34px] px-3 gap-2.5`), and right-aligned tabular latency telemetry (`STT · Cleanup · Gesamt · WPM`) with sage highlight on total latency. Raw transcript diff sits in a nested `.onda-diff-well`.

### 3. Chrome & Instrument Components — Owner: `ui-chrome`
- **Floating Studio HUD (`src/components/PillApp.tsx`)**:
  - Replace inline shell styling with `.onda-hud` + `data-state={hudState}` where `hudState` resolves to `"error" | "command" | "handsfree" | "listening" | "processing" | "done" | "idle"`. (Fits `270×40 px` with full shadow clearance inside the `292×68 px` transparent Tauri window.)
  - Left status cue: `.onda-led` with `.onda-led-live live-dot-pulse` (listening), `.onda-led-accent live-dot-pulse` (command/processing), `Check` icon in `var(--signal-ok)` (done), `AlertCircle` in `var(--signal-live)` (error), or `.onda-led-idle`.
  - Center live waveform: seat `LiveWaveform` inside `.onda-hud-meter` during listening/processing so the acoustic bars glow cleanly inside a recessed dark/paper meter cavity. Keep compact `Befehl` and `Hands-Free`/`HF` `.onda-tag-accent` tags (`4 px` radius, zero pills).
  - Right zone: `1 px` hairline divider, `.font-mono-num` tabular elapsed timer (`0:04`) or done latency telemetry, and crisp `20×20 px` (`6 px` radius) cancel button.
- **Brand Mark & Live Waveform (`src/components/OndaMark.tsx`)**:
  - Upgrade `OndaMark`: theme-aware architectural chassis (`rx="7"` outer frame, subtle top specular line, `1 px` inset border, 5 precision harmonic bars with `rx="1"` crisp rectangular caps — center bone bar flanked by studio-amber bars). Keep crisp at `20 px`, `21 px`, and `28 px`.
  - Upgrade `LiveWaveform`: keep GPU-composited `scaleY`, sharp `1 px` radius bars, center-weighted harmonic envelope, and smooth color transitions (live coral / processing amber / done sage / idle muted). Support an optional `accent` prop or command-mode color (`var(--accent)` when recording a voice command!) so Command Mode waveform visually matches the amber tally LED.
- **Floating Update Dialog (`src/components/UpdatePopup.tsx`)**:
  - Replace hardcoded inline `boxShadow` / `border` with `.onda-floating-dialog`, `.onda-led .onda-led-accent`, `.onda-well-sm` for release notes, `.onda-progress-track` / `.onda-progress-fill` for download progress, and `.onda-callout-live` for errors.
- **Hotkey Recorder (`src/components/HotkeyRecorder.tsx`)**:
  - Display well uses `.onda-well-sm` recessed cavity (`h-8 px-2.5 rounded-[6px]`) showing sculpted `.onda-kbd` keycaps (switching to `.onda-kbd-accent` + amber border while recording, with a pulsing `.onda-led .onda-led-accent live-dot-pulse`).
  - Preset row uses `.onda-preset-chip` (`data-active`) instead of ad-hoc inline border/bg classes.
  - Conflict/validation errors use `.onda-callout-live` compact inline styling.
- **Do NOT edit `src/components/WindowTitlebar.tsx`**: macOS native top-left traffic lights and Windows/Linux right controls are already calibrated and must stay untouched.
