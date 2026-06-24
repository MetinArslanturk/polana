import { useParams } from "react-router-dom";

export default function MarketDetail() {
  const { id } = useParams();

  return (
    <section>
      <h1 className="mb-4 text-2xl font-semibold">Market {id}</h1>
      <p className="text-neutral-500">
        Detail + place-bet flow lands in Phase 4/5 (sign command → backend submits).
      </p>
    </section>
  );
}
