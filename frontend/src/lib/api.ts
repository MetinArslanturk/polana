// Typed client for the Polana backend REST API (CLAUDE.md §7). The frontend
// talks to our backend, not the chain directly. Money fields are strings
// (lamports) to survive JS number precision.

const API_URL = import.meta.env.VITE_API_URL ?? "http://localhost:8080";

export type MarketStatus = "Open" | "Locked" | "Resolved";
export type Side = "YES" | "NO";

export interface Market {
  market_id: number;
  creator: string;
  title: string;
  description: string | null;
  category: string | null;
  image_url: string | null;
  status: MarketStatus;
  yes_pool: string; // lamports
  no_pool: string; // lamports
  winning_side: Side | null;
  lock_ts: number;
  resolve_ts: number | null;
  created_at: string;
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  let res: Response;
  try {
    res = await fetch(`${API_URL}${path}`, {
      ...init,
      headers: { "content-type": "application/json", ...init.headers },
    });
  } catch {
    throw new Error(`Cannot reach the backend at ${API_URL} — is it running?`);
  }
  if (!res.ok) {
    let message = `request failed (${res.status})`;
    try {
      const body = (await res.json()) as { error?: string };
      if (body.error) message = body.error;
    } catch {
      // non-JSON error body; keep the default message
    }
    throw new Error(message);
  }
  return res.json() as Promise<T>;
}

// --- Markets (read-only) ---
export const getMarkets = () => request<Market[]>("/markets");
export const getMarket = (id: number | string) => request<Market>(`/markets/${id}`);

// --- Auth (SIWS) — used in step 2 ---
export const authNonce = (wallet: string) =>
  request<{ message: string }>("/auth/nonce", {
    method: "POST",
    body: JSON.stringify({ wallet }),
  });

export const authVerify = (wallet: string, signature: string) =>
  request<{ token: string }>("/auth/verify", {
    method: "POST",
    body: JSON.stringify({ wallet, signature }),
  });

export const getMe = (token: string) =>
  request<{ wallet: string; is_admin: boolean }>("/me", authHeader(token));

// --- Authed portfolio reads ---
function authHeader(token: string): RequestInit {
  return { headers: { authorization: `Bearer ${token}` } };
}

export interface Position {
  market_id: number;
  yes_amount: string;
  no_amount: string;
}
export interface BetHistory {
  id: number;
  market_id: number;
  side: Side;
  amount: string;
  status: string;
  tx_sig: string | null;
  created_at: string;
}

export const getBalance = (token: string) =>
  request<{ balance: string; wallet_balance: string }>("/me/balance", authHeader(token));
export const getPositions = (token: string) =>
  request<Position[]>("/me/positions", authHeader(token));
export const getBetHistory = (token: string) =>
  request<BetHistory[]>("/me/bets", authHeader(token));

// --- Signed-command flows (bet / withdraw): prepare → sign → submit ---
export interface Prepared {
  message: string; // base58 command bytes to sign
  nonce: number;
  expiry: number;
}

export const betPrepare = (token: string, market_id: number, side: Side, amount: string) =>
  request<Prepared>("/bets/prepare", {
    method: "POST",
    ...authHeader(token),
    body: JSON.stringify({ market_id, side, amount }),
  });

export const betSubmit = (
  token: string,
  body: {
    market_id: number;
    side: Side;
    amount: string;
    nonce: number;
    expiry: number;
    signature: string;
  },
) =>
  request<{ tx_sig: string }>("/bets", {
    method: "POST",
    ...authHeader(token),
    body: JSON.stringify(body),
  });

export const withdrawPrepare = (token: string, amount: string) =>
  request<Prepared>("/withdrawals/prepare", {
    method: "POST",
    ...authHeader(token),
    body: JSON.stringify({ amount }),
  });

export const withdrawSubmit = (
  token: string,
  body: { amount: string; nonce: number; expiry: number; signature: string },
) =>
  request<{ tx_sig: string }>("/withdrawals", {
    method: "POST",
    ...authHeader(token),
    body: JSON.stringify(body),
  });

// --- Deposit (user-signed tx): prepare unsigned tx → wallet signs → submit ---
export const depositPrepare = (token: string, amount: string) =>
  request<{ transaction: string }>("/deposits/prepare", {
    method: "POST",
    ...authHeader(token),
    body: JSON.stringify({ amount }),
  });

export const depositSubmit = (token: string, transaction: string) =>
  request<{ tx_sig: string }>("/deposits/submit", {
    method: "POST",
    ...authHeader(token),
    body: JSON.stringify({ transaction }),
  });

// --- Admin (gated to admin wallets) ---
export const adminCreateMarket = (
  token: string,
  body: {
    lock_ts: number;
    title: string;
    description?: string;
    category?: string;
    image_url?: string;
  },
) =>
  request<{ tx_sig: string; market_id: number }>("/admin/markets", {
    method: "POST",
    ...authHeader(token),
    body: JSON.stringify(body),
  });

export const adminLockMarket = (token: string, marketId: number) =>
  request<{ tx_sig: string }>(`/admin/markets/${marketId}/lock`, {
    method: "POST",
    ...authHeader(token),
  });

export const adminResolveMarket = (token: string, marketId: number, winning_side: Side) =>
  request<{ tx_sig: string }>(`/admin/markets/${marketId}/resolve`, {
    method: "POST",
    ...authHeader(token),
    body: JSON.stringify({ winning_side }),
  });

// User settles their own winning position (Phase 6 — payout after resolve).
export const claimMarket = (token: string, marketId: number) =>
  request<{ tx_sig: string }>(`/me/claim/${marketId}`, {
    method: "POST",
    ...authHeader(token),
  });
