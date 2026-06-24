import { useAtomValue } from "jotai";
import { Link } from "react-router-dom";
import { marketsAtom } from "../state/atoms";

export default function MarketList() {
  const markets = useAtomValue(marketsAtom);

  return (
    <section>
      <h1 className="mb-6 text-2xl font-semibold">Markets</h1>
      {markets.length === 0 ? (
        <p className="text-neutral-500">
          No markets yet. Market reads land in Phase 4 (backend `GET /markets`).
        </p>
      ) : (
        <ul className="grid gap-3">
          {markets.map((m) => (
            <li key={m.id}>
              <Link
                to={`/markets/${m.id}`}
                className="block rounded-lg border border-neutral-800 p-4 hover:border-neutral-600"
              >
                <span className="font-medium">{m.title}</span>
                <span className="ml-2 text-xs text-neutral-500">{m.status}</span>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
