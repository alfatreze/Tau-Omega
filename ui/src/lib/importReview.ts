// What the import review shows: files gathered by group, then by folder and type, so one answer covers many.
import type { Found, Group, Why } from './generated';

export const GROUPS: { id: Group; title: string; note: string }[] = [
  { id: 'certain', title: 'Certain', note: 'You chose these before, or the file itself proves what it is.' },
  { id: 'likely', title: 'Likely', note: 'The folder or the file type points to one system.' },
  { id: 'needs_you', title: 'Needs you', note: 'Choose a system for the ones you want.' },
  { id: 'disc', title: 'Disc sets', note: 'Disc files stay together. For now they can only be left in place.' },
  { id: 'system_file', title: 'BIOS and boot files', note: 'Not games. Tick any you want kept with your library.' },
  { id: 'already_have', title: 'Already in your library', note: 'Same contents. Nothing to do.' },
  { id: 'other', title: 'Other files', note: 'Not recognised as games. Choose a system to bring any in anyway.' },
];

const REASONS: Record<Why, string> = {
  chosen: 'your earlier choice',
  database: 'found in a game database',
  contents: 'the file says so',
  folder: 'folder and type agree',
  ending: 'file type',
  zip_contents: 'what the ZIP holds',
  no_system: 'could be several systems, or none',
  disagrees: 'the folder or name and the contents disagree',
  duplicate: 'same contents',
  system_file: 'BIOS or boot file',
  disc_set: 'part of a disc set',
  companion: 'goes with its game',
  document: 'document, picture, save or playlist',
  audio: 'audio',
  unused: 'no system or core uses this type',
  zip_no_game: 'ZIP with no game inside',
};

export const reason = (why: Why) => REASONS[why];
export const baseName = (path: string) => path.split('/').pop() ?? path;
export const folderOf = (rel: string) => rel.split('/').slice(0, -1).join('/');

export interface Cluster { key: string; folder: string; type: string; why: Why; files: Found[] }

export function clusters(found: Found[], group: Group): Cluster[] {
  const map = new Map<string, Cluster>();
  for (const f of found) {
    // A file that goes with a game is shown with it, not on its own.
    if (f.group !== group || (f.why === 'companion' && f.with !== null)) continue;
    const name = baseName(f.rel);
    const type = name.includes('.') ? `.${name.split('.').pop()!.toLowerCase()}` : 'no extension';
    const folder = folderOf(f.rel);
    const key = `${group}|${folder}|${type}|${f.why}`;
    const cluster = map.get(key) ?? { key, folder, type, why: f.why, files: [] };
    cluster.files.push(f);
    map.set(key, cluster);
  }
  return [...map.values()].sort((a, b) => a.folder.localeCompare(b.folder) || a.type.localeCompare(b.type));
}
