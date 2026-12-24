// Card profiles as the app holds them: the list, the connected card's profile, and how many changes wait for a review.
import { get, writable } from 'svelte/store';
import { cancelJob, newJobId } from './backend';
import { filesFor, type ProfileFiles } from './cardProfile';
import { loadLibraryNow } from './libraryGames';
import { listCoresOn } from './listCores';
import { cardProfileReview, cardProfiles, cardProfileSave, cardProfileUse, coresTree, vaultFilter1g1r } from './tau-api';
import type { CardProfile, ProfileBook, ProfileCard, ProfileEntry, ProfileReview } from './generated';

export const profileBook = writable<ProfileBook>({ profiles: [], cards: [] });
/** Changes the connected card's profile proposes. */
export const profileChanges = writable<{ label: string; count: number } | null>(null);
/** Set to have the Card page open the review. */
export const reviewAsked = writable(false);

export async function loadProfiles(card: string): Promise<ProfileBook> {
  const book = await cardProfiles(card || null);
  profileBook.set(book);
  return book;
}

export const profileOf = (book: ProfileBook, card: ProfileCard | null | undefined): CardProfile | null =>
  book.profiles.find((p) => p.id === card?.profile_id) ?? null;

export const newProfile = (name: string): CardProfile => ({ id: '', name, entries: [], never: [], created_at: 0, updated_at: 0 });

/** The library files a profile asks for. `card` is only looked at when it is connected. */
export async function wantedBy(profile: CardProfile, card: ProfileCard | null): Promise<ProfileFiles> {
  const needsOne = profile.entries.some((e) => e.versions === 'one_per_game');
  const [library, one, nodes] = await Promise.all([
    loadLibraryNow(),
    needsOne ? vaultFilter1g1r(null, null) : null,
    card?.connected && card.hardware_id === 'analogue_pocket' ? coresTree(card.path) : [],
  ]);
  const oneEach = new Set((one?.kept_items ?? []).map((i) => `${i.source_id}:${i.rel_path}`));
  return filesFor(profile, library, oneEach, listCoresOn(card?.hardware_id ?? '', nodes));
}

export async function reviewProfile(card: ProfileCard, profile: CardProfile, jobId: string): Promise<{ files: ProfileFiles; review: ProfileReview }> {
  const files = await wantedBy(profile, card);
  const review = await cardProfileReview({ card: card.path, wanted: files.wanted, recipeIds: files.recipeIds, jobId });
  return { files, review };
}

let looking = '';
/** Quietly compares the connected card with its profile, for the notice. Reads only; a new call ends the one before. */
export async function checkProfile(card: string): Promise<void> {
  if (looking) void cancelJob(looking).catch(() => {});
  const jobId = newJobId();
  looking = jobId;
  if (!card) {
    profileChanges.set(null);
    looking = '';
    return;
  }
  let found: { label: string; count: number } | null = null;
  try {
    const book = await loadProfiles(card);
    const mine = book.cards.find((c) => c.connected);
    const profile = profileOf(book, mine);
    if (mine && profile?.entries.length && looking === jobId) {
      const { review } = await reviewProfile(mine, profile, jobId);
      const count = review.changes.filter((c) => c.ticked).length;
      if (count) found = { label: mine.label, count };
    }
  } catch {
    // The review itself says what went wrong.
  }
  if (looking === jobId) {
    looking = '';
    profileChanges.set(found);
  }
}

/** Puts entries in a card's profile, or in its "never" list. A card without a profile gets one, named after it. */
export async function addToCard(card: ProfileCard, entries: ProfileEntry[], never = false): Promise<CardProfile> {
  const book = get(profileBook);
  const known = profileOf(book, card);
  const base = known ?? newProfile(card.label);
  const keys = new Set(entries.map((e) => `${e.kind} ${e.key}`));
  const without = (list: ProfileEntry[]) => list.filter((e) => !keys.has(`${e.kind} ${e.key}`));
  // What is there keeps its place and takes the new choice of versions.
  const merged = [
    ...base.entries.map((e) => entries.find((n) => n.kind === e.kind && n.key === e.key) ?? e),
    ...entries.filter((n) => !base.entries.some((e) => e.kind === n.kind && e.key === n.key)),
  ];
  const saved = await cardProfileSave({
    ...base,
    entries: never ? without(base.entries) : merged,
    never: never ? [...without(base.never), ...entries] : without(base.never),
  });
  if (!known) await cardProfileUse(card.card_id, saved.id);
  return saved;
}
