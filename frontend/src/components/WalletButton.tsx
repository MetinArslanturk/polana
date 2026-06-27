import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useEffect, useState } from "react";
import { authNonce, authVerify } from "../lib/api";
import {
  connectWallet,
  listWallets,
  onWalletsChange,
  signTextBase58,
  silentReconnect,
} from "../lib/wallet";
import { shortAddress } from "../lib/format";
import { connectedWalletAtom, sessionAtom, walletAtom } from "../state/atoms";
import type { Wallet } from "@wallet-standard/base";

export default function WalletButton() {
  const connected = useAtomValue(connectedWalletAtom);
  const setConnected = useSetAtom(connectedWalletAtom as any);
  const setWallet = useSetAtom(walletAtom);
  const [session, setSession] = useAtom(sessionAtom);
  const address = useAtomValue(walletAtom);

  const [picker, setPicker] = useState<readonly Wallet[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // On load, restore the live wallet handle for a persisted session without
  // prompting (so deposits/withdrawals/bets work after a refresh). Wallets
  // register asynchronously, so retry whenever the wallet list changes.
  useEffect(() => {
    if (!session || !address || connected) return;
    const wanted = address;
    let cancelled = false;
    async function tryReconnect() {
      const cw = await silentReconnect(wanted);
      if (cw && !cancelled) setConnected(cw);
    }
    void tryReconnect();
    const off = onWalletsChange(() => void tryReconnect());
    return () => {
      cancelled = true;
      off();
    };
  }, [session, address, connected, setConnected]);

  // Full SIWS login: connect → /auth/nonce → sign → /auth/verify → store JWT.
  async function login(wallet: Wallet) {
    setBusy(true);
    setError(null);
    setPicker(null);
    try {
      const cw = await connectWallet(wallet);
      setConnected(cw);
      setWallet(cw.address);

      const { message } = await authNonce(cw.address);
      const signature = await signTextBase58(cw, message);
      const { token } = await authVerify(cw.address, signature);
      setSession(token);
    } catch (e) {
      setError(e instanceof Error ? e.message : "login failed");
      setConnected(null);
      setWallet(null);
    } finally {
      setBusy(false);
    }
  }

  function onConnect() {
    setError(null);
    const wallets = listWallets();
    if (wallets.length === 0) {
      setError("No Solana wallet found — install Phantom or Solflare.");
    } else if (wallets.length === 1) {
      void login(wallets[0]);
    } else {
      setPicker(wallets);
    }
  }

  function logout() {
    setConnected(null);
    setWallet(null);
    setSession(null);
  }

  // Logged in.
  if (session && address) {
    return (
      <div className="flex items-center gap-2">
        <span className="rounded-md bg-neutral-800 px-3 py-1.5 text-sm text-neutral-200">
          {connected?.name ? `${connected.name}: ` : ""}
          {shortAddress(address)}
        </span>
        <button
          type="button"
          onClick={logout}
          className="rounded-md border border-neutral-700 px-3 py-1.5 text-sm text-neutral-400 hover:text-neutral-100"
        >
          Disconnect
        </button>
      </div>
    );
  }

  return (
    <div className="relative">
      <button
        type="button"
        onClick={onConnect}
        disabled={busy}
        className="ml-2 rounded-md border border-neutral-600 px-3 py-1.5 text-sm text-neutral-100 hover:bg-neutral-800 disabled:opacity-50"
      >
        {busy ? "Connecting…" : "Connect Wallet"}
      </button>

      {picker && (
        <div className="absolute right-0 z-10 mt-2 w-56 rounded-lg border border-neutral-700 bg-neutral-900 p-2 shadow-xl">
          {picker.map((w) => (
            <button
              key={w.name}
              type="button"
              onClick={() => void login(w)}
              className="flex w-full items-center gap-2 rounded-md px-2 py-2 text-left text-sm hover:bg-neutral-800"
            >
              <img src={w.icon} alt="" className="h-5 w-5" />
              {w.name}
            </button>
          ))}
        </div>
      )}

      {error && (
        <p className="absolute right-0 mt-2 w-64 text-right text-xs text-red-400">{error}</p>
      )}
    </div>
  );
}
