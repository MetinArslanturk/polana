import { useAtomValue } from "jotai";
import { useEffect, useState } from "react";
import { adminCreateMarket, getMe } from "../lib/api";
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
        <CreateMarketForm session={session} />
      )}
    </section>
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
