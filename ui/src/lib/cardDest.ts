/** Where a library file goes on a card (D-035): the interface's copy of `tau-engine::layout`, tested against the same
 * cases (`testdata/plugins/destination-cases.json`). */
import ALIASES from './generated/platformAliases.json';

export type DestRequest = {
  hardwareId: string;
  /** The platform folder of a core the user chose; used as the card spells it. */
  corePlatform?: string | null;
  /** The platform the library filed the item under. */
  itemPlatform?: string | null;
  fileName: string;
  /** A folder the user typed or picked; it wins. */
  folder?: string | null;
};

const given = (p: string | null | undefined) => {
  const clean = (p ?? '').trim();
  return clean && clean !== 'common' && clean !== 'other' ? clean : '';
};

const canonical = (p: string) => {
  const lower = p.toLowerCase();
  return (ALIASES as Record<string, string>)[lower] ?? lower;
};

/** The card-relative path for the file, or '' when its system is unknown and no folder was given. */
export function libraryDest(r: DestRequest): string {
  const name = (r.fileName.split(/[/\\]/).pop() ?? '').trim();
  if (!name) return '';
  const folder = (r.folder ?? '').trim().replace(/^\/+|\/+$/g, '');
  if (folder) return `${folder}/${name}`;
  const item = given(r.itemPlatform);
  const platform = given(r.corePlatform) || (item ? canonical(item) : '');
  const hardware = r.hardwareId.trim();
  // A DSpico card is a Nintendo DS card: that is where an unfiled game goes.
  if (hardware === 'dspico') return `roms/${platform || 'nds'}/${name}`;
  if (!platform) return '';
  if (hardware === 'game_bub' || hardware === 'gamebub') return `roms/${platform}/${name}`;
  return `Assets/${platform}/common/${name}`;
}
