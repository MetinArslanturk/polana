//! Solana operator: owns the operator keypair and an RPC client, builds the
//! program's instructions (reusing the `polana` crate's types), and
//! simulates-then-sends transactions on users' behalf (CLAUDE.md §4/§6).
//!
//! Version alignment is via `anchor-client`/`anchor-lang` 1.0, the same as the
//! on-chain `polana` program crate we depend on.

use std::str::FromStr;

use anchor_client::{CommitmentConfig, Instruction, Signer, Transaction, VersionedTransaction};
use anchor_lang::prelude::Pubkey;
use anchor_lang::{AccountDeserialize, InstructionData, ToAccountMetas};
use anyhow::Context;
use solana_keypair::{read_keypair_file, Keypair};
use solana_rpc_client::nonblocking::rpc_client::RpcClient;

use polana::command::{build_command_message, CommandAction};
use polana::state::Side;

/// The backend's Solana operator.
pub struct ChainClient {
    rpc: RpcClient,
    operator: Keypair,
    program_id: Pubkey,
    /// Protocol fee (bps) written to `Config` the first time `initialize` runs.
    fee_bps: u16,
}

// --- PDA helpers (mirror the program seeds, CLAUDE.md §5) ---

fn pda(program_id: &Pubkey, seeds: &[&[u8]]) -> Pubkey {
    Pubkey::find_program_address(seeds, program_id).0
}
fn config_pda(program_id: &Pubkey) -> Pubkey {
    pda(program_id, &[polana::CONFIG_SEED])
}
fn vault_pda(program_id: &Pubkey) -> Pubkey {
    pda(program_id, &[polana::VAULT_SEED])
}
fn market_pda(program_id: &Pubkey, market_id: u64) -> Pubkey {
    pda(program_id, &[polana::MARKET_SEED, &market_id.to_le_bytes()])
}
fn balance_pda(program_id: &Pubkey, user: &Pubkey) -> Pubkey {
    pda(program_id, &[polana::BALANCE_SEED, user.as_ref()])
}
fn position_pda(program_id: &Pubkey, market_id: u64, user: &Pubkey) -> Pubkey {
    pda(
        program_id,
        &[polana::POSITION_SEED, &market_id.to_le_bytes(), user.as_ref()],
    )
}

/// Parse a base58 pubkey string (bad input → 400).
pub fn parse_pubkey(s: &str) -> Result<Pubkey, crate::error::AppError> {
    Pubkey::from_str(s).map_err(|_| crate::error::AppError::BadRequest("invalid pubkey".into()))
}

/// Map a "YES"/"NO" string to a `Side` (case-insensitive).
pub fn side_from_str(s: &str) -> Option<Side> {
    match s.to_ascii_uppercase().as_str() {
        "YES" => Some(Side::Yes),
        "NO" => Some(Side::No),
        _ => None,
    }
}

pub fn side_to_str(side: Side) -> &'static str {
    match side {
        Side::Yes => "YES",
        Side::No => "NO",
    }
}

/// Build the native ed25519 sig-verify instruction (self-contained layout) that
/// must immediately precede `place_bet`/`withdraw`. The signature is produced by
/// the **user** client-side; we only assemble the instruction around it.
pub fn ed25519_verify_ix(user: &Pubkey, message: &[u8], signature: &[u8; 64]) -> Instruction {
    let pk_offset: u16 = 16;
    let sig_offset: u16 = 16 + 32;
    let msg_offset: u16 = 16 + 32 + 64;

    let mut data = Vec::with_capacity(msg_offset as usize + message.len());
    data.push(1); // num signatures
    data.push(0); // padding
    data.extend_from_slice(&sig_offset.to_le_bytes());
    data.extend_from_slice(&u16::MAX.to_le_bytes()); // signature ix index = self
    data.extend_from_slice(&pk_offset.to_le_bytes());
    data.extend_from_slice(&u16::MAX.to_le_bytes()); // pubkey ix index = self
    data.extend_from_slice(&msg_offset.to_le_bytes());
    data.extend_from_slice(&(message.len() as u16).to_le_bytes());
    data.extend_from_slice(&u16::MAX.to_le_bytes()); // message ix index = self
    data.extend_from_slice(user.as_ref());
    data.extend_from_slice(signature);
    data.extend_from_slice(message);

    Instruction::new_with_bytes(polana::ED25519_PROGRAM_ID, &data, vec![])
}

impl ChainClient {
    pub fn new(cfg: &crate::config::ChainConfig) -> anyhow::Result<Self> {
        let operator = read_keypair_file(&cfg.operator_keypair)
            .map_err(|e| anyhow::anyhow!("failed to read OPERATOR_KEYPAIR: {e}"))?;
        let program_id = Pubkey::from_str(&cfg.program_id).context("invalid PROGRAM_ID")?;
        let rpc = RpcClient::new_with_commitment(cfg.rpc_url.clone(), CommitmentConfig::confirmed());
        Ok(Self {
            rpc,
            operator,
            program_id,
            fee_bps: cfg.fee_bps,
        })
    }

    pub fn operator_pubkey(&self) -> Pubkey {
        self.operator.pubkey()
    }

    pub fn program_id(&self) -> Pubkey {
        self.program_id
    }

    pub async fn health_check(&self) -> anyhow::Result<()> {
        let version = self.rpc.get_version().await.context("RPC get_version failed")?;
        tracing::info!(
            operator = %self.operator.pubkey(),
            program_id = %self.program_id,
            solana_core = %version.solana_core,
            "chain client connected"
        );
        Ok(())
    }

    /// Fetch + deserialize an anchor account; `None` if it doesn't exist.
    async fn fetch_account<T: AccountDeserialize>(&self, pubkey: &Pubkey) -> anyhow::Result<Option<T>> {
        let resp = self
            .rpc
            .get_account_with_commitment(pubkey, CommitmentConfig::confirmed())
            .await
            .context("get_account")?;
        match resp.value {
            Some(acc) => {
                let parsed = T::try_deserialize(&mut acc.data.as_slice())
                    .context("account deserialize")?;
                Ok(Some(parsed))
            }
            None => Ok(None),
        }
    }

    /// Ensure the program's singleton `Config` exists; if not, initialize it with
    /// the operator as both operator and admin and the configured `FEE_BPS`.
    /// Idempotent — safe to call every startup. Requires the program to be
    /// deployed. NOTE: the fee is only set at first init; changing `FEE_BPS`
    /// afterward has no effect without re-initializing (a fresh program).
    pub async fn ensure_initialized(&self) -> anyhow::Result<()> {
        let cfg_pda = config_pda(&self.program_id);
        if self
            .fetch_account::<polana::state::Config>(&cfg_pda)
            .await?
            .is_some()
        {
            tracing::info!("program config already initialized");
            return Ok(());
        }
        let operator = self.operator.pubkey();
        let sig = self.submit(&[self.initialize_ix(&operator, self.fee_bps)]).await?;
        tracing::info!(%sig, fee_bps = self.fee_bps, "program initialized (operator is admin)");
        Ok(())
    }

    /// Read the program's singleton `Config` (fee settings, accrued fees).
    pub async fn get_config(&self) -> anyhow::Result<Option<polana::state::Config>> {
        self.fetch_account(&config_pda(&self.program_id)).await
    }

    /// The user's current on-chain command nonce (0 if they have no balance account yet).
    pub async fn get_user_nonce(&self, user: &Pubkey) -> anyhow::Result<u64> {
        let pda = balance_pda(&self.program_id, user);
        let balance: Option<polana::state::UserBalance> = self.fetch_account(&pda).await?;
        Ok(balance.map(|b| b.nonce).unwrap_or(0))
    }

    /// Fetch a market's on-chain state (for the sync task).
    pub async fn get_market(&self, market_id: u64) -> anyhow::Result<Option<polana::state::Market>> {
        self.fetch_account(&market_pda(&self.program_id, market_id)).await
    }

    /// Read a user's full balance account (unstaked balance + nonce).
    pub async fn get_user_balance(
        &self,
        user: &Pubkey,
    ) -> anyhow::Result<Option<polana::state::UserBalance>> {
        self.fetch_account(&balance_pda(&self.program_id, user)).await
    }

    /// Read a user's position in a market.
    pub async fn get_position(
        &self,
        market_id: u64,
        user: &Pubkey,
    ) -> anyhow::Result<Option<polana::state::Position>> {
        self.fetch_account(&position_pda(&self.program_id, market_id, user))
            .await
    }

    /// Native SOL balance of any wallet address (for Portfolio display).
    pub async fn get_native_balance(&self, pubkey: &Pubkey) -> anyhow::Result<u64> {
        Ok(self.rpc.get_balance(pubkey).await?)
    }

    /// Airdrop to a pubkey and wait for confirmation (localnet only).
    pub async fn airdrop(&self, pubkey: &Pubkey, lamports: u64) -> anyhow::Result<()> {
        let sig = self.rpc.request_airdrop(pubkey, lamports).await?;
        for _ in 0..40 {
            if self.rpc.confirm_transaction(&sig).await.unwrap_or(false) {
                return Ok(());
            }
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        }
        anyhow::bail!("airdrop not confirmed")
    }

    /// Build the **unsigned** deposit transaction (user is fee payer) and return
    /// it base64-encoded for the wallet to sign. Deposit is user-signed (§4); the
    /// wallet signs, then the backend submits via [`submit_signed_tx`].
    pub async fn build_unsigned_deposit_tx(&self, user: &Pubkey, amount: u64) -> anyhow::Result<String> {
        use base64::Engine as _;
        let mut tx = Transaction::new_with_payer(&[self.deposit_ix(user, amount)], Some(user));
        tx.message.recent_blockhash = self
            .rpc
            .get_latest_blockhash()
            .await
            .context("get_latest_blockhash")?;
        let bytes = bincode::serialize(&tx).context("serialize deposit tx")?;
        Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    /// Submit a base64 wire-format transaction the user already signed (deposit),
    /// confirm it, and return the signature. Accepts both legacy and versioned
    /// (v0) transactions — wallets may return either. `VersionedTransaction`'s
    /// wire decoding handles a legacy payload too.
    pub async fn submit_signed_tx(&self, signed_base64: &str) -> anyhow::Result<String> {
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(signed_base64)
            .context("decode signed tx")?;
        let tx: VersionedTransaction =
            bincode::deserialize(&bytes).context("deserialize signed tx")?;
        let sig = self
            .rpc
            .send_and_confirm_transaction(&tx)
            .await
            .context("send_and_confirm_transaction (signed)")?;
        Ok(sig.to_string())
    }

    /// Send a transaction signed by an arbitrary user (e.g. the user-signed
    /// `deposit`). Operator-submitted instructions use [`submit`] instead.
    pub async fn send_user_signed(
        &self,
        instructions: &[Instruction],
        user: &Keypair,
    ) -> anyhow::Result<String> {
        let blockhash = self.rpc.get_latest_blockhash().await.context("blockhash")?;
        let tx = Transaction::new_signed_with_payer(
            instructions,
            Some(&user.pubkey()),
            &[user],
            blockhash,
        );
        let sig = self
            .rpc
            .send_and_confirm_transaction(&tx)
            .await
            .context("send_and_confirm_transaction (user-signed)")?;
        Ok(sig.to_string())
    }

    /// Rebuild the canonical command message the user must sign for a bet.
    pub fn bet_command_message(
        &self,
        user: &Pubkey,
        market_id: u64,
        side: Side,
        amount: u64,
        nonce: u64,
        expiry: i64,
    ) -> Vec<u8> {
        build_command_message(CommandAction::Bet, user, market_id, Some(side), amount, nonce, expiry)
    }

    /// Rebuild the canonical command message the user must sign for a withdraw.
    pub fn withdraw_command_message(
        &self,
        user: &Pubkey,
        amount: u64,
        nonce: u64,
        expiry: i64,
    ) -> Vec<u8> {
        build_command_message(CommandAction::Withdraw, user, 0, None, amount, nonce, expiry)
    }

    // --- Instruction builders (operator is the on-chain signer/payer) ---

    pub fn initialize_ix(&self, admin: &Pubkey, fee_bps: u16) -> Instruction {
        let operator = self.operator.pubkey();
        Instruction {
            program_id: self.program_id,
            accounts: polana::accounts::Initialize {
                payer: operator,
                config: config_pda(&self.program_id),
                system_program: anchor_lang::system_program::ID,
            }
            .to_account_metas(None),
            data: polana::instruction::Initialize {
                operator,
                admin: *admin,
                fee_bps,
            }
            .data(),
        }
    }

    /// `deposit` is **user-signed** (the user transfers SOL into the vault, §4),
    /// so this is only built for the client to sign — never submitted by the
    /// operator. Used by the localnet e2e and the Phase 5 frontend deposit flow.
    pub fn deposit_ix(&self, user: &Pubkey, amount: u64) -> Instruction {
        Instruction {
            program_id: self.program_id,
            accounts: polana::accounts::Deposit {
                user: *user,
                user_balance: balance_pda(&self.program_id, user),
                vault: vault_pda(&self.program_id),
                system_program: anchor_lang::system_program::ID,
            }
            .to_account_metas(None),
            data: polana::instruction::Deposit { amount }.data(),
        }
    }

    pub fn create_market_ix(&self, market_id: u64, lock_ts: i64) -> Instruction {
        Instruction {
            program_id: self.program_id,
            accounts: polana::accounts::CreateMarket {
                admin: self.operator.pubkey(),
                config: config_pda(&self.program_id),
                market: market_pda(&self.program_id, market_id),
                system_program: anchor_lang::system_program::ID,
            }
            .to_account_metas(None),
            data: polana::instruction::CreateMarket { market_id, lock_ts }.data(),
        }
    }

    pub fn lock_market_ix(&self, market_id: u64) -> Instruction {
        Instruction {
            program_id: self.program_id,
            accounts: polana::accounts::LockMarket {
                authority: self.operator.pubkey(),
                config: config_pda(&self.program_id),
                market: market_pda(&self.program_id, market_id),
            }
            .to_account_metas(None),
            data: polana::instruction::LockMarket { market_id }.data(),
        }
    }

    pub fn resolve_market_ix(&self, market_id: u64, winning_side: Side) -> Instruction {
        Instruction {
            program_id: self.program_id,
            accounts: polana::accounts::ResolveMarket {
                admin: self.operator.pubkey(),
                config: config_pda(&self.program_id),
                market: market_pda(&self.program_id, market_id),
            }
            .to_account_metas(None),
            data: polana::instruction::ResolveMarket { market_id, winning_side }.data(),
        }
    }

    pub fn claim_ix(&self, user: &Pubkey, market_id: u64) -> Instruction {
        Instruction {
            program_id: self.program_id,
            accounts: polana::accounts::Claim {
                operator: self.operator.pubkey(),
                config: config_pda(&self.program_id),
                user: *user,
                market: market_pda(&self.program_id, market_id),
                position: position_pda(&self.program_id, market_id, user),
                user_balance: balance_pda(&self.program_id, user),
            }
            .to_account_metas(None),
            data: polana::instruction::Claim { market_id }.data(),
        }
    }

    /// Admin sweeps accrued protocol fees from the vault to `recipient`. The
    /// operator is the on-chain admin (see `ensure_initialized`), so it signs.
    pub fn collect_fees_ix(&self, recipient: &Pubkey, amount: u64) -> Instruction {
        Instruction {
            program_id: self.program_id,
            accounts: polana::accounts::CollectFees {
                admin: self.operator.pubkey(),
                config: config_pda(&self.program_id),
                vault: vault_pda(&self.program_id),
                recipient: *recipient,
                system_program: anchor_lang::system_program::ID,
            }
            .to_account_metas(None),
            data: polana::instruction::CollectFees { amount }.data(),
        }
    }

    /// `[ed25519_verify, place_bet]` — the user authorizes via the signed command.
    #[allow(clippy::too_many_arguments)]
    pub fn place_bet_ixs(
        &self,
        user: &Pubkey,
        market_id: u64,
        side: Side,
        amount: u64,
        nonce: u64,
        expiry: i64,
        signature: &[u8; 64],
    ) -> Vec<Instruction> {
        let message = self.bet_command_message(user, market_id, side, amount, nonce, expiry);
        let verify = ed25519_verify_ix(user, &message, signature);
        let place_bet = Instruction {
            program_id: self.program_id,
            accounts: polana::accounts::PlaceBet {
                operator: self.operator.pubkey(),
                config: config_pda(&self.program_id),
                user: *user,
                user_balance: balance_pda(&self.program_id, user),
                market: market_pda(&self.program_id, market_id),
                position: position_pda(&self.program_id, market_id, user),
                instructions: polana::INSTRUCTIONS_SYSVAR_ID,
                system_program: anchor_lang::system_program::ID,
            }
            .to_account_metas(None),
            data: polana::instruction::PlaceBet { market_id, side, amount, nonce, expiry }.data(),
        };
        vec![verify, place_bet]
    }

    /// `[ed25519_verify, withdraw]` — the user authorizes via the signed command.
    pub fn withdraw_ixs(
        &self,
        user: &Pubkey,
        amount: u64,
        nonce: u64,
        expiry: i64,
        signature: &[u8; 64],
    ) -> Vec<Instruction> {
        let message = self.withdraw_command_message(user, amount, nonce, expiry);
        let verify = ed25519_verify_ix(user, &message, signature);
        let withdraw = Instruction {
            program_id: self.program_id,
            accounts: polana::accounts::Withdraw {
                operator: self.operator.pubkey(),
                config: config_pda(&self.program_id),
                user: *user,
                user_balance: balance_pda(&self.program_id, user),
                vault: vault_pda(&self.program_id),
                instructions: polana::INSTRUCTIONS_SYSVAR_ID,
                system_program: anchor_lang::system_program::ID,
            }
            .to_account_metas(None),
            data: polana::instruction::Withdraw { amount, nonce, expiry }.data(),
        };
        vec![verify, withdraw]
    }

    /// Simulate, then send-and-confirm a tx signed by the operator. Returns the
    /// transaction signature (base58). Simulation failures abort before sending.
    pub async fn submit(&self, instructions: &[Instruction]) -> anyhow::Result<String> {
        let blockhash = self
            .rpc
            .get_latest_blockhash()
            .await
            .context("get_latest_blockhash")?;
        let tx = Transaction::new_signed_with_payer(
            instructions,
            Some(&self.operator.pubkey()),
            &[&self.operator],
            blockhash,
        );

        let sim = self
            .rpc
            .simulate_transaction(&tx)
            .await
            .context("simulate_transaction")?;
        if let Some(err) = sim.value.err {
            let logs = sim.value.logs.unwrap_or_default().join("\n");
            anyhow::bail!("simulation failed: {err:?}\n{logs}");
        }

        let sig = self
            .rpc
            .send_and_confirm_transaction(&tx)
            .await
            .context("send_and_confirm_transaction")?;
        Ok(sig.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ed25519_ix_has_expected_self_contained_layout() {
        let user = Pubkey::new_unique();
        let message = b"hello-command";
        let signature = [7u8; 64];
        let ix = ed25519_verify_ix(&user, message, &signature);

        assert_eq!(ix.program_id, polana::ED25519_PROGRAM_ID);
        assert!(ix.accounts.is_empty());
        let d = &ix.data;
        assert_eq!(d[0], 1, "one signature");
        // offsets put pubkey@16, sig@48, message@112
        assert_eq!(&d[16..48], user.as_ref());
        assert_eq!(&d[48..112], &signature);
        assert_eq!(&d[112..112 + message.len()], message);
    }

    #[test]
    fn pdas_are_deterministic() {
        let program_id = Pubkey::new_unique();
        let user = Pubkey::new_unique();
        assert_eq!(market_pda(&program_id, 1), market_pda(&program_id, 1));
        assert_ne!(market_pda(&program_id, 1), market_pda(&program_id, 2));
        assert_ne!(
            position_pda(&program_id, 1, &user),
            position_pda(&program_id, 2, &user)
        );
        assert_ne!(config_pda(&program_id), vault_pda(&program_id));
    }
}
