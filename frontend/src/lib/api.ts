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
  const res = await fetch(`${API_URL}${path}`, {
    ...init,
    headers: { "content-type": "application/json", ...init.headers },
  });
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
  request<{ wallet: string; is_admin: boolean }>("/me", {
    headers: { authorization: `Bearer ${token}` },
  });
