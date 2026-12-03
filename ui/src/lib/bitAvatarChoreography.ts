// Typed choreography registry shared across BitAvatar3D, BitDrawer, BitSettings, and App.

export type BitAvatarState = 'idle' | 'listening' | 'thinking' | 'yes' | 'no';

export type BitAvatarActivity =
  | 'none'
  | 'searching'
  | 'installing_core'
  | 'syncing_card'
  | 'scanning'
  | 'patching'
  | 'enriching'
  | 'quarantine';

export interface ChoreographyDef<T extends string> {
  id: T;
  label: string;
  summary: string;
}

export const BIT_STATE_DEFS: ChoreographyDef<BitAvatarState>[] = [
  {
    id: 'idle',
    label: 'Idle',
    summary: 'Calm orbital tumble, gentle hover float, electric cyan grid bevels, and warm amber core.',
  },
  {
    id: 'listening',
    label: 'Listening',
    summary: 'Attentive forward tilt, tightened spikes, and a soft cyan halo while you type or focus Bit.',
  },
  {
    id: 'thinking',
    label: 'Thinking',
    summary: '2.8x gyroscopic counter-spin, crystal breathing, and spinning telemetry arcs during inference.',
  },
  {
    id: 'yes',
    label: 'Yes',
    summary: 'Classic Tron Bit "YES!" burst — spikes compress into a radiant golden-amber octahedron flash.',
  },
  {
    id: 'no',
    label: 'No',
    summary: 'Classic Tron Bit "NO!" flare — sharp crimson-orange outward spikes with rapid twin horizontal shakes.',
  },
];

export const BIT_ACTIVITY_DEFS: ChoreographyDef<BitAvatarActivity>[] = [
  {
    id: 'none',
    label: 'None',
    summary: 'No specialized background task running — expresses base state only.',
  },
  {
    id: 'searching',
    label: 'Searching',
    summary: 'Horizontal cyan radar sweep scanning across facets with curious left-right yaw sweeps.',
  },
  {
    id: 'installing_core',
    label: 'Installing Core',
    summary: 'Stepped 90-degree precision indexing with rhythmic spike lock-ins and an emerald-mint assembly ring.',
  },
  {
    id: 'syncing_card',
    label: 'Syncing Card',
    summary: 'Tilted transfer spin with cyan and amber energy motes streaming outward toward the card.',
  },
  {
    id: 'scanning',
    label: 'Scanning Vault',
    summary: 'Expanding concentric azure-cyan sonar rings radiating outward while indexing ROM folders.',
  },
  {
    id: 'patching',
    label: 'Patching',
    summary: 'Harmonic phase-shift between shell and core accented with an electric violet-cyan shimmer.',
  },
  {
    id: 'enriching',
    label: 'Enriching Art',
    summary: 'Floating waltz with four glowing starlight motes orbiting in inclined 3D paths.',
  },
  {
    id: 'quarantine',
    label: 'Quarantine',
    summary: 'Weighted steady rotation framed inside an amber containment ring for Safe Trash operations.',
  },
];

export function activityLabel(activity: BitAvatarActivity): string {
  return BIT_ACTIVITY_DEFS.find((d) => d.id === activity)?.label ?? 'Active';
}
