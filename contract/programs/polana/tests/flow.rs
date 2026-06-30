//! LiteSVM integration tests for the Polana program.
//!
//! Covers the happy path (deposit → bet both sides → lock → resolve → claim →
//! withdraw), the parimutuel payout math, the refund edge case (no winners), and
//! each command guard (bad / replayed / expired ed25519 command, unauthorized
//! operator). Run `anchor build` first — these load `target/deploy/polana.so`.

use anchor_lang::prelude::{Clock, Pubkey};
use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::{AccountDeserialize, InstructionData, ToAccountMetas};
use litesvm::types::TransactionResult;
use litesvm::LiteSVM;
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;

use polana::command::{build_command_message, CommandAction};
use polana::state::{Config, Market, MarketStatus, Side, UserBalance};

const SOL: u64 = 1_000_000_000;
const NOW: i64 = 1_700_000_000;
const FUTURE: i64 = 1_900_000_000;
const PAST: i64 = 1_600_000_000;

// ---------------------------------------------------------------------------
// PDA helpers
// ---------------------------------------------------------------------------

fn pda(seeds: &[&[u8]]) -> Pubkey {
    Pubkey::find_program_address(seeds, &polana::ID).0
}
fn config_pda() -> Pubkey {
    pda(&[polana::CONFIG_SEED])
}
fn vault_pda() -> Pubkey {
    pda(&[polana::VAULT_SEED])
}
fn market_pda(id: u64) -> Pubkey {
    pda(&[polana::MARKET_SEED, &id.to_le_bytes()])
}
fn balance_pda(user: &Pubkey) -> Pubkey {
    pda(&[polana::BALANCE_SEED, user.as_ref()])
}
fn position_pda(id: u64, user: &Pubkey) -> Pubkey {
    pda(&[polana::POSITION_SEED, &id.to_le_bytes(), user.as_ref()])
}

// ---------------------------------------------------------------------------
// Transaction helpers
// ---------------------------------------------------------------------------

fn send(svm: &mut LiteSVM, payer: &Keypair, ixs: &[Instruction], signers: &[&Keypair]) -> TransactionResult {
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(ixs, Some(&payer.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap();
    svm.send_transaction(tx)
}

/// Send and expect success, printing program logs on failure.
fn ok(svm: &mut LiteSVM, payer: &Keypair, ixs: &[Instruction], signers: &[&Keypair]) {
    if let Err(e) = send(svm, payer, ixs, signers) {
        panic!("expected success but tx failed: {:?}\nlogs:\n{}", e.err, e.meta.logs.join("\n"));
    }
}

/// Send, expect failure, and assert the logs mention `needle` (an error variant).
fn err_contains(svm: &mut LiteSVM, payer: &Keypair, ixs: &[Instruction], signers: &[&Keypair], needle: &str) {
    match send(svm, payer, ixs, signers) {
        Ok(_) => panic!("expected failure containing {needle:?} but tx succeeded"),
        Err(e) => {
            let logs = e.meta.logs.join("\n");
            assert!(logs.contains(needle), "expected {needle:?} in logs, got:\n{logs}");
        }
    }
}

/// Build the native ed25519 sig-verify instruction (standard self-contained
/// layout) for `signer` over `message` — mirrors what the backend attaches.
fn ed25519_ix(signer: &Keypair, message: &[u8]) -> Instruction {
    let pubkey = signer.pubkey().to_bytes();
    let signature = signer.sign_message(message);
    let sig_bytes: &[u8] = signature.as_ref();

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
    data.extend_from_slice(&pubkey);
    data.extend_from_slice(sig_bytes);
    data.extend_from_slice(message);

    Instruction::new_with_bytes(polana::ED25519_PROGRAM_ID, &data, vec![])
}

// ---------------------------------------------------------------------------
// Instruction builders
// ---------------------------------------------------------------------------

fn initialize_ix(payer: &Pubkey, operator: &Pubkey, admin: &Pubkey, fee_bps: u16) -> Instruction {
    Instruction {
        program_id: polana::ID,
        accounts: polana::accounts::Initialize {
            payer: *payer,
            config: config_pda(),
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
        data: polana::instruction::Initialize {
            operator: *operator,
            admin: *admin,
            fee_bps,
        }
        .data(),
    }
}

fn collect_fees_ix(admin: &Pubkey, recipient: &Pubkey, amount: u64) -> Instruction {
    Instruction {
        program_id: polana::ID,
        accounts: polana::accounts::CollectFees {
            admin: *admin,
            config: config_pda(),
            vault: vault_pda(),
            recipient: *recipient,
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
        data: polana::instruction::CollectFees { amount }.data(),
    }
}

fn create_market_ix(admin: &Pubkey, market_id: u64, lock_ts: i64) -> Instruction {
    Instruction {
        program_id: polana::ID,
        accounts: polana::accounts::CreateMarket {
            admin: *admin,
            config: config_pda(),
            market: market_pda(market_id),
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
        data: polana::instruction::CreateMarket { market_id, lock_ts }.data(),
    }
}

fn deposit_ix(user: &Pubkey, amount: u64) -> Instruction {
    Instruction {
        program_id: polana::ID,
        accounts: polana::accounts::Deposit {
            user: *user,
            user_balance: balance_pda(user),
            vault: vault_pda(),
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
        data: polana::instruction::Deposit { amount }.data(),
    }
}

fn place_bet_ix(
    operator: &Pubkey,
    user: &Pubkey,
    market_id: u64,
    side: Side,
    amount: u64,
    nonce: u64,
    expiry: i64,
) -> Instruction {
    Instruction {
        program_id: polana::ID,
        accounts: polana::accounts::PlaceBet {
            operator: *operator,
            config: config_pda(),
            user: *user,
            user_balance: balance_pda(user),
            market: market_pda(market_id),
            position: position_pda(market_id, user),
            instructions: polana::INSTRUCTIONS_SYSVAR_ID,
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
        data: polana::instruction::PlaceBet {
            market_id,
            side,
            amount,
            nonce,
            expiry,
        }
        .data(),
    }
}

fn lock_ix(authority: &Pubkey, market_id: u64) -> Instruction {
    Instruction {
        program_id: polana::ID,
        accounts: polana::accounts::LockMarket {
            authority: *authority,
            config: config_pda(),
            market: market_pda(market_id),
        }
        .to_account_metas(None),
        data: polana::instruction::LockMarket { market_id }.data(),
    }
}

fn resolve_ix(admin: &Pubkey, market_id: u64, winning_side: Side) -> Instruction {
    Instruction {
        program_id: polana::ID,
        accounts: polana::accounts::ResolveMarket {
            admin: *admin,
            config: config_pda(),
            market: market_pda(market_id),
        }
        .to_account_metas(None),
        data: polana::instruction::ResolveMarket { market_id, winning_side }.data(),
    }
}

fn claim_ix(operator: &Pubkey, user: &Pubkey, market_id: u64) -> Instruction {
    Instruction {
        program_id: polana::ID,
        accounts: polana::accounts::Claim {
            operator: *operator,
            config: config_pda(),
            user: *user,
            market: market_pda(market_id),
            position: position_pda(market_id, user),
            user_balance: balance_pda(user),
        }
        .to_account_metas(None),
        data: polana::instruction::Claim { market_id }.data(),
    }
}

fn withdraw_ix(operator: &Pubkey, user: &Pubkey, amount: u64, nonce: u64, expiry: i64) -> Instruction {
    Instruction {
        program_id: polana::ID,
        accounts: polana::accounts::Withdraw {
            operator: *operator,
            config: config_pda(),
            user: *user,
            user_balance: balance_pda(user),
            vault: vault_pda(),
            instructions: polana::INSTRUCTIONS_SYSVAR_ID,
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
        data: polana::instruction::Withdraw { amount, nonce, expiry }.data(),
    }
}

// ---------------------------------------------------------------------------
// Account readers
// ---------------------------------------------------------------------------

fn read_balance(svm: &LiteSVM, user: &Pubkey) -> UserBalance {
    let acc = svm.get_account(&balance_pda(user)).expect("balance account");
    UserBalance::try_deserialize(&mut acc.data.as_slice()).expect("deserialize UserBalance")
}
fn read_market(svm: &LiteSVM, market_id: u64) -> Market {
    let acc = svm.get_account(&market_pda(market_id)).expect("market account");
    Market::try_deserialize(&mut acc.data.as_slice()).expect("deserialize Market")
}
fn read_config(svm: &LiteSVM) -> Config {
    let acc = svm.get_account(&config_pda()).expect("config account");
    Config::try_deserialize(&mut acc.data.as_slice()).expect("deserialize Config")
}

fn vault_balance(svm: &LiteSVM) -> u64 {
    svm.get_account(&vault_pda()).map(|a| a.lamports).unwrap_or(0)
}
fn user_balance(svm: &LiteSVM, user: &Pubkey) -> u64 {
    svm.get_account(&balance_pda(user))
        .map(|a| UserBalance::try_deserialize(&mut a.data.as_slice()).unwrap().balance)
        .unwrap_or(0)
}
/// Lamports a market still owes: the live pool while open, the unsettled
/// remainder once resolved.
fn market_liability(svm: &LiteSVM, market_id: u64) -> u64 {
    let m = read_market(svm, market_id);
    match m.status {
        MarketStatus::Resolved => m.payout_remaining,
        _ => m.yes_pool + m.no_pool,
    }
}
/// The core safety invariant (CLAUDE.md §3): the vault holds exactly the sum of
/// everyone's unstaked balance, every market's outstanding liability, and the
/// accrued-but-uncollected protocol fees.
fn assert_invariant(svm: &LiteSVM, users: &[&Pubkey], markets: &[u64]) {
    let vault = vault_balance(svm);
    let balances: u64 = users.iter().map(|u| user_balance(svm, u)).sum();
    let liabilities: u64 = markets.iter().map(|m| market_liability(svm, *m)).sum();
    let fees = read_config(svm).fees_accrued;
    assert_eq!(
        vault,
        balances + liabilities + fees,
        "vault invariant broken: vault={vault} balances={balances} liabilities={liabilities} fees={fees}"
    );
}

// ---------------------------------------------------------------------------
// Test harness
// ---------------------------------------------------------------------------

struct Env {
    svm: LiteSVM,
    admin: Keypair,
    operator: Keypair,
}

fn setup() -> Env {
    setup_with_fee(0)
}

/// Same as [`setup`] but initializes `Config` with a non-zero protocol fee.
fn setup_with_fee(fee_bps: u16) -> Env {
    let mut svm = LiteSVM::new();
    svm.add_program(polana::ID, include_bytes!("../../../target/deploy/polana.so")).unwrap();

    // Pin a known wall clock so expiry/lock timestamps are deterministic.
    let mut clock: Clock = svm.get_sysvar();
    clock.unix_timestamp = NOW;
    svm.set_sysvar(&clock);

    let payer = Keypair::new();
    let admin = Keypair::new();
    let operator = Keypair::new();
    for kp in [&payer, &admin, &operator] {
        svm.airdrop(&kp.pubkey(), 100 * SOL).unwrap();
    }

    let payer_pk = payer.pubkey();
    let ix = initialize_ix(&payer_pk, &operator.pubkey(), &admin.pubkey(), fee_bps);
    let p = payer.insecure_clone();
    ok(&mut svm, &p, &[ix], &[&p]);

    Env { svm, admin, operator }
}

/// Fund a fresh user and deposit `amount` lamports into their balance.
fn new_funded_user(env: &mut Env, amount: u64) -> Keypair {
    let user = Keypair::new();
    env.svm.airdrop(&user.pubkey(), amount + 10 * SOL).unwrap();
    let ix = deposit_ix(&user.pubkey(), amount);
    let u = user.insecure_clone();
    ok(&mut env.svm, &u, &[ix], &[&u]);
    user
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn happy_path_two_sided_market() {
    let mut env = setup();
    let market_id = 1;
    let admin = env.admin.insecure_clone();
    let operator = env.operator.insecure_clone();

    ok(&mut env.svm, &admin, &[create_market_ix(&admin.pubkey(), market_id, FUTURE)], &[&admin]);

    // alice bets 3 SOL YES, bob bets 1 SOL NO.
    let alice = new_funded_user(&mut env, 3 * SOL);
    let bob = new_funded_user(&mut env, 1 * SOL);

    for (user, side, amount) in [(&alice, Side::Yes, 3 * SOL), (&bob, Side::No, 1 * SOL)] {
        let msg = build_command_message(CommandAction::Bet, &user.pubkey(), market_id, Some(side), amount, 0, FUTURE);
        let ixs = [
            ed25519_ix(user, &msg),
            place_bet_ix(&operator.pubkey(), &user.pubkey(), market_id, side, amount, 0, FUTURE),
        ];
        ok(&mut env.svm, &operator, &ixs, &[&operator]);
    }

    let market = read_market(&env.svm, market_id);
    assert_eq!(market.yes_pool, 3 * SOL);
    assert_eq!(market.no_pool, 1 * SOL);
    assert_eq!(market.total_bettors, 2);
    assert_eq!(read_balance(&env.svm, &alice.pubkey()).balance, 0);
    assert_eq!(read_balance(&env.svm, &alice.pubkey()).nonce, 1);

    // lock + resolve YES.
    ok(&mut env.svm, &admin, &[lock_ix(&admin.pubkey(), market_id)], &[&admin]);
    assert_eq!(read_market(&env.svm, market_id).status, MarketStatus::Locked);
    ok(&mut env.svm, &admin, &[resolve_ix(&admin.pubkey(), market_id, Side::Yes)], &[&admin]);
    assert_eq!(read_market(&env.svm, market_id).status, MarketStatus::Resolved);

    // Liability snapshot at resolve = whole pool.
    assert_eq!(read_market(&env.svm, market_id).payout_remaining, 4 * SOL);

    // claim: alice (winner) gets the whole 4 SOL pool and her Position is closed.
    let op_before = env.svm.get_account(&operator.pubkey()).unwrap().lamports;
    ok(&mut env.svm, &operator, &[claim_ix(&operator.pubkey(), &alice.pubkey(), market_id)], &[&operator]);
    assert_eq!(read_balance(&env.svm, &alice.pubkey()).balance, 4 * SOL);
    assert!(env.svm.get_account(&position_pda(market_id, &alice.pubkey())).is_none(), "position should be closed");
    // Operator got the position rent refunded (net of the claim tx fee).
    assert!(env.svm.get_account(&operator.pubkey()).unwrap().lamports > op_before - 100_000);
    // Whole liability settled to the sole winner.
    assert_eq!(read_market(&env.svm, market_id).payout_remaining, 0);

    // bob (loser) has nothing to claim → rejected, his Position is untouched.
    err_contains(
        &mut env.svm,
        &operator,
        &[claim_ix(&operator.pubkey(), &bob.pubkey(), market_id)],
        &[&operator],
        "NothingToClaim",
    );
    assert_eq!(read_balance(&env.svm, &bob.pubkey()).balance, 0);

    // double claim is rejected: alice's Position no longer exists.
    env.svm.expire_blockhash();
    assert!(
        send(&mut env.svm, &operator, &[claim_ix(&operator.pubkey(), &alice.pubkey(), market_id)], &[&operator]).is_err(),
        "re-claiming a closed position must fail"
    );

    // alice withdraws her 4 SOL (nonce is now 1 after the bet).
    let amount = 4 * SOL;
    let msg = build_command_message(CommandAction::Withdraw, &alice.pubkey(), 0, None, amount, 1, FUTURE);
    let ixs = [
        ed25519_ix(&alice, &msg),
        withdraw_ix(&operator.pubkey(), &alice.pubkey(), amount, 1, FUTURE),
    ];
    let vault_lamports = |svm: &LiteSVM| svm.get_account(&vault_pda()).map(|a| a.lamports).unwrap_or(0);
    let vault_before = vault_lamports(&env.svm);
    ok(&mut env.svm, &operator, &ixs, &[&operator]);
    assert_eq!(read_balance(&env.svm, &alice.pubkey()).balance, 0);
    // Vault is fully drained here (alice withdrew the entire pool) → account is
    // garbage-collected at 0 lamports, which is expected.
    let vault_after = vault_lamports(&env.svm);
    assert_eq!(vault_before - vault_after, amount);
}

#[test]
fn protocol_fee_taken_off_the_top_and_collected() {
    // 5% fee. alice 3 SOL YES, bob 1 SOL NO, pool = 4 SOL; resolve YES.
    // fee = 4 SOL * 500 / 10_000 = 0.2 SOL; distributable = 3.8 SOL to the sole winner.
    let mut env = setup_with_fee(500);
    let market_id = 10;
    let admin = env.admin.insecure_clone();
    let operator = env.operator.insecure_clone();
    ok(&mut env.svm, &admin, &[create_market_ix(&admin.pubkey(), market_id, FUTURE)], &[&admin]);

    let alice = new_funded_user(&mut env, 3 * SOL);
    let bob = new_funded_user(&mut env, 1 * SOL);
    let users = [&alice.pubkey(), &bob.pubkey()];
    let markets = [market_id];

    for (user, side, amount) in [(&alice, Side::Yes, 3 * SOL), (&bob, Side::No, 1 * SOL)] {
        let msg = build_command_message(CommandAction::Bet, &user.pubkey(), market_id, Some(side), amount, 0, FUTURE);
        ok(
            &mut env.svm,
            &operator,
            &[ed25519_ix(user, &msg), place_bet_ix(&operator.pubkey(), &user.pubkey(), market_id, side, amount, 0, FUTURE)],
            &[&operator],
        );
    }

    ok(&mut env.svm, &admin, &[lock_ix(&admin.pubkey(), market_id)], &[&admin]);
    ok(&mut env.svm, &admin, &[resolve_ix(&admin.pubkey(), market_id, Side::Yes)], &[&admin]);

    let fee = 4 * SOL * 500 / 10_000; // 0.2 SOL
    let distributable = 4 * SOL - fee;
    // Fee accrued at resolve; only the distributable pool is owed to claimers.
    assert_eq!(read_config(&env.svm).fees_accrued, fee);
    assert_eq!(read_market(&env.svm, market_id).payout_remaining, distributable);
    assert_invariant(&env.svm, &users, &markets); // pool → payout_remaining + fees

    // alice (sole winner) gets the distributable pool, not the full 4 SOL.
    ok(&mut env.svm, &operator, &[claim_ix(&operator.pubkey(), &alice.pubkey(), market_id)], &[&operator]);
    assert_eq!(read_balance(&env.svm, &alice.pubkey()).balance, distributable);
    assert_eq!(read_market(&env.svm, market_id).payout_remaining, 0);
    assert_invariant(&env.svm, &users, &markets);

    // Collecting more than accrued is rejected.
    let treasury = Keypair::new();
    env.svm.expire_blockhash();
    err_contains(
        &mut env.svm,
        &admin,
        &[collect_fees_ix(&admin.pubkey(), &treasury.pubkey(), fee + 1)],
        &[&admin],
        "InsufficientFees",
    );

    // A non-admin cannot collect fees.
    let imposter = Keypair::new();
    env.svm.airdrop(&imposter.pubkey(), 10 * SOL).unwrap();
    err_contains(
        &mut env.svm,
        &imposter,
        &[collect_fees_ix(&imposter.pubkey(), &treasury.pubkey(), fee)],
        &[&imposter],
        "Unauthorized",
    );

    // Admin sweeps the fee to the treasury; fees_accrued drops to 0.
    ok(&mut env.svm, &admin, &[collect_fees_ix(&admin.pubkey(), &treasury.pubkey(), fee)], &[&admin]);
    assert_eq!(env.svm.get_account(&treasury.pubkey()).unwrap().lamports, fee);
    assert_eq!(read_config(&env.svm).fees_accrued, 0);
    assert_invariant(&env.svm, &users, &markets);
}

#[test]
fn refund_when_no_winning_side() {
    // One-sided market: only YES has stake, admin resolves NO → everyone refunded.
    let mut env = setup();
    let market_id = 7;
    let admin = env.admin.insecure_clone();
    let operator = env.operator.insecure_clone();
    ok(&mut env.svm, &admin, &[create_market_ix(&admin.pubkey(), market_id, FUTURE)], &[&admin]);

    let alice = new_funded_user(&mut env, 2 * SOL);
    let msg = build_command_message(CommandAction::Bet, &alice.pubkey(), market_id, Some(Side::Yes), 2 * SOL, 0, FUTURE);
    ok(
        &mut env.svm,
        &operator,
        &[ed25519_ix(&alice, &msg), place_bet_ix(&operator.pubkey(), &alice.pubkey(), market_id, Side::Yes, 2 * SOL, 0, FUTURE)],
        &[&operator],
    );

    ok(&mut env.svm, &admin, &[lock_ix(&admin.pubkey(), market_id)], &[&admin]);
    ok(&mut env.svm, &admin, &[resolve_ix(&admin.pubkey(), market_id, Side::No)], &[&admin]);

    ok(&mut env.svm, &operator, &[claim_ix(&operator.pubkey(), &alice.pubkey(), market_id)], &[&operator]);
    // Refunded her own 2 SOL stake.
    assert_eq!(read_balance(&env.svm, &alice.pubkey()).balance, 2 * SOL);
}

#[test]
fn rejects_tampered_command() {
    let mut env = setup();
    let market_id = 2;
    let admin = env.admin.insecure_clone();
    let operator = env.operator.insecure_clone();
    ok(&mut env.svm, &admin, &[create_market_ix(&admin.pubkey(), market_id, FUTURE)], &[&admin]);
    let alice = new_funded_user(&mut env, 5 * SOL);

    // User signs for 2 SOL, operator tries to place 3 SOL → command mismatch.
    let signed = build_command_message(CommandAction::Bet, &alice.pubkey(), market_id, Some(Side::Yes), 2 * SOL, 0, FUTURE);
    let ixs = [
        ed25519_ix(&alice, &signed),
        place_bet_ix(&operator.pubkey(), &alice.pubkey(), market_id, Side::Yes, 3 * SOL, 0, FUTURE),
    ];
    err_contains(&mut env.svm, &operator, &ixs, &[&operator], "InvalidCommand");
}

#[test]
fn rejects_missing_ed25519_instruction() {
    let mut env = setup();
    let market_id = 3;
    let admin = env.admin.insecure_clone();
    let operator = env.operator.insecure_clone();
    ok(&mut env.svm, &admin, &[create_market_ix(&admin.pubkey(), market_id, FUTURE)], &[&admin]);
    let alice = new_funded_user(&mut env, 5 * SOL);

    // place_bet with no preceding ed25519 instruction.
    let ix = place_bet_ix(&operator.pubkey(), &alice.pubkey(), market_id, Side::Yes, 1 * SOL, 0, FUTURE);
    err_contains(&mut env.svm, &operator, &[ix], &[&operator], "MissingEd25519Instruction");
}

#[test]
fn rejects_replayed_command() {
    let mut env = setup();
    let market_id = 4;
    let admin = env.admin.insecure_clone();
    let operator = env.operator.insecure_clone();
    ok(&mut env.svm, &admin, &[create_market_ix(&admin.pubkey(), market_id, FUTURE)], &[&admin]);
    let alice = new_funded_user(&mut env, 5 * SOL);

    let msg = build_command_message(CommandAction::Bet, &alice.pubkey(), market_id, Some(Side::Yes), 1 * SOL, 0, FUTURE);
    let ixs = [
        ed25519_ix(&alice, &msg),
        place_bet_ix(&operator.pubkey(), &alice.pubkey(), market_id, Side::Yes, 1 * SOL, 0, FUTURE),
    ];
    ok(&mut env.svm, &operator, &ixs, &[&operator]);
    assert_eq!(read_balance(&env.svm, &alice.pubkey()).nonce, 1);

    // Replay the same nonce-0 command → rejected (nonce already consumed).
    env.svm.expire_blockhash();
    err_contains(&mut env.svm, &operator, &ixs, &[&operator], "InvalidNonce");
}

#[test]
fn rejects_expired_command() {
    let mut env = setup();
    let market_id = 5;
    let admin = env.admin.insecure_clone();
    let operator = env.operator.insecure_clone();
    ok(&mut env.svm, &admin, &[create_market_ix(&admin.pubkey(), market_id, FUTURE)], &[&admin]);
    let alice = new_funded_user(&mut env, 5 * SOL);

    let msg = build_command_message(CommandAction::Bet, &alice.pubkey(), market_id, Some(Side::Yes), 1 * SOL, 0, PAST);
    let ixs = [
        ed25519_ix(&alice, &msg),
        place_bet_ix(&operator.pubkey(), &alice.pubkey(), market_id, Side::Yes, 1 * SOL, 0, PAST),
    ];
    err_contains(&mut env.svm, &operator, &ixs, &[&operator], "CommandExpired");
}

#[test]
fn rejects_unauthorized_operator() {
    let mut env = setup();
    let market_id = 6;
    let admin = env.admin.insecure_clone();
    ok(&mut env.svm, &admin, &[create_market_ix(&admin.pubkey(), market_id, FUTURE)], &[&admin]);
    let alice = new_funded_user(&mut env, 5 * SOL);

    // A random keypair pretends to be the operator.
    let imposter = Keypair::new();
    env.svm.airdrop(&imposter.pubkey(), 10 * SOL).unwrap();
    let msg = build_command_message(CommandAction::Bet, &alice.pubkey(), market_id, Some(Side::Yes), 1 * SOL, 0, FUTURE);
    let ixs = [
        ed25519_ix(&alice, &msg),
        place_bet_ix(&imposter.pubkey(), &alice.pubkey(), market_id, Side::Yes, 1 * SOL, 0, FUTURE),
    ];
    err_contains(&mut env.svm, &imposter, &ixs, &[&imposter], "Unauthorized");
}

#[test]
fn rejects_bet_when_locked() {
    let mut env = setup();
    let market_id = 8;
    let admin = env.admin.insecure_clone();
    let operator = env.operator.insecure_clone();
    ok(&mut env.svm, &admin, &[create_market_ix(&admin.pubkey(), market_id, FUTURE)], &[&admin]);
    let alice = new_funded_user(&mut env, 5 * SOL);

    ok(&mut env.svm, &admin, &[lock_ix(&admin.pubkey(), market_id)], &[&admin]);

    let msg = build_command_message(CommandAction::Bet, &alice.pubkey(), market_id, Some(Side::Yes), 1 * SOL, 0, FUTURE);
    let ixs = [
        ed25519_ix(&alice, &msg),
        place_bet_ix(&operator.pubkey(), &alice.pubkey(), market_id, Side::Yes, 1 * SOL, 0, FUTURE),
    ];
    err_contains(&mut env.svm, &operator, &ixs, &[&operator], "MarketNotOpen");
}

#[test]
fn vault_invariant_holds_through_lifecycle() {
    // vault == Σ user balances + Σ market liabilities, asserted at every stage.
    let mut env = setup();
    let market_id = 9;
    let admin = env.admin.insecure_clone();
    let operator = env.operator.insecure_clone();
    ok(&mut env.svm, &admin, &[create_market_ix(&admin.pubkey(), market_id, FUTURE)], &[&admin]);

    let alice = new_funded_user(&mut env, 3 * SOL);
    let bob = new_funded_user(&mut env, 1 * SOL);
    let users = [&alice.pubkey(), &bob.pubkey()];
    let markets = [market_id];

    // After deposits, before betting: all funds sit as unstaked balances.
    assert_invariant(&env.svm, &users, &markets);

    for (user, side, amount) in [(&alice, Side::Yes, 3 * SOL), (&bob, Side::No, 1 * SOL)] {
        let msg = build_command_message(CommandAction::Bet, &user.pubkey(), market_id, Some(side), amount, 0, FUTURE);
        ok(
            &mut env.svm,
            &operator,
            &[ed25519_ix(user, &msg), place_bet_ix(&operator.pubkey(), &user.pubkey(), market_id, side, amount, 0, FUTURE)],
            &[&operator],
        );
    }
    assert_invariant(&env.svm, &users, &markets); // balances → pool

    ok(&mut env.svm, &admin, &[lock_ix(&admin.pubkey(), market_id)], &[&admin]);
    ok(&mut env.svm, &admin, &[resolve_ix(&admin.pubkey(), market_id, Side::Yes)], &[&admin]);
    assert_invariant(&env.svm, &users, &markets); // pool → payout_remaining

    ok(&mut env.svm, &operator, &[claim_ix(&operator.pubkey(), &alice.pubkey(), market_id)], &[&operator]);
    assert_invariant(&env.svm, &users, &markets); // payout_remaining → balance

    // Partial withdraw still balances the books.
    let amount = 1 * SOL;
    let msg = build_command_message(CommandAction::Withdraw, &alice.pubkey(), 0, None, amount, 1, FUTURE);
    ok(
        &mut env.svm,
        &operator,
        &[ed25519_ix(&alice, &msg), withdraw_ix(&operator.pubkey(), &alice.pubkey(), amount, 1, FUTURE)],
        &[&operator],
    );
    assert_invariant(&env.svm, &users, &markets);
    assert_eq!(read_balance(&env.svm, &alice.pubkey()).balance, 3 * SOL);
}
