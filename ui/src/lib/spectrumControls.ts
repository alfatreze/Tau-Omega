// Client model, exact 40-key ZX Spectrum matrix, presets, and validation for SpectrumDeck v1.2 (CTL1).

export type BindKind = 'none' | 'zx' | 'kempston' | 'layer' | 'radial' | 'macro';
export type BindBehavior = 'hold' | 'pulse' | 'toggle';

export interface ControlBind {
  kind: BindKind;
  behavior: BindBehavior;
  code: number;
  flags: number;
}

export interface ControlScheme {
  name: string;
  bindings: ControlBind[];
}

export interface MacroStep {
  code: number;
  flags: number;
  holdMs: number;
  gapMs: number;
}

export interface RadialSlot {
  bind: ControlBind;
  label: string;
}

export interface GameControls {
  defaultScheme: number;
  schemes: ControlScheme[];
  layerBinds: ControlBind[];
  macro: MacroStep[];
  radial: RadialSlot[];
}

export const SHIFT_CAPS = 1;
export const SHIFT_SYM = 2;

export const POCKET_BUTTONS = ['Up', 'Down', 'Left', 'Right', 'A', 'B', 'X', 'Y', 'L', 'R'] as const;
export const LAYER_BUTTONS = ['A', 'B', 'X', 'Y'] as const;
export const RADIAL_DIRECTIONS = ['N', 'NE', 'E', 'SE', 'S', 'SW', 'W', 'NW'] as const;

export const BIND_KINDS: { value: BindKind; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'zx', label: 'ZX Key' },
  { value: 'kempston', label: 'Kempston' },
  { value: 'layer', label: 'Menu Layer' },
  { value: 'radial', label: 'Quick Wheel' },
  { value: 'macro', label: 'Start Macro' },
];

export const BIND_BEHAVIORS: { value: BindBehavior; label: string }[] = [
  { value: 'hold', label: 'Hold' },
  { value: 'pulse', label: 'Pulse (100ms)' },
  { value: 'toggle', label: 'Toggle' },
];

export const KEMPSTON_INPUTS: { code: number; label: string }[] = [
  { code: 3, label: 'Up' },
  { code: 2, label: 'Down' },
  { code: 1, label: 'Left' },
  { code: 0, label: 'Right' },
  { code: 4, label: 'Fire 1' },
  { code: 5, label: 'Fire 2' },
];

// Exact 40-key ZX Spectrum matrix (row * 5 + bit), matching src/companion/sd_input_router.c.
export const ZX_KEYS: { code: number; label: string }[] = [
  { code: 0, label: 'CAPS SHIFT' },
  { code: 1, label: 'Z' },
  { code: 2, label: 'X' },
  { code: 3, label: 'C' },
  { code: 4, label: 'V' },
  { code: 5, label: 'A' },
  { code: 6, label: 'S' },
  { code: 7, label: 'D' },
  { code: 8, label: 'F' },
  { code: 9, label: 'G' },
  { code: 10, label: 'Q' },
  { code: 11, label: 'W' },
  { code: 12, label: 'E' },
  { code: 13, label: 'R' },
  { code: 14, label: 'T' },
  { code: 15, label: '1' },
  { code: 16, label: '2' },
  { code: 17, label: '3' },
  { code: 18, label: '4' },
  { code: 19, label: '5' },
  { code: 20, label: '0' },
  { code: 21, label: '9' },
  { code: 22, label: '8' },
  { code: 23, label: '7' },
  { code: 24, label: '6' },
  { code: 25, label: 'P' },
  { code: 26, label: 'O' },
  { code: 27, label: 'I' },
  { code: 28, label: 'U' },
  { code: 29, label: 'Y' },
  { code: 30, label: 'ENTER' },
  { code: 31, label: 'L' },
  { code: 32, label: 'K' },
  { code: 33, label: 'J' },
  { code: 34, label: 'H' },
  { code: 35, label: 'SPACE' },
  { code: 36, label: 'SYM SHIFT' },
  { code: 37, label: 'M' },
  { code: 38, label: 'N' },
  { code: 39, label: 'B' },
];

export type PresetId = 'kempston' | 'sinclair1' | 'sinclair2' | 'cursor' | 'qaop_space' | 'opqa_m';

export const PRESETS: { id: PresetId; label: string }[] = [
  { id: 'kempston', label: 'Kempston' },
  { id: 'sinclair1', label: 'Sinclair I' },
  { id: 'sinclair2', label: 'Sinclair II' },
  { id: 'cursor', label: 'Cursor' },
  { id: 'qaop_space', label: 'QAOP+Spc' },
  { id: 'opqa_m', label: 'OPQA+M' },
];

const none = (): ControlBind => ({ kind: 'none', behavior: 'hold', code: 0, flags: 0 });
const zx = (code: number): ControlBind => ({ kind: 'zx', behavior: 'hold', code, flags: 0 });
const kempston = (code: number): ControlBind => ({ kind: 'kempston', behavior: 'hold', code, flags: 0 });
const radial = (): ControlBind => ({ kind: 'radial', behavior: 'hold', code: 0, flags: 0 });

export const defaultLayerBinds = (): ControlBind[] => [zx(15), zx(16), zx(20), zx(30)];

export function makePresetScheme(preset: PresetId): ControlScheme {
  switch (preset) {
    case 'kempston':
      return {
        name: 'Kempston',
        bindings: [kempston(3), kempston(2), kempston(1), kempston(0), kempston(4), kempston(5), zx(20), zx(36), radial(), zx(35)],
      };
    case 'sinclair1':
      return {
        name: 'Sinclair I',
        bindings: [zx(21), zx(22), zx(24), zx(23), zx(20), zx(30), zx(15), zx(16), radial(), zx(35)],
      };
    case 'sinclair2':
      return {
        name: 'Sinclair II',
        bindings: [zx(18), zx(17), zx(15), zx(16), zx(19), zx(30), zx(24), zx(23), radial(), zx(35)],
      };
    case 'cursor':
      return {
        name: 'Cursor',
        bindings: [zx(23), zx(24), zx(19), zx(22), zx(20), zx(30), zx(15), zx(16), radial(), zx(35)],
      };
    case 'qaop_space':
      return {
        name: 'QAOP+Spc',
        bindings: [zx(10), zx(5), zx(26), zx(25), zx(35), zx(30), zx(20), zx(37), radial(), zx(35)],
      };
    case 'opqa_m':
      return {
        name: 'OPQA+M',
        bindings: [zx(10), zx(5), zx(26), zx(25), zx(37), zx(30), zx(20), zx(35), radial(), zx(35)],
      };
  }
}

export function makePresetControls(preset: PresetId): GameControls {
  return {
    defaultScheme: 0,
    schemes: [makePresetScheme(preset)],
    layerBinds: defaultLayerBinds(),
    macro: [],
    radial: [],
  };
}

export function cloneControls(ctl: GameControls): GameControls {
  return {
    defaultScheme: ctl.defaultScheme,
    schemes: ctl.schemes.map((s) => ({
      name: s.name,
      bindings: Array.from({ length: 10 }, (_, i) => ({ ...(s.bindings[i] ?? none()) })),
    })),
    layerBinds: Array.from({ length: 4 }, (_, i) => ({ ...(ctl.layerBinds[i] ?? none()) })),
    macro: ctl.macro.slice(0, 4).map((m) => ({ ...m })),
    radial: ctl.radial.slice(0, 8).map((r) => ({ label: r.label, bind: { ...r.bind } })),
  };
}

export function parseControls(json: string | null | undefined): GameControls | null {
  if (!json) return null;
  try {
    const raw = JSON.parse(json) as Partial<GameControls>;
    if (!raw || !Array.isArray(raw.schemes) || raw.schemes.length === 0) return null;
    return cloneControls({
      defaultScheme: typeof raw.defaultScheme === 'number' ? raw.defaultScheme : 0,
      schemes: raw.schemes,
      layerBinds: Array.isArray(raw.layerBinds) && raw.layerBinds.length === 4 ? raw.layerBinds : defaultLayerBinds(),
      macro: Array.isArray(raw.macro) ? raw.macro : [],
      radial: Array.isArray(raw.radial) ? raw.radial : [],
    });
  } catch {
    return null;
  }
}

export function utf8ByteLen(value: string): number {
  return new TextEncoder().encode(value).length;
}

export function validateControls(ctl: GameControls): string | null {
  if (ctl.schemes.length < 1 || ctl.schemes.length > 2) {
    return 'Define 1 or 2 control schemes.';
  }
  if (ctl.defaultScheme < 0 || ctl.defaultScheme >= ctl.schemes.length) {
    return 'Default scheme selection is out of range.';
  }
  for (let i = 0; i < ctl.schemes.length; i++) {
    const name = ctl.schemes[i].name.trim();
    if (utf8ByteLen(name) > 11) {
      return `Scheme ${i + 1} name must fit in 11 bytes (currently ${utf8ByteLen(name)}).`;
    }
  }
  for (let i = 0; i < ctl.macro.length; i++) {
    const step = ctl.macro[i];
    if (step.holdMs < 10 || step.holdMs > 2550) {
      return `Macro step ${i + 1} hold duration must be 10–2550 ms.`;
    }
    if (step.gapMs < 0 || step.gapMs > 2550) {
      return `Macro step ${i + 1} gap duration must be 0–2550 ms.`;
    }
  }
  for (let i = 0; i < ctl.radial.length; i++) {
    const label = ctl.radial[i].label.trim();
    if (utf8ByteLen(label) > 7) {
      return `Quick Wheel ${RADIAL_DIRECTIONS[i]} label must fit in 7 bytes (currently ${utf8ByteLen(label)}).`;
    }
  }
  return null;
}

export function summarizeControls(ctl: GameControls): string {
  const active = ctl.schemes[ctl.defaultScheme]?.name.trim() || 'Custom';
  const extras: string[] = [];
  if (ctl.schemes.length > 1) extras.push('+1 scheme');
  if (ctl.macro.length > 0) extras.push(`${ctl.macro.length}-step macro`);
  const activeWheel = ctl.radial.filter((r) => r.bind.kind !== 'none' || r.label.trim().length > 0).length;
  if (activeWheel > 0) extras.push(`${activeWheel} wheel`);
  return extras.length ? `${active} (${extras.join(', ')})` : active;
}

export function schemeBadge(ctl: GameControls): string {
  return ctl.schemes[ctl.defaultScheme]?.name.trim() || 'Mapped';
}
