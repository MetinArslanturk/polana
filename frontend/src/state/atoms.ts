import { atom } from "jotai";
import { atomWithStorage } from "jotai/utils";
import type { ConnectedWallet } from "../lib/wallet";

// Core app state (CLAUDE.md §7). Money values are integer base units (lamports) —
// never floats.

/** The live connected wallet handle (signs messages); null when disconnected. */
export const connectedWalletAtom = atom<ConnectedWallet | null>(null);

/** Connected wallet pubkey (base58) mirror, for display. Persisted so the
 * logged-in UI survives reloads; the live handle is re-established silently. */
export const walletAtom = atomWithStorage<string | null>("polana.wallet", null);

/** Backend JWT session token (persisted so login survives reloads until expiry). */
export const sessionAtom = atomWithStorage<string | null>("polana.session", null);

/** Deposited-but-unstaked balance in lamports. */
export const balanceAtom = atom<bigint>(0n);
