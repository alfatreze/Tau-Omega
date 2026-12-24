<script lang="ts">
  // Which files of a game a profile entry sends.
  import { Select } from '@ui';
  import type { ProfileVersions } from './generated';

  export let value: ProfileVersions = 'best';
  export let label = 'Versions';
  export let disabled = false;
  export let onChange: (next: ProfileVersions) => void = () => {};
</script>

<Select
  {value}
  {disabled}
  ariaLabel={label}
  on:change={(e) => {
    value = e.currentTarget.value as ProfileVersions;
    onChange(value);
  }}
>
  <option value="best">Best version</option>
  <option value="one_per_game">One version, no demos</option>
  <option value="all">All versions</option>
</Select>
