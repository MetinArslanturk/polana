// Solana Wallet Standard integration (CLAUDE.md §7): discover wallets, connect,
// and sign messages. The frontend signs the SIWS login message and (later) bet/
// withdraw command messages — it never holds keys.

import { SolanaSignMessage, type SolanaSignMessageFeature } from "@solana/wallet-standard-features";
import { getWallets } from "@wallet-standard/app";
import type { Wallet } from "@wallet-standard/base";
import { StandardConnect, type StandardConnectFeature } from "@wallet-standard/features";
import bs58 from "bs58";

/** A connected wallet account with the one capability we need: sign a message. */
export interface ConnectedWallet {
  name: string;
  icon: string;
  address: string; // base58 pubkey
  signMessageBase58: (message: string) => Promise<string>;
}

/** Wallets that can both connect and sign Solana messages. */
export function listWallets(): readonly Wallet[] {
  return getWallets()
    .get()
    .filter((w) => StandardConnect in w.features && SolanaSignMessage in w.features);
}

/** Connect to a wallet and return a handle bound to its first account. */
export async function connectWallet(wallet: Wallet): Promise<ConnectedWallet> {
  const connect = (wallet.features as StandardConnectFeature)[StandardConnect];
  const { accounts } = await connect.connect();
  const account = accounts[0];
  if (!account) throw new Error("wallet returned no accounts");

  const signFeature = (wallet.features as SolanaSignMessageFeature)[SolanaSignMessage];

  return {
    name: wallet.name,
    icon: wallet.icon,
    address: account.address,
    signMessageBase58: async (message: string) => {
      const bytes = new TextEncoder().encode(message);
      const [output] = await signFeature.signMessage({ account, message: bytes });
      return bs58.encode(output.signature);
    },
  };
}
