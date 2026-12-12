//! End-to-end tests that execute every tip-distribution instruction against the SBF build.

use borsh::BorshDeserialize;
use jito_tip_distribution_core::{
    claim_status::ClaimStatus, config::Config, merkle_root_upload_config::MerkleRootUploadConfig,
    tip_distribution_account::TipDistributionAccount,
};
use jito_tip_distribution_sdk::{error::TipDistributionError, sdk};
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
const NUM_EPOCHS_VALID: u64 = 3;
const MAX_VALIDATOR_COMMISSION_BPS: u16 = 10_000;

struct Env {
    context: ProgramTestContext,
    program_id: Pubkey,
    config: Pubkey,
    authority: Keypair,
    expired_funds_account: Pubkey,
    node: Keypair,
    vote_account: Pubkey,
}

fn program_id() -> Pubkey {
    Pubkey::new_from_array(jito_tip_distribution_program::id().to_bytes())
}

/// A vote account whose node pubkey is `node`. Only the enum tag and node pubkey are read.
fn vote_account_data(node: &Pubkey) -> Account {
    let mut data = vec![0u8; 3762];
    data[0..4].copy_from_slice(&2u32.to_le_bytes());
    data[4..36].copy_from_slice(node.as_ref());
    Account {
        lamports: LAMPORTS_PER_SOL,
        data,
        owner: Pubkey::new_from_array(solana_sdk_ids::vote::id().to_bytes()),
        executable: false,
        rent_epoch: 0,
    }
}

fn system_account(lamports: u64) -> Account {
    Account {
        lamports,
        data: vec![],
        owner: Pubkey::new_from_array(solana_sdk_ids::system_program::id().to_bytes()),
        executable: false,
        rent_epoch: 0,
    }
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
    let program_id = program_id();
    let authority = Keypair::new();
    let node = Keypair::new();
    let vote_account = Pubkey::new_unique();
    let expired_funds_account = Pubkey::new_unique();

    let mut program_test = ProgramTest::new("jito_tip_distribution_program", program_id, None);
    program_test.prefer_bpf(true);
    program_test.add_account(authority.pubkey(), system_account(10 * LAMPORTS_PER_SOL));
    program_test.add_account(node.pubkey(), system_account(10 * LAMPORTS_PER_SOL));
    program_test.add_account(vote_account, vote_account_data(&node.pubkey()));
    program_test.add_account(expired_funds_account, system_account(LAMPORTS_PER_SOL));

    let context = program_test.start_with_context().await;
    use_folded_rent_sysvar(&context);
    let (config, _) = Pubkey::find_program_address(&[Config::SEED], &program_id);

    Env {
        context,
        program_id,
        config,
        authority,
        expired_funds_account,
        node,
        vote_account,
    }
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

    async fn epoch(&mut self) -> u64 {
        self.context
            .banks_client
            .get_sysvar::<solana_program::clock::Clock>()
            .await
            .unwrap()
            .epoch
    }

    async fn warp_epochs(&mut self, epochs: u64) {
        let target = self.epoch().await + epochs;
        self.context.warp_to_epoch(target).unwrap();
    }

    async fn initialize_config(&mut self) {
        let (_, bump) = Pubkey::find_program_address(&[Config::SEED], &self.program_id);
        let authority = self.authority.insecure_clone();
        let ix = sdk::initialize_config(
            &self.program_id,
            &self.config,
            &authority.pubkey(),
            &authority.pubkey(),
            &self.expired_funds_account,
            NUM_EPOCHS_VALID,
            MAX_VALIDATOR_COMMISSION_BPS,
            bump,
        );
        self.process(ix, &[&authority]).await.unwrap();
    }

    fn tda_address(&self, epoch: u64) -> (Pubkey, u8) {
        Pubkey::find_program_address(
            &[
                TipDistributionAccount::SEED,
                self.vote_account.as_ref(),
                &epoch.to_le_bytes(),
            ],
            &self.program_id,
        )
    }

    async fn initialize_tda(&mut self, upload_authority: &Pubkey) -> (Pubkey, u64) {
        let epoch = self.epoch().await;
        let (tda, bump) = self.tda_address(epoch);
        let node = self.node.insecure_clone();
        let ix = sdk::initialize_tip_distribution_account(
            &self.program_id,
            &self.config,
            &tda,
            &self.vote_account,
            &node.pubkey(),
            upload_authority,
            500,
            bump,
        );
        self.process(ix, &[&node]).await.unwrap();
        (tda, epoch)
    }

    async fn tda(&mut self, address: &Pubkey) -> TipDistributionAccount {
        let account = self.account(address).await.unwrap();
        assert_eq!(&account.data[..8], TipDistributionAccount::DISCRIMINATOR);
        TipDistributionAccount::deserialize(&mut &account.data[8..]).unwrap()
    }

    async fn fund(&mut self, to: &Pubkey, lamports: u64) {
        let ix = transfer(&self.context.payer.pubkey(), to, lamports);
        self.process(ix, &[]).await.unwrap();
    }
}

fn custom_error(error: TipDistributionError) -> TransactionError {
    TransactionError::InstructionError(0, InstructionError::Custom(error as u32))
}

/// Leaf hash for a single-node merkle tree, which is also its root.
fn leaf(claimant: &Pubkey, amount: u64) -> [u8; 32] {
    let inner = solana_program::hash::hashv(&[claimant.as_ref(), &amount.to_le_bytes()]);
    solana_program::hash::hashv(&[&[0u8], inner.as_ref()]).to_bytes()
}

#[tokio::test]
async fn initialize_config_success() {
    let mut env = setup().await;
    env.initialize_config().await;

    let account = env.account(&env.config.clone()).await.unwrap();
    assert_eq!(account.owner, env.program_id);
    assert_eq!(&account.data[..8], Config::DISCRIMINATOR);

    let config = unsafe { &*(account.data[8..].as_ptr() as *const Config) };
    assert_eq!(
        config.authority.to_bytes(),
        env.authority.pubkey().to_bytes()
    );
    assert_eq!(
        config.expired_funds_account.to_bytes(),
        env.expired_funds_account.to_bytes()
    );
    assert_eq!(config.num_epochs_valid, NUM_EPOCHS_VALID);
    assert_eq!(
        config.max_validator_commission_bps,
        MAX_VALIDATOR_COMMISSION_BPS
    );
}

#[tokio::test]
async fn update_config_requires_authority() {
    let mut env = setup().await;
    env.initialize_config().await;

    let attacker = Keypair::new();
    env.fund(&attacker.pubkey(), LAMPORTS_PER_SOL).await;
    let ix = sdk::update_config(
        &env.program_id,
        &env.config,
        &attacker.pubkey(),
        &attacker.pubkey(),
        &attacker.pubkey(),
        NUM_EPOCHS_VALID,
        MAX_VALIDATOR_COMMISSION_BPS,
        0,
    );
    assert_eq!(
        env.process(ix, &[&attacker]).await.unwrap_err(),
        custom_error(TipDistributionError::Unauthorized)
    );

    let authority = env.authority.insecure_clone();
    let new_expired_funds_account = Pubkey::new_unique();
    let ix = sdk::update_config(
        &env.program_id,
        &env.config,
        &authority.pubkey(),
        &authority.pubkey(),
        &new_expired_funds_account,
        5,
        1_000,
        0,
    );
    env.process(ix, &[&authority]).await.unwrap();

    let account = env.account(&env.config.clone()).await.unwrap();
    let config = unsafe { &*(account.data[8..].as_ptr() as *const Config) };
    assert_eq!(
        config.expired_funds_account.to_bytes(),
        new_expired_funds_account.to_bytes()
    );
    assert_eq!(config.num_epochs_valid, 5);
    assert_eq!(config.max_validator_commission_bps, 1_000);
}

#[tokio::test]
async fn initialize_tip_distribution_account_requires_validator_node() {
    let mut env = setup().await;
    env.initialize_config().await;

    let attacker = Keypair::new();
    env.fund(&attacker.pubkey(), LAMPORTS_PER_SOL).await;
    let epoch = env.epoch().await;
    let (tda, bump) = env.tda_address(epoch);
    let ix = sdk::initialize_tip_distribution_account(
        &env.program_id,
        &env.config,
        &tda,
        &env.vote_account,
        &attacker.pubkey(),
        &attacker.pubkey(),
        500,
        bump,
    );
    assert_eq!(
        env.process(ix, &[&attacker]).await.unwrap_err(),
        custom_error(TipDistributionError::Unauthorized)
    );
}

#[tokio::test]
async fn tip_distribution_lifecycle() {
    let mut env = setup().await;
    env.initialize_config().await;

    let upload_authority = Keypair::new();
    let (tda, created_epoch) = env.initialize_tda(&upload_authority.pubkey()).await;

    let account = env.tda(&tda).await;
    assert_eq!(
        account.validator_vote_account.to_bytes(),
        env.vote_account.to_bytes()
    );
    assert_eq!(account.epoch_created_at, created_epoch);
    assert_eq!(account.expires_at, created_epoch + NUM_EPOCHS_VALID);
    assert!(account.merkle_root.is_none());

    // Tips accumulate in the TDA.
    let tips = 5 * LAMPORTS_PER_SOL;
    env.fund(&tda, tips).await;

    // Uploading in the creation epoch is too early.
    let claimant = Pubkey::new_unique();
    let amount = 2 * LAMPORTS_PER_SOL;
    let root = leaf(&claimant, amount);
    let upload = sdk::upload_merkle_root(
        &env.program_id,
        &env.config,
        &tda,
        &upload_authority.pubkey(),
        root,
        amount,
        1,
    );
    assert_eq!(
        env.process(upload.clone(), &[&upload_authority])
            .await
            .unwrap_err(),
        custom_error(TipDistributionError::PrematureMerkleRootUpload)
    );

    env.warp_epochs(1).await;
    env.process(upload, &[&upload_authority]).await.unwrap();
    let merkle_root = env.tda(&tda).await.merkle_root.unwrap();
    assert_eq!(merkle_root.root, root);
    assert_eq!(merkle_root.max_total_claim, amount);

    // Claim.
    let payer = Keypair::new();
    env.fund(&payer.pubkey(), LAMPORTS_PER_SOL).await;
    let (claim_status, claim_status_bump) = Pubkey::find_program_address(
        &[ClaimStatus::SEED, claimant.as_ref(), tda.as_ref()],
        &env.program_id,
    );
    let claim_ix = sdk::claim(
        &env.program_id,
        &env.config,
        &tda,
        &upload_authority.pubkey(),
        &claim_status,
        &claimant,
        &payer.pubkey(),
        claim_status_bump,
        amount,
        &[],
    );

    // A wrong amount doesn't match the merkle root.
    let bad_claim_ix = sdk::claim(
        &env.program_id,
        &env.config,
        &tda,
        &upload_authority.pubkey(),
        &claim_status,
        &claimant,
        &payer.pubkey(),
        claim_status_bump,
        amount + 1,
        &[],
    );
    assert_eq!(
        env.process(bad_claim_ix, &[&upload_authority, &payer])
            .await
            .unwrap_err(),
        custom_error(TipDistributionError::InvalidProof)
    );

    let tda_lamports_before = env.lamports(&tda).await;
    env.process(claim_ix.clone(), &[&upload_authority, &payer])
        .await
        .unwrap();
    assert_eq!(env.lamports(&claimant).await, amount);
    assert_eq!(env.lamports(&tda).await, tda_lamports_before - amount);

    let status_account = env.account(&claim_status).await.unwrap();
    assert_eq!(&status_account.data[..8], ClaimStatus::DISCRIMINATOR);
    let status = unsafe { *(status_account.data[8..].as_ptr() as *const ClaimStatus) };
    assert!(status.is_claimed);
    assert_eq!({ status.amount }, amount);
    assert_eq!(status.claimant.to_bytes(), claimant.to_bytes());
    assert_eq!(
        status.claim_status_payer.to_bytes(),
        payer.pubkey().to_bytes()
    );

    let merkle_root = env.tda(&tda).await.merkle_root.unwrap();
    assert_eq!(merkle_root.total_funds_claimed, amount);
    assert_eq!(merkle_root.num_nodes_claimed, 1);

    // Claiming twice fails because the claim status already exists.
    assert!(env
        .process(claim_ix, &[&upload_authority, &payer])
        .await
        .is_err());

    // Closing before expiry fails.
    let close_claim_status =
        sdk::close_claim_status(&env.program_id, &env.config, &claim_status, &payer.pubkey());
    assert_eq!(
        env.process(close_claim_status.clone(), &[])
            .await
            .unwrap_err(),
        custom_error(TipDistributionError::PrematureCloseClaimStatus)
    );
    let close_tda = sdk::close_tip_distribution_account(
        &env.program_id,
        &env.config,
        &env.expired_funds_account,
        &tda,
        &env.vote_account,
        &env.context.payer.pubkey(),
        created_epoch,
    );
    assert_eq!(
        env.process(close_tda.clone(), &[]).await.unwrap_err(),
        custom_error(TipDistributionError::PrematureCloseTipDistributionAccount)
    );

    env.warp_epochs(NUM_EPOCHS_VALID).await;

    // Close the claim status: rent goes back to the payer.
    let payer_before = env.lamports(&payer.pubkey()).await;
    let claim_status_lamports = env.lamports(&claim_status).await;
    env.process(close_claim_status, &[]).await.unwrap();
    assert!(env.account(&claim_status).await.is_none());
    assert_eq!(
        env.lamports(&payer.pubkey()).await,
        payer_before + claim_status_lamports
    );

    // Close the TDA: unclaimed tips go to the expired funds account, rent to the vote account.
    let tda_lamports = env.lamports(&tda).await;
    let tda_data_len = env.account(&tda).await.unwrap().data.len();
    let rent = env.context.banks_client.get_rent().await.unwrap();
    let tda_rent = rent.minimum_balance(tda_data_len);
    let expired_before = env.lamports(&env.expired_funds_account.clone()).await;
    let vote_before = env.lamports(&env.vote_account.clone()).await;

    env.process(close_tda, &[]).await.unwrap();

    assert!(env.account(&tda).await.is_none());
    assert_eq!(
        env.lamports(&env.expired_funds_account.clone()).await,
        expired_before + tda_lamports - tda_rent
    );
    assert_eq!(
        env.lamports(&env.vote_account.clone()).await,
        vote_before + tda_rent
    );
}

#[tokio::test]
async fn merkle_root_upload_config_and_migration() {
    let mut env = setup().await;
    env.initialize_config().await;

    let (merkle_root_upload_config, _) = Pubkey::find_program_address(
        &[MerkleRootUploadConfig::ROOT_UPLOAD_CONFIG_SEED],
        &env.program_id,
    );
    let original_authority = Pubkey::new_unique();
    let override_authority = Pubkey::new_unique();

    // Only the config authority can initialize it.
    let attacker = Keypair::new();
    env.fund(&attacker.pubkey(), LAMPORTS_PER_SOL).await;
    let ix = sdk::initialize_merkle_root_upload_config(
        &env.program_id,
        &env.config,
        &merkle_root_upload_config,
        &attacker.pubkey(),
        &attacker.pubkey(),
        &override_authority,
        &original_authority,
    );
    assert_eq!(
        env.process(ix, &[&attacker]).await.unwrap_err(),
        custom_error(TipDistributionError::Unauthorized)
    );

    let authority = env.authority.insecure_clone();
    let ix = sdk::initialize_merkle_root_upload_config(
        &env.program_id,
        &env.config,
        &merkle_root_upload_config,
        &authority.pubkey(),
        &authority.pubkey(),
        &Pubkey::new_unique(),
        &Pubkey::new_unique(),
    );
    env.process(ix, &[&authority]).await.unwrap();

    let ix = sdk::update_merkle_root_upload_config(
        &env.program_id,
        &env.config,
        &merkle_root_upload_config,
        &authority.pubkey(),
        &override_authority,
        &original_authority,
    );
    env.process(ix, &[&authority]).await.unwrap();

    let account = env.account(&merkle_root_upload_config).await.unwrap();
    assert_eq!(&account.data[..8], MerkleRootUploadConfig::DISCRIMINATOR);
    let upload_config = unsafe { &*(account.data[8..].as_ptr() as *const MerkleRootUploadConfig) };
    assert_eq!(
        upload_config.override_authority.to_bytes(),
        override_authority.to_bytes()
    );
    assert_eq!(
        upload_config.original_upload_authority.to_bytes(),
        original_authority.to_bytes()
    );

    // A TDA created with a different upload authority can't be migrated.
    let (tda, _) = env.initialize_tda(&Pubkey::new_unique()).await;
    let migrate = sdk::migrate_tda_merkle_root_upload_authority(
        &env.program_id,
        &tda,
        &merkle_root_upload_config,
    );
    assert_eq!(
        env.process(migrate, &[]).await.unwrap_err(),
        custom_error(TipDistributionError::InvalidTdaForMigration)
    );

    // A TDA created with the original authority is migrated to the override authority.
    env.warp_epochs(1).await;
    let (tda, _) = env.initialize_tda(&original_authority).await;
    let migrate = sdk::migrate_tda_merkle_root_upload_authority(
        &env.program_id,
        &tda,
        &merkle_root_upload_config,
    );
    env.process(migrate, &[]).await.unwrap();
    assert_eq!(
        env.tda(&tda).await.merkle_root_upload_authority.to_bytes(),
        override_authority.to_bytes()
    );
}
