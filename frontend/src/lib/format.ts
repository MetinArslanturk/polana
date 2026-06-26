// Display helpers. Money is integer lamports (as strings/bigint); format only at
// the edge, never compute with floats.

const LAMPORTS_PER_SOL = 1_000_000_000n;

/** Format a lamports string as SOL with up to 4 decimals (display only). */
export function formatSol(lamports: string | bigint): string {
  const v = typeof lamports === "bigint" ? lamports : BigInt(lamports || "0");
  const whole = v / LAMPORTS_PER_SOL;
  const frac = v % LAMPORTS_PER_SOL;
  if (frac === 0n) return `${whole}`;
  // 4-decimal precision, trimmed.
  const decimals = ((frac * 10_000n) / LAMPORTS_PER_SOL)
    .toString()
    .padStart(4, "0")
    .replace(/0+$/, "");
  return `${whole}.${decimals}`;
}

/** Parse a user SOL amount (e.g. "1.5") into lamports as a decimal string. Throws on bad input. */
export function solToLamports(input: string): string {
  const trimmed = input.trim();
  const [whole, frac = ""] = trimmed.split(".");
  if (!/^\d*$/.test(whole) || !/^\d*$/.test(frac) || frac.length > 9 || trimmed === "") {
    throw new Error("enter a valid SOL amount (max 9 decimals)");
  }
  const lamports = BigInt(whole || "0") * LAMPORTS_PER_SOL + BigInt(frac.padEnd(9, "0") || "0");
  if (lamports <= 0n) throw new Error("amount must be greater than zero");
  return lamports.toString();
}

/** Shorten a base58 pubkey for display: `ABCD…WXYZ`. */
export function shortAddress(addr: string): string {
  return addr.length > 12 ? `${addr.slice(0, 4)}…${addr.slice(-4)}` : addr;
}
