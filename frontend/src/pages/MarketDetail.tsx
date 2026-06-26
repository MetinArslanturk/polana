import { useCallback, useEffect, useState } from "react";
import { Link, useParams } from "react-router-dom";
import { getMarket, type Market } from "../lib/api";
import { formatSol, shortAddress } from "../lib/format";
import BetForm from "../components/BetForm";

export default function MarketDetail() {
  const { id } = useParams();
  const [market, setMarket] = useState<Market | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    if (!id) return;
    getMarket(id)
      .then(setMarket)
      .catch((e: Error) => setError(e.message));
  }, [id]);

  useEffect(load, [load]);

  if (error) {
    return (
      <section>
        <Link to="/" className="text-sm text-neutral-400 hover:text-neutral-100">
          ← Markets
        </Link>
        <p className="mt-4 rounded-lg border border-red-900 bg-red-950/40 p-4 text-red-300">
          {error}
        </p>
      </section>
    );
  }
  if (!market) return <p className="text-neutral-500">Loading…</p>;

  const yes = BigInt(market.yes_pool);
  const no = BigInt(market.no_pool);
  const total = yes + no;

  return (
    <section>
      <Link to="/" className="text-sm text-neutral-400 hover:text-neutral-100">
        ← Markets
      </Link>

      <h1 className="mt-4 text-2xl font-semibold">{market.title}</h1>
      {market.description && <p className="mt-2 text-neutral-400">{market.description}</p>}
      <p className="mt-1 text-xs text-neutral-600">
        Created by {shortAddress(market.creator)} · status {market.status}
        {market.winning_side && ` · winner ${market.winning_side}`}
      </p>

      <div className="mt-6 grid grid-cols-2 gap-3">
        <div className="rounded-lg border border-emerald-900/60 bg-emerald-950/20 p-4">
          <div className="text-sm text-emerald-300">YES pool</div>
          <div className="mt-1 text-xl font-semibold">{formatSol(yes)} SOL</div>
        </div>
        <div className="rounded-lg border border-rose-900/60 bg-rose-950/20 p-4">
          <div className="text-sm text-rose-300">NO pool</div>
          <div className="mt-1 text-xl font-semibold">{formatSol(no)} SOL</div>
        </div>
      </div>
      <p className="mt-3 text-sm text-neutral-500">Total pool {formatSol(total)} SOL</p>

      {market.status === "Open" ? (
        <BetForm marketId={market.market_id} onPlaced={load} />
      ) : (
        <p className="mt-6 text-neutral-500">
          This market is {market.status.toLowerCase()} — betting is closed.
        </p>
      )}
    </section>
  );
}
