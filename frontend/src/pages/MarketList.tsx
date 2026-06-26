import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { getMarkets, type Market } from "../lib/api";
import { formatSol } from "../lib/format";

function StatusBadge({ status }: { status: Market["status"] }) {
  const color =
    status === "Open"
      ? "bg-emerald-900/50 text-emerald-300"
      : status === "Locked"
        ? "bg-amber-900/50 text-amber-300"
        : "bg-neutral-700 text-neutral-300";
  return <span className={`rounded px-2 py-0.5 text-xs ${color}`}>{status}</span>;
}

export default function MarketList() {
  const [markets, setMarkets] = useState<Market[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getMarkets()
      .then(setMarkets)
      .catch((e: Error) => setError(e.message));
  }, []);

  return (
    <section>
      <h1 className="mb-6 text-2xl font-semibold">Markets</h1>

      {error && (
        <p className="rounded-lg border border-red-900 bg-red-950/40 p-4 text-red-300">
          Failed to load markets: {error}
        </p>
      )}

      {!error && markets === null && <p className="text-neutral-500">Loading…</p>}

      {!error && markets?.length === 0 && (
        <p className="text-neutral-500">No markets yet — an admin can create one.</p>
      )}

      {markets && markets.length > 0 && (
        <ul className="grid gap-3">
          {markets.map((m) => {
            const yes = BigInt(m.yes_pool);
            const no = BigInt(m.no_pool);
            const total = yes + no;
            const yesPct = total === 0n ? 50 : Number((yes * 100n) / total);
            return (
              <li key={m.market_id}>
                <Link
                  to={`/markets/${m.market_id}`}
                  className="block rounded-lg border border-neutral-800 p-4 transition-colors hover:border-neutral-600"
                >
                  <div className="flex items-center justify-between gap-3">
                    <span className="font-medium">{m.title}</span>
                    <StatusBadge status={m.status} />
                  </div>
                  <div className="mt-3 flex items-center gap-4 text-sm text-neutral-400">
                    <span>
                      YES <span className="text-emerald-300">{yesPct}%</span>
                    </span>
                    <span>
                      NO <span className="text-rose-300">{100 - yesPct}%</span>
                    </span>
                    <span className="ml-auto text-neutral-500">Pool {formatSol(total)} SOL</span>
                  </div>
                </Link>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
