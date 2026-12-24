# Tau Omega UI Component & Icon Library (`@ui`)

All UI views, sheets, dialogs, and subcomponents must reuse the global `@ui` primitive library (`ui/src/lib/ui/`) and the unified Phosphor icon registry (`ui/src/lib/icons/phosphor.ts`) instead of creating ad-hoc buttons, modals, tab bars, status pills, empty states, or inline SVGs.

## Imports

Import primitives from the `@ui` alias (configured in `ui/tsconfig.json` and `ui/vite.config.ts`):

```ts
import {
  Badge,
  Button,
  EmptyState,
  Icon,
  Input,
  Modal,
  OverflowMenu,
  Select,
  Tabs,
  ToggleSwitch,
  ViewToggle,
} from '@ui';
```

## Primitives Reference

| Component | Purpose & Variants | Key Props |
| --- | --- | --- |
| `Button` | Action buttons (`primary`, `secondary`, `ghost`, `danger`, `danger-solid`), icon-only buttons, pill toggles | `variant`, `size` (`xs` \| `sm` \| `md`), `iconOnly`, `pill`, `active`, `disabled`, `autofocus`, `type`, `title`, `ariaLabel`, `ariaPressed`, `ariaExpanded`, `ariaHaspopup`, `ariaControls`, `bind:el`, `{...$$restProps}` |
| `Badge` | Status tags & counts (emits `.chip`, plus `.capable` / `.warn` / `.bad`) | `tone` (`neutral` \| `accent` \| `warn` \| `danger` \| `info`), `size` (`sm` \| `md`), `pill`, `title`, `className` |
| `Modal` | Accessible dialog/alertdialog with backdrop, `use:modal` focus trap, Escape handling, close action, optional flush layout | `title`, `eyebrow`, `titleId`, `ariaLabel`, `ariaDescribedby`, `role` (`dialog` \| `alertdialog`), `size` (`sm` \| `md` \| `lg` \| `xl` \| `2xl`), `busy`, `closeLabel`, `closeAriaLabel`, `autofocusClose`, `showClose`, `hideHeader`, `flush`, `className`, `on:close`, slots: `header`, default, `footer` |
| `Tabs` | WAI-ARIA tablist with keyboard navigation, optional counters/badges/dots | `items` (`id`, `label`, `count?`, `badge?`, `dot?`, `disabled?`, `title?`, `testId?`), `value`, `ariaLabel`, `idPrefix`, `variant` (`underline` \| `pill`), `className`, `on:change` |
| `EmptyState` | Standardized empty/unconfigured/clean state panel (emits `.empty`) | `icon`, `title`, `description`, `compact`, `dashed`, `className`, slots: `media`, default, `actions` |
| `Icon` | Renders registered SVGs from `ICONS` via `ui/src/lib/icons/phosphor.ts` | `name` (`IconName \| string`), `size` (default `18`), `label`, `className` |
| `Input` | Standardized single-line `text` / `search` / `url` / `number` input | `value`, `type`, `size` (`xs` \| `sm` \| `md`), `placeholder`, `disabled`, `id`, `name`, `ariaLabel`, `title`, `className`, `bind:el`, `{...$$restProps}` |
| `Select` | Standardized dropdown (`appearance: none` + Phosphor caret) aligned to `--ctrl-h-*` | `value`, `size` (`xs` \| `sm` \| `md`), `disabled`, `id`, `name`, `ariaLabel`, `title`, `fullWidth`, `className`, `bind:el`, `{...$$restProps}` |
| `ViewToggle` | Canonical icon-only List / Grid view mode switcher | `value` (`'list' \| 'grid'`), `ariaLabel`, `on:change` |
| `OverflowMenu` | Three-dot (`dots-three`) popover menu for secondary/advanced options | `items` (`OverflowMenuItem[]`), `label`, `on:select` |
| `ToggleSwitch` | Accessible switch control (`role="switch"`) | `checked`, `disabled`, `label`, `ariaLabel`, `on:change` |

## Icon Library (`ui/src/lib/icons/phosphor.ts`)

All standard UI icons live in `ICONS` inside `ui/src/lib/icons/phosphor.ts` (rendered at runtime through `<Icon name="..." />`):

- **Domain & media:** `handheld`, `tv-retro`, `joystick`, `computer`, `cassette`, `disc`, `floppy-disk`, `sd-card`, `package`, `game-controller`, `music-note`, `speaker-high`, `wave-sine`, `sliders`, `palette`, `image`, `device-tablet`, `film-strip`, `hard-drives`
- **Controls, navigation & status:** `x`, `check`, `dots-three`, `list-bullets`, `squares-four`, `list`, `caret-down`, `caret-right`, `caret-left`, `arrow-left`, `arrow-right`, `arrow-clockwise`, `prohibit`, `plus`, `trash`, `magnifying-glass`, `warning`, `info`, `gear`, `download-simple`

To add a new icon:
1. Add its SVG inner markup to `ICONS` in `ui/src/lib/icons/phosphor.ts` (Phosphor `0 0 256 256` coordinate space, `currentColor` fills/strokes).
2. Render it via `<Icon name="..." size={...} />` from `@ui`. Never paste raw `<svg>` markup inside feature views.

## Words

One word per thing, in everything the user reads. Technical facts go under a closed "Technical details".

| Say | Not |
|---|---|
| library | vault, index |
| Trash | quarantine, safe trash |
| details, covers | metadata, enrichment, provider artwork |
| fingerprint | hash, headerless hash |
| system | platform ID, slug |
| waiting to be sent, send later | offline intent, queue, reconcile |
| your card | bound card, target card, staging folder |
| this computer's password store | Keychain, SQLite |
| one version per game | 1G1R |
| patched when sent | virtual patch-on-sync recipe |
| checked | hash verified, readback |
| software on the card | stack, loader |

## Design Tokens

Use CSS custom properties defined in `ui/src/styles.css`:
- **Palette tokens:** `--bg-app`, `--bg-surface`, `--bg-card`, `--bg-subtle`, `--bg-input`, `--bg-hover`, `--bg-backdrop`, `--text`, `--text-secondary`, `--text-muted`, `--border`, `--border-strong`, `--border-subtle`, `--accent`, `--accent-solid`, `--accent-on-solid`, `--accent-soft-bg`, `--warn-bg`, `--warn-text`, `--danger-bg`, `--danger-text`, `--shadow` — never hardcode theme hex colors in feature styles.
- **Control sizing scale:** `--ctrl-h-xs` (`28px`), `--ctrl-h-sm` (`32px`, standard toolbars & forms), `--ctrl-h-md` (`36px`), `--ctrl-radius` (`8px`), and `--ctrl-font-xs/sm/md`. Shared across `@ui` `Button`, `Input`, `Select`, `ViewToggle`, and baseline `<input>` / `<select>` rules so sibling controls align horizontally.

## Verification

Run the automated component-reuse check alongside type-checking and Vite build:

```bash
node ui/scripts/ui-audit.cjs
cd ui && npm run check && npm run build
```
