// Persistent Bit conversation session history stored in Host SQLite KV (`bit_ai/sessions`).

import type { BitChatResponse } from './generated';
import { hostKvGet, hostKvSet } from './tau-api';

const BIT_KV_NAMESPACE = 'bit_ai';
const BIT_KV_SESSIONS_KEY = 'sessions';
const MAX_SESSIONS = 40;

export interface BitSessionTurn {
  id: string;
  role: 'user' | 'assistant';
  text: string;
  response?: BitChatResponse;
  selectedGameKeys: string[];
  selectedMissingPlatforms: string[];
  chosenCoreByPlatform: Record<string, string>;
  expandedAlternatives: string[];
  collectionNameDraft?: string;
  actionStatus?: string;
  actionError?: string;
}

export interface BitSessionRecord {
  id: string;
  title: string;
  summary: string;
  createdAt: number;
  updatedAt: number;
  turns: BitSessionTurn[];
}

export async function loadBitSessions(): Promise<BitSessionRecord[]> {
  try {
    const raw = await hostKvGet(BIT_KV_NAMESPACE, BIT_KV_SESSIONS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (s): s is BitSessionRecord =>
          Boolean(s && typeof s.id === 'string' && typeof s.title === 'string' && Array.isArray(s.turns)),
      )
      .sort((a, b) => b.updatedAt - a.updatedAt)
      .slice(0, MAX_SESSIONS);
  } catch {
    return [];
  }
}

export async function saveBitSessions(sessions: BitSessionRecord[]): Promise<void> {
  const capped = [...sessions]
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, MAX_SESSIONS);
  await hostKvSet(BIT_KV_NAMESPACE, BIT_KV_SESSIONS_KEY, JSON.stringify(capped));
}

export function formatRelativeTime(unixMs: number): string {
  const diffSecs = Math.max(0, Math.floor((Date.now() - unixMs) / 1000));
  if (diffSecs < 60) return 'just now';
  const mins = Math.floor(diffSecs / 60);
  if (mins < 60) return `${mins}m ago`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}h ago`;
  const days = Math.floor(hrs / 24);
  if (days < 7) return `${days}d ago`;
  return new Date(unixMs).toLocaleDateString();
}
