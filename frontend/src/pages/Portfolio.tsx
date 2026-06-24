import { useAtomValue } from "jotai";
import { balanceAtom, walletAtom } from "../state/atoms";

export default function Portfolio() {
  const wallet = useAtomValue(walletAtom);
  const balance = useAtomValue(balanceAtom);

  if (!wallet) {
    return (
      <section>
        <h1 className="mb-4 text-2xl font-semibold">Portfolio</h1>
        <p className="text-neutral-500">Connect a wallet to see your balance and bets.</p>
      </section>
    );
  }

  return (
    <section>
      <h1 className="mb-4 text-2xl font-semibold">Portfolio</h1>
      <p className="text-neutral-400">Balance: {balance.toString()} lamports</p>
      <p className="mt-2 text-neutral-500">Deposit / withdraw and bet history land in Phase 5.</p>
    </section>
  );
}
