// Solana Wallet Standard integration (CLAUDE.md §7): discover wallets, connect,
// and sign messages. The frontend signs the SIWS login message and (later) bet/
// withdraw command messages — it never holds keys.

import {
  SolanaSignMessage,
  type SolanaSignMessageFeature,
  SolanaSignTransaction,
  type SolanaSignTransactionFeature,
} from "@solana/wallet-standard-features";
import { getWallets } from "@wallet-standard/app";
import type { Wallet } from "@wallet-standard/base";
import { StandardConnect, type StandardConnectFeature } from "@wallet-standard/features";
import bs58 from "bs58";

/** A connected wallet account: sign raw bytes, and (if supported) sign transactions. */
export interface ConnectedWallet {
  name: string;
  icon: string;
  address: string; // base58 pubkey
  signMessage: (message: Uint8Array) => Promise<Uint8Array>;
  signTransaction?: (transaction: Uint8Array) => Promise<Uint8Array>;
}

/** Sign a UTF-8 text message (SIWS login), returning a base58 signature. */
export async function signTextBase58(wallet: ConnectedWallet, text: string): Promise<string> {
  return bs58.encode(await wallet.signMessage(new TextEncoder().encode(text)));
}

/** Sign a base58-encoded byte message (bet/withdraw command), returning a base58 signature. */
export async function signBytesBase58(
  wallet: ConnectedWallet,
  messageB58: string,
): Promise<string> {
  return bs58.encode(await wallet.signMessage(bs58.decode(messageB58)));
}

/** Sign a base64 wire-format transaction (deposit), returning the signed tx as base64. */
export async function signTransactionBase64(
  wallet: ConnectedWallet,
  txBase64: string,
): Promise<string> {
  if (!wallet.signTransaction) throw new Error("this wallet can't sign transactions");
  const bytes = Uint8Array.from(atob(txBase64), (c) => c.charCodeAt(0));
  const signed = await wallet.signTransaction(bytes);
  return btoa(String.fromCharCode(...signed));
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

  // Optional: transaction signing (for deposits). Not all message-signers support it.
  let signTransaction: ConnectedWallet["signTransaction"];
  if (SolanaSignTransaction in wallet.features) {
    const txFeature = (wallet.features as SolanaSignTransactionFeature)[SolanaSignTransaction];
    signTransaction = async (transaction: Uint8Array) => {
      const [output] = await txFeature.signTransaction({ account, transaction });
      return output.signedTransaction;
    };
  }

  return {
    name: wallet.name,
    icon: wallet.icon,
    address: account.address,
    signMessage: async (message: Uint8Array) => {
      const [output] = await signFeature.signMessage({ account, message });
      return output.signature;
    },
    signTransaction,
  };
}
