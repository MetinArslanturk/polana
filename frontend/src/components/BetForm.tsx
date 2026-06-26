import { useAtomValue } from "jotai";
import { useState } from "react";
import { betPrepare, betSubmit, type Side } from "../lib/api";
import { solToLamports } from "../lib/format";
import { signBytesBase58 } from "../lib/wallet";
import { connectedWalletAtom, sessionAtom } from "../state/atoms";

export default function BetForm({
  marketId,
  onPlaced,
}: {
  marketId: number;
  onPlaced: () => void;
}) {
  const session = useAtomValue(sessionAtom);
  const wallet = useAtomValue(connectedWalletAtom);
  const [amount, setAmount] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [txSig, setTxSig] = useState<string | null>(null);

  if (!session || !wallet) {
    return <p className="mt-6 text-neutral-500">Connect your wallet to place a bet.</p>;
  }

  async function placeBet(side: Side) {
    setBusy(true);
    setError(null);
    setTxSig(null);
    try {
      const lamports = solToLamports(amount);
      // prepare → sign the canonical command bytes → submit (operator submits on-chain)
      const prepared = await betPrepare(session!, marketId, side, lamports);
      const signature = await signBytesBase58(wallet!, prepared.message);
      const { tx_sig } = await betSubmit(session!, {
        market_id: marketId,
        side,
        amount: lamports,
        nonce: prepared.nonce,
        expiry: prepared.expiry,
        signature,
      });
      setTxSig(tx_sig);
      setAmount("");
      onPlaced();
    } catch (e) {
      setError(e instanceof Error ? e.message : "bet failed");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="mt-6 rounded-lg border border-neutral-800 p-4">
      <h2 className="mb-3 font-medium">Place a bet</h2>
      <div className="flex items-center gap-2">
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
          onClick={() => void placeBet("YES")}
          className="rounded-md bg-emerald-700 px-4 py-1.5 text-sm font-medium hover:bg-emerald-600 disabled:opacity-50"
        >
          Bet YES
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void placeBet("NO")}
          className="rounded-md bg-rose-700 px-4 py-1.5 text-sm font-medium hover:bg-rose-600 disabled:opacity-50"
        >
          Bet NO
        </button>
      </div>
      {busy && <p className="mt-2 text-sm text-neutral-500">Signing & submitting…</p>}
      {error && <p className="mt-2 text-sm text-red-400">{error}</p>}
      {txSig && (
        <p className="mt-2 text-sm text-emerald-400">Bet placed ✓ ({txSig.slice(0, 12)}…)</p>
      )}
    </div>
  );
}
