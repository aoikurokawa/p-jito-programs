//! End-to-end tests that execute every tip-payment instruction against the SBF build.

use jito_tip_payment_core::{config::Config, tip_payment_account::TipPaymentAccount};
use jito_tip_payment_program::TIP_ACCOUNT_SEEDS;
use jito_tip_payment_sdk::{error::TipPaymentError, sdk};
use solana_account::Account;
use solana_instruction::{error::InstructionError, Instruction};
use solana_keypair::Keypair;
use solana_program_test::{ProgramTest, ProgramTestContext};
use solana_pubkey::Pubkey;
use solana_signer::Signer;
use solana_system_interface::instruction::transfer;
use solana_transaction::Transaction;
use solana_transaction_error::TransactionError;

const LAMPORTS_PER_SOL: u64 = 1_000_000_000;

/// The mainnet entry in `ALLOWED_BLOCK_BUILDERS` (the SBF build doesn't enable `testnet`).
const ALLOWED_BLOCK_BUILDER: &str = "GSyXx6WRm2o6Qu4RWxTH17swLZKpTKQdQTS2uGcus1NF";
const ALLOWED_BLOCK_BUILDER_COMMISSION: u64 = 3;

struct Env {
    context: ProgramTestContext,
    program_id: Pubkey,
    config: Pubkey,
    tip_accounts: [Pubkey; 8],
    initializer: Keypair,
}

/// pinocchio >= 0.10 reads only `lamports_per_byte` from the rent sysvar, which assumes the
/// exemption threshold has been folded in (SIMD-0194, active on mainnet). The test runtime still
/// uses `(3480, 2.0)`, so set the equivalent `(6960, 1.0)` to keep both calculations in agreement.
fn use_folded_rent_sysvar(context: &ProgramTestContext) {
    context.set_sysvar(&solana_program::rent::Rent {
        lamports_per_byte_year: 6960,
        exemption_threshold: 1.0,
        burn_percent: 50,
    });
}

async fn setup() -> Env {
    let program_id = Pubkey::new_from_array(jito_tip_payment_program::id().to_bytes());
    let initializer = Keypair::new();

    let mut program_test = ProgramTest::new("jito_tip_payment_program", program_id, None);
    program_test.prefer_bpf(true);
    program_test.add_account(
        initializer.pubkey(),
        Account {
            lamports: 10 * LAMPORTS_PER_SOL,
            ..Account::default()
        },
    );

    let context = program_test.start_with_context().await;
    use_folded_rent_sysvar(&context);

    let (config, _) = Pubkey::find_program_address(&[Config::SEED], &program_id);
    let tip_accounts =
        TIP_ACCOUNT_SEEDS.map(|seed| Pubkey::find_program_address(&[seed], &program_id).0);

    let mut env = Env {
        context,
        program_id,
        config,
        tip_accounts,
        initializer,
    };

    let initializer = env.initializer.insecure_clone();
    let t = env.tip_accounts;
    let ix = sdk::initialize_config(
        &env.program_id,
        &env.config,
        &t[0],
        &t[1],
        &t[2],
        &t[3],
        &t[4],
        &t[5],
        &t[6],
        &t[7],
        &initializer.pubkey(),
    );
    env.process(ix, &[&initializer]).await.unwrap();

    env
}

impl Env {
    async fn process(
        &mut self,
        ix: Instruction,
        signers: &[&Keypair],
    ) -> Result<(), TransactionError> {
        let blockhash = self.context.get_new_latest_blockhash().await.unwrap();
        let mut all_signers = vec![&self.context.payer];
        all_signers.extend_from_slice(signers);
        let tx = Transaction::new_signed_with_payer(
            &[ix],
            Some(&self.context.payer.pubkey()),
            &all_signers,
            blockhash,
        );
        self.context
            .banks_client
            .process_transaction(tx)
            .await
            .map_err(|e| e.unwrap())
    }

    async fn account(&mut self, address: &Pubkey) -> Option<Account> {
        self.context
            .banks_client
            .get_account(*address)
            .await
            .unwrap()
    }

    async fn lamports(&mut self, address: &Pubkey) -> u64 {
        self.account(address).await.map_or(0, |a| a.lamports)
    }

    async fn config(&mut self) -> Config {
        let account = self.account(&self.config.clone()).await.unwrap();
        assert_eq!(account.data.len(), Config::SIZE);
        assert_eq!(account.data[..8], Config::DISCRIMINATOR);
        unsafe { *(account.data[8..].as_ptr() as *const Config) }
    }

    /// Deposits `lamports` into every tip account.
    async fn tip(&mut self, lamports: u64) {
        for tip_account in self.tip_accounts {
            let ix = transfer(&self.context.payer.pubkey(), &tip_account, lamports);
            self.process(ix, &[]).await.unwrap();
        }
    }

    fn change_tip_receiver_ix(
        &self,
        old_tip_receiver: &Pubkey,
        new_tip_receiver: &Pubkey,
        block_builder: &Pubkey,
    ) -> Instruction {
        let t = self.tip_accounts;
        sdk::change_tip_receiver(
            &self.program_id,
            &self.config,
            old_tip_receiver,
            new_tip_receiver,
            block_builder,
            &t[0],
            &t[1],
            &t[2],
            &t[3],
            &t[4],
            &t[5],
            &t[6],
            &t[7],
            &self.context.payer.pubkey(),
        )
    }

    fn change_block_builder_ix(
        &self,
        tip_receiver: &Pubkey,
        old_block_builder: &Pubkey,
        new_block_builder: &Pubkey,
        commission: u64,
    ) -> Instruction {
        let t = self.tip_accounts;
        sdk::change_block_builder(
            &self.program_id,
            &self.config,
            tip_receiver,
            old_block_builder,
            new_block_builder,
            &t[0],
            &t[1],
            &t[2],
            &t[3],
            &t[4],
            &t[5],
            &t[6],
            &t[7],
            &self.context.payer.pubkey(),
            commission,
        )
    }
}

fn custom_error(error: TipPaymentError) -> TransactionError {
    TransactionError::InstructionError(0, InstructionError::Custom(error as u32))
}

#[tokio::test]
async fn initialize_config_success() {
    let mut env = setup().await;

    let config = env.config().await;
    let initializer = env.initializer.pubkey();
    assert_eq!(config.tip_receiver.to_bytes(), initializer.to_bytes());
    assert_eq!(config.block_builder.to_bytes(), initializer.to_bytes());
    assert_eq!({ config.block_builder_commission_pct }, 0);

    let program_id = env.program_id;
    for tip_account in env.tip_accounts {
        let account = env.account(&tip_account).await.unwrap();
        assert_eq!(account.owner, program_id);
        assert_eq!(account.data, TipPaymentAccount::DISCRIMINATOR);
    }

    // Initialize can only run once.
    let initializer = env.initializer.insecure_clone();
    let t = env.tip_accounts;
    let ix = sdk::initialize_config(
        &env.program_id,
        &env.config,
        &t[0],
        &t[1],
        &t[2],
        &t[3],
        &t[4],
        &t[5],
        &t[6],
        &t[7],
        &initializer.pubkey(),
    );
    assert!(env.process(ix, &[&initializer]).await.is_err());
}

#[tokio::test]
async fn change_tip_receiver_pays_out_tips() {
    let mut env = setup().await;
    let old_tip_receiver = env.initializer.pubkey();
    let new_tip_receiver = Pubkey::new_unique();

    let tips_per_account = LAMPORTS_PER_SOL;
    env.tip(tips_per_account).await;

    let before = env.lamports(&old_tip_receiver).await;
    let ix = env.change_tip_receiver_ix(&old_tip_receiver, &new_tip_receiver, &old_tip_receiver);
    env.process(ix, &[]).await.unwrap();

    // Commission is 0%, so the old tip receiver gets everything.
    assert_eq!(
        env.lamports(&old_tip_receiver).await,
        before + 8 * tips_per_account
    );
    let rent = env.context.banks_client.get_rent().await.unwrap();
    for tip_account in env.tip_accounts {
        assert_eq!(
            env.lamports(&tip_account).await,
            rent.minimum_balance(TipPaymentAccount::SIZE)
        );
    }
    assert_eq!(
        env.config().await.tip_receiver.to_bytes(),
        new_tip_receiver.to_bytes()
    );
}

#[tokio::test]
async fn change_tip_receiver_rejects_wrong_old_receiver() {
    let mut env = setup().await;
    env.tip(LAMPORTS_PER_SOL).await;

    // Redirecting tips by passing an arbitrary "old" receiver must fail.
    let attacker = Pubkey::new_unique();
    let block_builder = env.initializer.pubkey();
    let ix = env.change_tip_receiver_ix(&attacker, &attacker, &block_builder);
    assert_eq!(
        env.process(ix, &[]).await.unwrap_err(),
        TransactionError::InstructionError(0, InstructionError::InvalidAccountData)
    );

    // Same for the block builder.
    let tip_receiver = env.initializer.pubkey();
    let ix = env.change_tip_receiver_ix(&tip_receiver, &attacker, &attacker);
    assert_eq!(
        env.process(ix, &[]).await.unwrap_err(),
        TransactionError::InstructionError(0, InstructionError::InvalidAccountData)
    );
}

#[tokio::test]
async fn change_ixs_reject_wrong_tip_accounts() {
    let mut env = setup().await;
    env.tip(LAMPORTS_PER_SOL).await;
    let tip_receiver = env.initializer.pubkey();
    let new_tip_receiver = Pubkey::new_unique();
    let block_builder = env.initializer.pubkey();
    let new_block_builder = jito_tip_payment_program::ALLOWED_BLOCK_BUILDERS[0];
    let new_block_builder = Pubkey::new_from_array(new_block_builder.0.to_bytes());

    // Tip accounts are accounts 4..12 of both instructions.
    let t = env.tip_accounts;
    let tamperings: [fn(&mut Instruction, &[Pubkey; 8]); 3] = [
        // Duplicate tip account, so the last tip account wouldn't be drained.
        |ix, t| ix.accounts[11].pubkey = t[0],
        // Tip accounts out of order.
        |ix, _| ix.accounts.swap(4, 5),
        // Not a tip account.
        |ix, _| ix.accounts[4].pubkey = Pubkey::new_unique(),
    ];
    for tamper in tamperings {
        let mut ix = env.change_tip_receiver_ix(&tip_receiver, &new_tip_receiver, &block_builder);
        tamper(&mut ix, &t);
        assert_eq!(
            env.process(ix, &[]).await.unwrap_err(),
            TransactionError::InstructionError(0, InstructionError::InvalidSeeds)
        );

        let mut ix =
            env.change_block_builder_ix(&tip_receiver, &block_builder, &new_block_builder, 3);
        tamper(&mut ix, &t);
        assert_eq!(
            env.process(ix, &[]).await.unwrap_err(),
            TransactionError::InstructionError(0, InstructionError::InvalidSeeds)
        );
    }

    // Nothing was drained.
    for tip_account in t {
        assert!(env.lamports(&tip_account).await >= LAMPORTS_PER_SOL);
    }
}

#[tokio::test]
async fn change_tip_receiver_rejects_program_and_sysvar() {
    let mut env = setup().await;
    let tip_receiver = env.initializer.pubkey();

    let program_id = env.program_id;
    let ix = env.change_tip_receiver_ix(&tip_receiver, &program_id, &tip_receiver);
    assert_eq!(
        env.process(ix, &[]).await.unwrap_err(),
        custom_error(TipPaymentError::InvalidTipReceiver)
    );

    let clock_sysvar = Pubkey::new_from_array(solana_program::sysvar::clock::id().to_bytes());
    let ix = env.change_tip_receiver_ix(&tip_receiver, &clock_sysvar, &tip_receiver);
    assert_eq!(
        env.process(ix, &[]).await.unwrap_err(),
        custom_error(TipPaymentError::InvalidTipReceiver)
    );
}

#[tokio::test]
async fn change_block_builder_enforces_allowlist() {
    let mut env = setup().await;
    let tip_receiver = env.initializer.pubkey();
    let allowed: Pubkey = ALLOWED_BLOCK_BUILDER.parse().unwrap();

    // Not on the allowlist.
    let ix = env.change_block_builder_ix(
        &tip_receiver,
        &tip_receiver,
        &Pubkey::new_unique(),
        ALLOWED_BLOCK_BUILDER_COMMISSION,
    );
    assert_eq!(
        env.process(ix, &[]).await.unwrap_err(),
        custom_error(TipPaymentError::InvalidBlockBuilder)
    );

    // On the allowlist with the wrong commission.
    let ix = env.change_block_builder_ix(&tip_receiver, &tip_receiver, &allowed, 10);
    assert_eq!(
        env.process(ix, &[]).await.unwrap_err(),
        custom_error(TipPaymentError::InvalidFee)
    );

    // Commission over 100%.
    let ix = env.change_block_builder_ix(&tip_receiver, &tip_receiver, &allowed, 101);
    assert_eq!(
        env.process(ix, &[]).await.unwrap_err(),
        custom_error(TipPaymentError::InvalidFee)
    );

    // Wrong current block builder.
    let ix = env.change_block_builder_ix(
        &tip_receiver,
        &Pubkey::new_unique(),
        &allowed,
        ALLOWED_BLOCK_BUILDER_COMMISSION,
    );
    assert_eq!(
        env.process(ix, &[]).await.unwrap_err(),
        TransactionError::InstructionError(0, InstructionError::InvalidAccountData)
    );
}

#[tokio::test]
async fn change_block_builder_then_split_tips() {
    let mut env = setup().await;
    let initializer = env.initializer.pubkey();
    let allowed: Pubkey = ALLOWED_BLOCK_BUILDER.parse().unwrap();

    let ix = env.change_block_builder_ix(
        &initializer,
        &initializer,
        &allowed,
        ALLOWED_BLOCK_BUILDER_COMMISSION,
    );
    env.process(ix, &[]).await.unwrap();

    let config = env.config().await;
    assert_eq!(config.block_builder.to_bytes(), allowed.to_bytes());
    assert_eq!(
        { config.block_builder_commission_pct },
        ALLOWED_BLOCK_BUILDER_COMMISSION
    );

    // Tips are now split between the tip receiver and the block builder.
    let tips_per_account = LAMPORTS_PER_SOL;
    env.tip(tips_per_account).await;
    let total = 8 * tips_per_account;
    let block_builder_fee = total * ALLOWED_BLOCK_BUILDER_COMMISSION / 100;

    let tip_receiver_before = env.lamports(&initializer).await;
    let ix = env.change_tip_receiver_ix(&initializer, &Pubkey::new_unique(), &allowed);
    env.process(ix, &[]).await.unwrap();

    assert_eq!(env.lamports(&allowed).await, block_builder_fee);
    assert_eq!(
        env.lamports(&initializer).await,
        tip_receiver_before + total - block_builder_fee
    );
}
