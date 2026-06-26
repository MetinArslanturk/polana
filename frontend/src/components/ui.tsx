// Small shared state components so loading / error / empty look consistent
// across pages (Phase 7 polish).

import type { ReactNode } from "react";

export function Loading({ label = "Loading…" }: { label?: string }) {
  return <p className="text-neutral-500">{label}</p>;
}

export function Empty({ children }: { children: ReactNode }) {
  return <p className="text-neutral-500">{children}</p>;
}

export function ErrorBox({ message }: { message: string }) {
  return (
    <p className="rounded-lg border border-red-900 bg-red-950/40 p-4 text-red-300">{message}</p>
  );
}
