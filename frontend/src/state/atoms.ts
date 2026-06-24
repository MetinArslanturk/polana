import { atom } from "jotai";

// Core app state (CLAUDE.md §7). Kept minimal in Phase 0; wired to wallet/backend
// in later phases. Money values are integer base units (lamports) — never floats.

/** Connected wallet pubkey (base58), or null when disconnected. */
export const walletAtom = atom<string | null>(null);

/** Backend JWT session token issued after SIWS login, or null. */
export const sessionAtom = atom<string | null>(null);

/** Deposited-but-unstaked balance in lamports. */
export const balanceAtom = atom<bigint>(0n);

export type MarketSide = "YES" | "NO";
export type MarketStatus = "Open" | "Locked" | "Resolved";

export interface Market {
  id: string;
  title: string;
  status: MarketStatus;
  yesPool: bigint;
  noPool: bigint;
  winningSide: MarketSide | null;
}

/** Cached market list shown on the home page. Empty until fetched. */
export const marketsAtom = atom<Market[]>([]);
