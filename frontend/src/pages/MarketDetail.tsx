import { useAtomValue } from "jotai";
import { useCallback, useEffect, useState } from "react";
import { Link, useParams } from "react-router-dom";
import { claimMarket, getMarket, getPositions, type Market, type Position } from "../lib/api";
import { formatSol, shortAddress } from "../lib/format";
import { sessionAtom } from "../state/atoms";
import BetForm from "../components/BetForm";
import { ErrorBox, Loading } from "../components/ui";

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
        <div className="mt-4">
          <ErrorBox message={error} />
        </div>
      </section>
    );
  }
  if (!market) return <Loading />;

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

      {market.status === "Open" && <BetForm marketId={market.market_id} onPlaced={load} />}
      {market.status === "Locked" && (
        <p className="mt-6 text-neutral-500">Betting is locked — awaiting resolution.</p>
      )}
      {market.status === "Resolved" && <ClaimSection market={market} />}
    </section>
  );
}

/** Estimated parimutuel payout for a winning stake (mirrors claim.rs). Returns the
 * own-stake refund when the winning side is empty (one-sided / no-winner markets). */
function estimatePayout(market: Market, position: Position): bigint {
  const winner = market.winning_side;
  const winningStake =
    winner === "YES"
      ? BigInt(position.yes_amount)
      : winner === "NO"
        ? BigInt(position.no_amount)
        : 0n;
  if (winningStake === 0n) return 0n;
  const total = BigInt(market.yes_pool) + BigInt(market.no_pool);
  const winningPool = winner === "YES" ? BigInt(market.yes_pool) : BigInt(market.no_pool);
  if (winningPool === 0n) return BigInt(position.yes_amount) + BigInt(position.no_amount);
  return (total * winningStake) / winningPool;
}

function ClaimSection({ market }: { market: Market }) {
  const session = useAtomValue(sessionAtom);
  // undefined = still loading; null = no position in this market.
  const [position, setPosition] = useState<Position | null | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [claimed, setClaimed] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const winner = market.winning_side;

  const loadPosition = useCallback(() => {
    if (!session) {
      setPosition(null);
      return;
    }
    getPositions(session)
      .then((ps) => setPosition(ps.find((p) => p.market_id === market.market_id) ?? null))
      .catch(() => setPosition(null));
  }, [session, market.market_id]);

  useEffect(loadPosition, [loadPosition]);

  const payout = position ? estimatePayout(market, position) : 0n;
  const canClaim = !claimed && payout > 0n;

  async function claim() {
    if (!session) return;
    setBusy(true);
    setError(null);
    try {
      const { tx_sig } = await claimMarket(session, market.market_id);
      setClaimed(`Claimed ✓ (${tx_sig.slice(0, 12)}…) — credited to your balance.`);
      loadPosition(); // position is now closed on-chain
    } catch (e) {
      setError(e instanceof Error ? e.message : "claim failed");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="mt-6 rounded-lg border border-neutral-800 p-4">
      <p className="font-medium">
        Resolved — winning side:{" "}
        <span className={winner === "YES" ? "text-emerald-300" : "text-rose-300"}>{winner}</span>
      </p>

      {!session ? (
        <p className="mt-2 text-sm text-neutral-500">Connect your wallet to claim any winnings.</p>
      ) : claimed ? (
        <p className="mt-2 text-sm text-emerald-400">{claimed}</p>
      ) : position === undefined ? (
        <p className="mt-2 text-sm text-neutral-500">Checking your position…</p>
      ) : canClaim ? (
        <>
          <p className="mt-2 text-sm text-neutral-400">
            Your winnings: <span className="text-neutral-100">{formatSol(payout)} SOL</span>
          </p>
          <button
            type="button"
            disabled={busy}
            onClick={() => void claim()}
            className="mt-3 rounded-md bg-neutral-200 px-4 py-1.5 text-sm font-medium text-neutral-900 hover:bg-white disabled:opacity-50"
          >
            {busy ? "Claiming…" : "Claim winnings"}
          </button>
        </>
      ) : (
        <p className="mt-2 text-sm text-neutral-500">
          You have no winnings to claim in this market.
        </p>
      )}
      {error && <p className="mt-2 text-sm text-red-400">{error}</p>}
    </div>
  );
}
