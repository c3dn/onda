# Design

Rules for the interface. The values live in `src/styles/app.css`, the shared controls in `src/components/ui.tsx`.

## Principles

1. **It should look like part of the operating system.** System font, neutral greys, standard controls. Nothing in the window competes with the user's own text.
2. **Colour reports a state.** Red means recording or failed, green means done, amber means something needs attention. Buttons, links and selections are black, white or grey. The orange `--brand` appears only in the logo.
3. **Text before boxes.** Lists are plain rows on the canvas. Only settings and forms sit in a `.panel`. Panels are never nested.
4. **Say it in one short sentence.** No slogans, no all-caps labels, no jargon. Technical details such as latency or model names are shown where somebody would look for them, not on the main pages.

## Colour

| Token | Dark | Light | Use |
| :-- | :-- | :-- | :-- |
| `--bg-canvas` | `#1c1c1e` | `#f7f7f8` | Content area |
| `--bg-rail` | `#161618` | `#eeeef0` | Sidebar |
| `--bg-surface` | `#242427` | `#ffffff` | Panels, dialogs |
| `--bg-raised` | `#323237` | `#e6e6e9` | Buttons, keys, selected navigation item |
| `--ink-primary` | `#f3f3f4` | `#1b1b1d` | Text |
| `--ink-secondary` | `#b3b3ba` | `#55555c` | Descriptions |
| `--ink-tertiary` | `#8e8e97` | `#6c6c74` | Times, sizes, placeholders |
| `--signal-live` | `#ff6259` | `#d2362c` | Recording, errors, confirming a deletion |
| `--signal-ok` | `#4cc38a` | `#1a7f4e` | Done |
| `--signal-warn` | `#e8b04a` | `#8f5b00` | Needs attention |

Never write a colour into a component. Add a token instead.

## Type

Segoe UI Variable on Windows, San Francisco on macOS. No web fonts, so the app makes no request for them.

- Page title `.page-title`: 26 px, semibold
- Section title `.section-title`: 14 px, semibold
- Interface text: 14 px, descriptions 13 px
- Dictated text and summaries `.reading`: 14.5 px, at most 68 characters wide
- Numbers that change or line up: `.numbers` (tabular figures)

## Shape and motion

- Corners: 8 px for controls, 12 px for panels. Only the dictation bar is a full capsule.
- Shadows only on things that float: the dictation bar and dialogs.
- Transitions take 100 to 160 ms and explain a change. Nothing moves for decoration. `prefers-reduced-motion` turns them off.
- Icons come from `lucide-react` with a stroke width of 1.75.

## Dictation bar

The bar lives in its own transparent 440 × 104 window (`tauri.conf.json`, `pill.rs`). It never takes the focus, and clicks next to it go to the window underneath.

| State | Look |
| :-- | :-- |
| Resting | 44 × 8 strip, red while a meeting is being recorded |
| Pointer over it | Opens and shows the shortcut |
| Listening | Waveform; hands-free adds a cancel and a stop button |
| Working | Calm travelling wave |
| Done | Green check mark |
| Message | One sentence, at most one action, and a close button |

Preview every state without the app: `npm run dev`, then `pill.html?demo=handsfree&theme=light&backdrop=light`. The names are in `readDemo` in `PillApp.tsx`.

## Constraints

- `WindowTitlebar.tsx` stays as it is. macOS keeps its native traffic lights in the top left with 76 px of space and has no buttons in the top right.
- Every control has a visible focus outline and an accessible name. Text reaches a contrast of at least 4.5:1.
