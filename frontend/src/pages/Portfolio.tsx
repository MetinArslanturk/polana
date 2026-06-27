import { useAtomValue } from "jotai";
import { useCallback, useEffect, useState } from "react";
import { Link } from "react-router-dom";
import {
  claimMarket,
  depositPrepare,
  depositSubmit,
  getBalance,
  getBetHistory,
  getMarkets,
  getPositions,
  withdrawPrepare,
  withdrawSubmit,
  type BetHistory,
  type Market,
  type Position,
} from "../lib/api";
import { formatSol, solToLamports } from "../lib/format";
import { signBytesBase58, signTransactionBase64, type ConnectedWallet } from "../lib/wallet";
import { connectedWalletAtom, sessionAtom, walletAtom } from "../state/atoms";
import { Empty, ErrorBox } from "../components/ui";

export default function Portfolio() {
  const session = useAtomValue(sessionAtom);
  const wallet = useAtomValue(connectedWalletAtom);
  const address = useAtomValue(walletAtom);

  const [balance, setBalance] = useState<string>("0");
  const [walletBalance, setWalletBalance] = useState<string | null>(null);
  const [positions, setPositions] = useState<Position[]>([]);
  const [markets, setMarkets] = useState<Map<number, Market>>(new Map());
  const [bets, setBets] = useState<BetHistory[]>([]);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    if (!session) return;
    setError(null);
    Promise.all([getBalance(session), getPositions(session), getBetHistory(session), getMarkets()])
      .then(([b, p, h, m]) => {
        setBalance(b.balance);
        setWalletBalance(b.wallet_balance);
        setPositions(p);
        setBets(h);
        setMarkets(new Map(m.map((mk) => [mk.market_id, mk])));
      })
      .catch((e: Error) => setError(e.message));
  }, [session]);

  useEffect(load, [load]);

  if (!session || !address) {
    return (
      <section>
        <h1 className="mb-4 text-2xl font-semibold">Portfolio</h1>
        <p className="text-neutral-500">
          Connect a wallet and sign in to see your balance and bets.
        </p>
      </section>
    );
  }

  // Hide resolved positions you lost — there's nothing to claim or do, and the
  // bet still appears in history below. Keep active markets and unclaimed wins.
  const activePositions = positions.filter((p) => {
    const m = markets.get(p.market_id);
    if (m?.status !== "Resolved") return true;
    const stake =
      m.winning_side === "YES"
        ? BigInt(p.yes_amount)
        : m.winning_side === "NO"
          ? BigInt(p.no_amount)
          : 0n;
    return stake > 0n;
  });

  return (
    <section className="space-y-8">
      <div>
        <h1 className="text-2xl font-semibold">Portfolio</h1>
        {error && (
          <div className="mt-2">
            <ErrorBox message={error} />
          </div>
        )}
      </div>

      <div className="rounded-lg border border-neutral-800 p-4">
        <div className="flex gap-8">
          <div>
            <div className="text-sm text-neutral-400">Wallet balance</div>
            <div className="mt-1 text-2xl font-semibold">
              {walletBalance !== null ? `${formatSol(walletBalance)} SOL` : "—"}
            </div>
          </div>
          <div>
            <div className="text-sm text-neutral-400">Polana balance</div>
            <div className="mt-1 text-2xl font-semibold">{formatSol(balance)} SOL</div>
          </div>
        </div>
        <DepositForm session={session} wallet={wallet} onDone={load} />
        <WithdrawForm session={session} wallet={wallet} balance={balance} onDone={load} />
      </div>

      <div>
        <h2 className="mb-3 font-medium">Open positions</h2>
        {activePositions.length === 0 ? (
          <Empty>No positions yet.</Empty>
        ) : (
          <ul className="grid gap-2">
            {activePositions.map((p) => (
              <PositionRow
                key={p.market_id}
                position={p}
                market={markets.get(p.market_id)}
                session={session}
                onClaimed={load}
              />
            ))}
          </ul>
        )}
      </div>

      <div>
        <h2 className="mb-3 font-medium">Bet history</h2>
        {bets.length === 0 ? (
          <Empty>No bets yet.</Empty>
        ) : (
          <ul className="grid gap-2">
            {bets.map((b) => (
              <li
                key={b.id}
                className="flex items-center gap-3 rounded-lg border border-neutral-800 p-3 text-sm"
              >
                <span className={b.side === "YES" ? "text-emerald-300" : "text-rose-300"}>
                  {b.side}
                </span>
                <span>{formatSol(b.amount)} SOL</span>
                <Link
                  to={`/markets/${b.market_id}`}
                  className="text-neutral-400 hover:text-neutral-100"
                >
                  Market #{b.market_id}
                </Link>
                <span className="ml-auto text-neutral-500">{b.status}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}

function PositionRow({
  position,
  market,
  session,
  onClaimed,
}: {
  position: Position;
  market: Market | undefined;
  session: string;
  onClaimed: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const resolved = market?.status === "Resolved";
  const winner = market?.winning_side;
  // The user's stake on the winning side (refund markets pay both sides their own stake back).
  const winningStake =
    winner === "YES"
      ? BigInt(position.yes_amount)
      : winner === "NO"
        ? BigInt(position.no_amount)
        : 0n;
  const canClaim = resolved && winningStake > 0n;

  async function claim() {
    setBusy(true);
    setError(null);
    try {
      await claimMarket(session, position.market_id);
      onClaimed();
    } catch (e) {
      setError(e instanceof Error ? e.message : "claim failed");
    } finally {
      setBusy(false);
    }
  }

  return (
    <li className="flex items-center gap-3 rounded-lg border border-neutral-800 p-3 text-sm">
      <Link to={`/markets/${position.market_id}`} className="hover:text-neutral-100">
        Market #{position.market_id}
      </Link>
      <span className="text-emerald-300">YES {formatSol(position.yes_amount)}</span>
      <span className="text-rose-300">NO {formatSol(position.no_amount)}</span>
      {resolved && <span className="text-xs text-neutral-500">resolved · winner {winner}</span>}
      {error && <span className="text-xs text-red-400">{error}</span>}
      {canClaim && (
        <button
          type="button"
          disabled={busy}
          onClick={() => void claim()}
          className="ml-auto rounded-md bg-neutral-200 px-3 py-1 text-xs font-medium text-neutral-900 hover:bg-white disabled:opacity-50"
        >
          {busy ? "Claiming…" : "Claim winnings"}
        </button>
      )}
      {resolved && !canClaim && (
        <span className="ml-auto text-xs text-neutral-500">No winnings</span>
      )}
    </li>
  );
}

function DepositForm({
  session,
  wallet,
  onDone,
}: {
  session: string;
  wallet: ConnectedWallet | null;
  onDone: () => void;
}) {
  const [amount, setAmount] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function deposit() {
    if (!wallet) {
      setError("reconnect your wallet to sign");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const lamports = solToLamports(amount);
      // backend builds the unsigned tx → wallet signs → backend submits to its RPC
      const { transaction } = await depositPrepare(session, lamports);
      const signed = await signTransactionBase64(wallet, transaction);
      await depositSubmit(session, signed);
      setAmount("");
      onDone();
    } catch (e) {
      setError(e instanceof Error ? e.message : "deposit failed");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="mt-4 flex items-center gap-2">
      <input
        type="text"
        inputMode="decimal"
        placeholder="Amount in SOL"
        value={amount}
        onChange={(e) => setAmount(e.target.value)}
        className="w-40 rounded-md border border-neutral-700 bg-neutral-900 px-3 py-1.5 text-sm outline-none focus:border-neutral-500"
      />
      <button
        type="button"
        disabled={busy}
        onClick={() => void deposit()}
        className="rounded-md bg-neutral-200 px-4 py-1.5 text-sm font-medium text-neutral-900 hover:bg-white disabled:opacity-50"
      >
        Deposit
      </button>
      {error && <span className="text-sm text-red-400">{error}</span>}
    </div>
  );
}

function WithdrawForm({
  session,
  wallet,
  balance,
  onDone,
}: {
  session: string;
  wallet: ConnectedWallet | null;
  balance: string;
  onDone: () => void;
}) {
  const [amount, setAmount] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function withdraw() {
    if (!wallet) {
      setError("reconnect your wallet to sign");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const lamports = solToLamports(amount);
      const prepared = await withdrawPrepare(session, lamports);
      const signature = await signBytesBase58(wallet, prepared.message);
      await withdrawSubmit(session, {
        amount: lamports,
        nonce: prepared.nonce,
        expiry: prepared.expiry,
        signature,
      });
      setAmount("");
      onDone();
    } catch (e) {
      setError(e instanceof Error ? e.message : "withdraw failed");
    } finally {
      setBusy(false);
    }
  }

  const disabled = busy || BigInt(balance) === 0n;

  return (
    <div className="mt-4 flex items-center gap-2">
      <input
        type="text"
        inputMode="decimal"
        placeholder="Amount in SOL"
        value={amount}
        onChange={(e) => setAmount(e.target.value)}
        className="w-40 rounded-md border border-neutral-700 bg-neutral-900 px-3 py-1.5 text-sm outline-none focus:border-neutral-500"
      />
      <button
        type="button"
        disabled={disabled}
        onClick={() => void withdraw()}
        className="rounded-md border border-neutral-600 px-4 py-1.5 text-sm hover:bg-neutral-800 disabled:opacity-50"
      >
        Withdraw
      </button>
      {error && <span className="text-sm text-red-400">{error}</span>}
    </div>
  );
}
