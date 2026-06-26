import { useAtomValue } from "jotai";
import { useCallback, useEffect, useState } from "react";
import {
  adminCreateMarket,
  adminLockMarket,
  adminResolveMarket,
  getMarkets,
  getMe,
  type Market,
} from "../lib/api";
import { formatSol } from "../lib/format";
import { sessionAtom } from "../state/atoms";

export default function Admin() {
  const session = useAtomValue(sessionAtom);
  const [isAdmin, setIsAdmin] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!session) {
      setIsAdmin(null);
      return;
    }
    getMe(session)
      .then((me) => setIsAdmin(me.is_admin))
      .catch((e: Error) => setError(e.message));
  }, [session]);

  if (!session) {
    return (
      <section>
        <h1 className="mb-4 text-2xl font-semibold">Admin</h1>
        <p className="text-neutral-500">Connect an admin wallet and sign in.</p>
      </section>
    );
  }

  if (isAdmin === false) {
    return (
      <section>
        <h1 className="mb-4 text-2xl font-semibold">Admin</h1>
        <p className="text-neutral-500">This wallet is not an admin.</p>
      </section>
    );
  }

  return (
    <section className="space-y-6">
      <h1 className="text-2xl font-semibold">Admin</h1>
      {error && <p className="text-sm text-red-400">{error}</p>}
      {isAdmin === null ? (
        <p className="text-neutral-500">Checking admin access…</p>
      ) : (
        <>
          <CreateMarketForm session={session} />
          <ManageMarkets session={session} />
        </>
      )}
    </section>
  );
}

function ManageMarkets({ session }: { session: string }) {
  const [markets, setMarkets] = useState<Market[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<number | null>(null);

  const load = useCallback(() => {
    getMarkets()
      .then(setMarkets)
      .catch((e: Error) => setError(e.message));
  }, []);
  useEffect(load, [load]);

  async function act(id: number, fn: () => Promise<unknown>) {
    setBusyId(id);
    setError(null);
    try {
      await fn();
      load();
    } catch (e) {
      setError(e instanceof Error ? e.message : "action failed");
    } finally {
      setBusyId(null);
    }
  }

  return (
    <div>
      <h2 className="mb-3 font-medium">Manage markets</h2>
      {error && <p className="mb-2 text-sm text-red-400">{error}</p>}
      {markets === null ? (
        <p className="text-neutral-500">Loading…</p>
      ) : markets.length === 0 ? (
        <p className="text-neutral-500">No markets yet.</p>
      ) : (
        <ul className="grid gap-2">
          {markets.map((m) => (
            <li
              key={m.market_id}
              className="flex items-center gap-3 rounded-lg border border-neutral-800 p-3 text-sm"
            >
              <span className="text-neutral-500">#{m.market_id}</span>
              <span className="font-medium">{m.title}</span>
              <span className="text-xs text-neutral-500">{m.status}</span>
              <span className="ml-auto flex items-center gap-2">
                {m.status === "Open" && (
                  <button
                    type="button"
                    disabled={busyId === m.market_id}
                    onClick={() =>
                      void act(m.market_id, () => adminLockMarket(session, m.market_id))
                    }
                    className="rounded-md border border-neutral-600 px-3 py-1 text-xs hover:bg-neutral-800 disabled:opacity-50"
                  >
                    Lock
                  </button>
                )}
                {m.status === "Locked" && (
                  <>
                    <button
                      type="button"
                      disabled={busyId === m.market_id}
                      onClick={() =>
                        void act(m.market_id, () => adminResolveMarket(session, m.market_id, "YES"))
                      }
                      className="rounded-md bg-emerald-700 px-3 py-1 text-xs hover:bg-emerald-600 disabled:opacity-50"
                    >
                      Resolve YES
                    </button>
                    <button
                      type="button"
                      disabled={busyId === m.market_id}
                      onClick={() =>
                        void act(m.market_id, () => adminResolveMarket(session, m.market_id, "NO"))
                      }
                      className="rounded-md bg-rose-700 px-3 py-1 text-xs hover:bg-rose-600 disabled:opacity-50"
                    >
                      Resolve NO
                    </button>
                  </>
                )}
                {m.status === "Resolved" && (
                  <span className="text-xs text-neutral-400">
                    winner {m.winning_side} · pool{" "}
                    {formatSol(BigInt(m.yes_pool) + BigInt(m.no_pool))} SOL
                  </span>
                )}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function CreateMarketForm({ session }: { session: string }) {
  const [marketId, setMarketId] = useState("");
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [lockAt, setLockAt] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [ok, setOk] = useState<string | null>(null);

  async function create() {
    setBusy(true);
    setError(null);
    setOk(null);
    try {
      const id = Number(marketId);
      if (!Number.isInteger(id) || id < 0)
        throw new Error("market id must be a non-negative integer");
      const lockMs = new Date(lockAt).getTime();
      if (Number.isNaN(lockMs)) throw new Error("pick a lock date/time");
      const lock_ts = Math.floor(lockMs / 1000);
      if (lock_ts <= Math.floor(Date.now() / 1000))
        throw new Error("lock time must be in the future");
      if (!title.trim()) throw new Error("title is required");

      const { tx_sig } = await adminCreateMarket(session, {
        market_id: id,
        lock_ts,
        title: title.trim(),
        description: description.trim() || undefined,
      });
      setOk(`Created ✓ (${tx_sig.slice(0, 12)}…)`);
      setMarketId("");
      setTitle("");
      setDescription("");
      setLockAt("");
    } catch (e) {
      setError(e instanceof Error ? e.message : "create failed");
    } finally {
      setBusy(false);
    }
  }

  const field =
    "rounded-md border border-neutral-700 bg-neutral-900 px-3 py-1.5 text-sm outline-none focus:border-neutral-500";

  return (
    <div className="max-w-lg rounded-lg border border-neutral-800 p-4">
      <h2 className="mb-3 font-medium">Create market</h2>
      <div className="grid gap-3">
        <input
          className={field}
          placeholder="Market id (integer)"
          value={marketId}
          onChange={(e) => setMarketId(e.target.value)}
          inputMode="numeric"
        />
        <input
          className={field}
          placeholder="Title"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
        />
        <textarea
          className={field}
          placeholder="Description (optional)"
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          rows={2}
        />
        <label className="text-xs text-neutral-500">
          Lock time (betting cut-off)
          <input
            className={`${field} mt-1 block w-full`}
            type="datetime-local"
            value={lockAt}
            onChange={(e) => setLockAt(e.target.value)}
          />
        </label>
        <button
          type="button"
          disabled={busy}
          onClick={() => void create()}
          className="justify-self-start rounded-md bg-neutral-200 px-4 py-1.5 text-sm font-medium text-neutral-900 hover:bg-white disabled:opacity-50"
        >
          {busy ? "Creating…" : "Create market"}
        </button>
        {error && <p className="text-sm text-red-400">{error}</p>}
        {ok && <p className="text-sm text-emerald-400">{ok}</p>}
      </div>
    </div>
  );
}
