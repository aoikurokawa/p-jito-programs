//! Scratch smoke test: runs every instruction of both programs against a live cluster.
//!
//! Usage: cargo run -p jito-tip-cli --example testnet_smoke -- <phase1|phase2|phase3|status>
//!
//! Keys and state live in $SMOKE_DIR (default /tmp/jito-testnet). The payer is the default
//! Solana CLI keypair. `phase1` expects `node.json` and `vote.json` there, with the vote account
//! already created (identity = node).

use std::{fs, path::PathBuf, str::FromStr};

use anyhow::{anyhow, bail, ensure, Context, Result};
use borsh::BorshDeserialize;
use jito_tip_distribution_core::{
    claim_status::ClaimStatus, config::Config as DistConfig,
    merkle_root_upload_config::MerkleRootUploadConfig,
    tip_distribution_account::TipDistributionAccount,
};
use jito_tip_payment_core::config::Config as PayConfig;
use solana_client::rpc_client::RpcClient;
use solana_instruction::Instruction;
use solana_keypair::Keypair;
use solana_pubkey::Pubkey;
use solana_sdk::{
    commitment_config::CommitmentConfig,
    hash::hashv,
    signature::{read_keypair_file, write_keypair_file},
    system_instruction::transfer,
};
use solana_signer::Signer;
use solana_transaction::Transaction;

const URL: &str = "https://api.testnet.solana.com";
const PAYMENT_PROGRAM: &str = "HSN53QR9W7KZq9C9NycrHEi6ffFbTC69SMGUvHBSfLgD";
const DISTRIBUTION_PROGRAM: &str = "4KYHXpzdZWTDZfDVMSum5b6GNRd97X8nEgE8sRimgCU3";
const ALLOWED_BLOCK_BUILDER: &str = "GSyXx6WRm2o6Qu4RWxTH17swLZKpTKQdQTS2uGcus1NF";
const TIP_SEEDS: [&[u8]; 8] = [
    b"TIP_ACCOUNT_0",
    b"TIP_ACCOUNT_1",
    b"TIP_ACCOUNT_2",
    b"TIP_ACCOUNT_3",
    b"TIP_ACCOUNT_4",
    b"TIP_ACCOUNT_5",
    b"TIP_ACCOUNT_6",
    b"TIP_ACCOUNT_7",
];
const SOL: u64 = 1_000_000_000;
const CLAIM_AMOUNT: u64 = 20_000_000;

struct Ctx {
    rpc: RpcClient,
    payer: Keypair,
    dir: PathBuf,
    pay: Pubkey,
    dist: Pubkey,
}

impl Ctx {
    fn send(&self, label: &str, ixs: &[Instruction], signers: &[&Keypair]) -> Result<()> {
        let mut all: Vec<&Keypair> = vec![&self.payer];
        all.extend_from_slice(signers);
        let blockhash = self.rpc.get_latest_blockhash()?;
        let tx =
            Transaction::new_signed_with_payer(ixs, Some(&self.payer.pubkey()), &all, blockhash);
        match self.rpc.send_and_confirm_transaction(&tx) {
            Ok(sig) => {
                println!("  ok   {label}: {sig}");
                Ok(())
            }
            Err(e) => Err(anyhow!("{label} failed: {e}")),
        }
    }

    /// Sends a transaction that must fail.
    fn expect_fail(&self, label: &str, ixs: &[Instruction], signers: &[&Keypair]) -> Result<()> {
        let mut all: Vec<&Keypair> = vec![&self.payer];
        all.extend_from_slice(signers);
        let blockhash = self.rpc.get_latest_blockhash()?;
        let tx =
            Transaction::new_signed_with_payer(ixs, Some(&self.payer.pubkey()), &all, blockhash);
        match self.rpc.simulate_transaction(&tx)?.value.err {
            Some(err) => {
                println!("  ok   {label} rejected: {err:?}");
                Ok(())
            }
            None => bail!("{label} was expected to fail but succeeded"),
        }
    }

    fn key(&self, name: &str) -> Result<Keypair> {
        let path = self.dir.join(format!("{name}.json"));
        if !path.exists() {
            write_keypair_file(&Keypair::new(), &path).map_err(|e| anyhow!("{e}"))?;
        }
        read_keypair_file(&path).map_err(|e| anyhow!("{}: {e}", path.display()))
    }

    fn data(&self, address: &Pubkey) -> Result<Vec<u8>> {
        Ok(self.rpc.get_account(address)?.data)
    }

    fn exists(&self, address: &Pubkey) -> Result<bool> {
        Ok(self
            .rpc
            .get_account_with_commitment(address, CommitmentConfig::confirmed())?
            .value
            .is_some())
    }

    fn epoch(&self) -> Result<u64> {
        Ok(self.rpc.get_epoch_info()?.epoch)
    }

    fn save(&self, name: &str, value: u64) -> Result<()> {
        fs::write(self.dir.join(name), value.to_string())?;
        Ok(())
    }

    fn load(&self, name: &str) -> Result<u64> {
        Ok(fs::read_to_string(self.dir.join(name))
            .with_context(|| format!("missing {name}; run phase1 first"))?
            .trim()
            .parse()?)
    }

    fn pda(&self, program: &Pubkey, seeds: &[&[u8]]) -> (Pubkey, u8) {
        Pubkey::find_program_address(seeds, program)
    }

    fn tip_accounts(&self) -> [Pubkey; 8] {
        TIP_SEEDS.map(|s| self.pda(&self.pay, &[s]).0)
    }

    fn tda(&self, vote: &Pubkey, epoch: u64) -> (Pubkey, u8) {
        self.pda(
            &self.dist,
            &[
                TipDistributionAccount::SEED,
                vote.as_ref(),
                &epoch.to_le_bytes(),
            ],
        )
    }

    fn read_tda(&self, address: &Pubkey) -> Result<TipDistributionAccount> {
        let data = self.data(address)?;
        ensure!(&data[..8] == TipDistributionAccount::DISCRIMINATOR);
        Ok(TipDistributionAccount::deserialize(&mut &data[8..])?)
    }

    fn pay_config(&self) -> Result<PayConfig> {
        let data = self.data(&self.pda(&self.pay, &[PayConfig::SEED]).0)?;
        ensure!(data[..8] == PayConfig::DISCRIMINATOR);
        Ok(unsafe { *(data[8..].as_ptr() as *const PayConfig) })
    }
}

fn leaf(claimant: &Pubkey, amount: u64) -> [u8; 32] {
    let inner = hashv(&[claimant.as_ref(), &amount.to_le_bytes()]);
    hashv(&[&[0u8], inner.as_ref()]).to_bytes()
}

fn same(a: impl AsRef<[u8]>, b: &Pubkey) -> bool {
    a.as_ref() == b.as_ref()
}

fn payment(ctx: &Ctx) -> Result<()> {
    println!("tip-payment ({})", ctx.pay);
    let me = ctx.payer.pubkey();
    let config = ctx.pda(&ctx.pay, &[PayConfig::SEED]).0;
    let t = ctx.tip_accounts();

    let init = jito_tip_payment_sdk::sdk::initialize_config(
        &ctx.pay, &config, &t[0], &t[1], &t[2], &t[3], &t[4], &t[5], &t[6], &t[7], &me,
    );
    ctx.send("initialize", &[init.clone()], &[])?;
    let cfg = ctx.pay_config()?;
    ensure!(same(cfg.tip_receiver, &me) && same(cfg.block_builder, &me));
    ctx.expect_fail("initialize (second time)", &[init], &[])?;

    // Tips land in the tip accounts, then change_tip_receiver pays them to the old receiver.
    let deposits: Vec<_> = t.iter().map(|a| transfer(&me, a, SOL / 100)).collect();
    ctx.send("deposit 0.01 SOL into each tip account", &deposits, &[])?;

    let new_receiver = ctx.key("tip_receiver")?.pubkey();
    let attacker = Pubkey::new_unique();
    let change_tip_receiver = |old: &Pubkey, new: &Pubkey, builder: &Pubkey| {
        jito_tip_payment_sdk::sdk::change_tip_receiver(
            &ctx.pay, &config, old, new, builder, &t[0], &t[1], &t[2], &t[3], &t[4], &t[5], &t[6],
            &t[7], &me,
        )
    };
    ctx.expect_fail(
        "change_tip_receiver with wrong old receiver",
        &[change_tip_receiver(&attacker, &attacker, &me)],
        &[],
    )?;
    ctx.expect_fail(
        "change_tip_receiver to a program",
        &[change_tip_receiver(&me, &ctx.pay, &me)],
        &[],
    )?;

    let before = ctx.rpc.get_balance(&me)?;
    ctx.send(
        "change_tip_receiver",
        &[change_tip_receiver(&me, &new_receiver, &me)],
        &[],
    )?;
    let after = ctx.rpc.get_balance(&me)?;
    println!(
        "       old receiver received {} lamports of tips (minus tx fee)",
        after + 5_000 - before
    );
    ensure!(same(ctx.pay_config()?.tip_receiver, &new_receiver));

    let builder: Pubkey = ALLOWED_BLOCK_BUILDER.parse()?;
    let change_block_builder = |new: &Pubkey, commission: u64| {
        jito_tip_payment_sdk::sdk::change_block_builder(
            &ctx.pay,
            &config,
            &new_receiver,
            &me,
            new,
            &t[0],
            &t[1],
            &t[2],
            &t[3],
            &t[4],
            &t[5],
            &t[6],
            &t[7],
            &me,
            commission,
        )
    };
    ctx.expect_fail(
        "change_block_builder to non-allowlisted builder",
        &[change_block_builder(&attacker, 3)],
        &[],
    )?;
    ctx.expect_fail(
        "change_block_builder with wrong commission",
        &[change_block_builder(&builder, 10)],
        &[],
    )?;
    ctx.send(
        "change_block_builder",
        &[change_block_builder(&builder, 3)],
        &[],
    )?;
    let cfg = ctx.pay_config()?;
    ensure!(same(cfg.block_builder, &builder) && { cfg.block_builder_commission_pct } == 3);
    Ok(())
}

fn distribution_phase1(ctx: &Ctx) -> Result<()> {
    println!("tip-distribution ({})", ctx.dist);
    let me = ctx.payer.pubkey();
    let node = ctx.key("node")?;
    let vote = ctx.key("vote")?.pubkey();
    ensure!(ctx.exists(&vote)?, "vote account {vote} doesn't exist yet");
    let original = ctx.key("upload_original")?.pubkey();
    let override_authority = ctx.key("upload_override")?.pubkey();

    let (config, bump) = ctx.pda(&ctx.dist, &[DistConfig::SEED]);
    ctx.send(
        "initialize",
        &[jito_tip_distribution_sdk::sdk::initialize_config(
            &ctx.dist, &config, &me, &me, &me, 1, 10_000, bump,
        )],
        &[],
    )?;

    let attacker = ctx.key("attacker")?;
    ctx.send(
        "fund attacker and node",
        &[
            transfer(&me, &attacker.pubkey(), SOL / 100),
            transfer(&me, &node.pubkey(), SOL / 20),
        ],
        &[],
    )?;
    let update = |authority: &Pubkey, max_bps: u16| {
        jito_tip_distribution_sdk::sdk::update_config(
            &ctx.dist, &config, authority, &me, &me, 1, max_bps, bump,
        )
    };
    ctx.expect_fail(
        "update_config by non-authority",
        &[update(&attacker.pubkey(), 5_000)],
        &[&attacker],
    )?;
    ctx.send("update_config", &[update(&me, 5_000)], &[])?;
    let data = ctx.data(&config)?;
    let cfg = unsafe { &*(data[8..].as_ptr() as *const DistConfig) };
    ensure!(cfg.max_validator_commission_bps == 5_000);

    let mruc = ctx
        .pda(
            &ctx.dist,
            &[MerkleRootUploadConfig::ROOT_UPLOAD_CONFIG_SEED],
        )
        .0;
    ctx.send(
        "initialize_merkle_root_upload_config",
        &[
            jito_tip_distribution_sdk::sdk::initialize_merkle_root_upload_config(
                &ctx.dist,
                &config,
                &mruc,
                &me,
                &me,
                &Pubkey::new_unique(),
                &Pubkey::new_unique(),
            ),
        ],
        &[],
    )?;
    ctx.send(
        "update_merkle_root_upload_config",
        &[
            jito_tip_distribution_sdk::sdk::update_merkle_root_upload_config(
                &ctx.dist,
                &config,
                &mruc,
                &me,
                &override_authority,
                &original,
            ),
        ],
        &[],
    )?;

    let epoch = ctx.epoch()?;
    let (tda, tda_bump) = ctx.tda(&vote, epoch);
    let init_tda = |signer: &Pubkey| {
        jito_tip_distribution_sdk::sdk::initialize_tip_distribution_account(
            &ctx.dist, &config, &tda, &vote, signer, &original, 500, tda_bump,
        )
    };
    ctx.expect_fail(
        "initialize_tip_distribution_account by non-validator",
        &[init_tda(&attacker.pubkey())],
        &[&attacker],
    )?;
    ctx.send(
        "initialize_tip_distribution_account",
        &[init_tda(&node.pubkey())],
        &[&node],
    )?;
    ctx.save("tda_epoch", epoch)?;

    ctx.send(
        "migrate_tda_merkle_root_upload_authority",
        &[
            jito_tip_distribution_sdk::sdk::migrate_tda_merkle_root_upload_authority(
                &ctx.dist, &tda, &mruc,
            ),
        ],
        &[],
    )?;
    let account = ctx.read_tda(&tda)?;
    ensure!(same(
        account.merkle_root_upload_authority,
        &override_authority
    ));

    ctx.send(
        "deposit 0.05 SOL of tips into the TDA",
        &[transfer(&me, &tda, SOL / 20)],
        &[],
    )?;
    println!(
        "       TDA {tda} created in epoch {epoch}, expires after epoch {}",
        account.expires_at
    );
    Ok(())
}

fn distribution_phase2(ctx: &Ctx) -> Result<()> {
    let me = ctx.payer.pubkey();
    let vote = ctx.key("vote")?.pubkey();
    let upload_authority = ctx.key("upload_override")?;
    let claimant = ctx.key("claimant")?.pubkey();
    let created = ctx.load("tda_epoch")?;
    let epoch = ctx.epoch()?;
    ensure!(
        epoch == created + 1,
        "phase2 must run in epoch {} (now {epoch})",
        created + 1
    );

    let config = ctx.pda(&ctx.dist, &[DistConfig::SEED]).0;
    let (tda, _) = ctx.tda(&vote, created);
    ctx.send(
        "upload_merkle_root",
        &[jito_tip_distribution_sdk::sdk::upload_merkle_root(
            &ctx.dist,
            &config,
            &tda,
            &upload_authority.pubkey(),
            leaf(&claimant, CLAIM_AMOUNT),
            CLAIM_AMOUNT,
            1,
        )],
        &[&upload_authority],
    )?;

    let (claim_status, claim_bump) = ctx.pda(
        &ctx.dist,
        &[ClaimStatus::SEED, claimant.as_ref(), tda.as_ref()],
    );
    let claim = |amount: u64| {
        jito_tip_distribution_sdk::sdk::claim(
            &ctx.dist,
            &config,
            &tda,
            &upload_authority.pubkey(),
            &claim_status,
            &claimant,
            &me,
            claim_bump,
            amount,
            &[],
        )
    };
    ctx.expect_fail(
        "claim with an amount not in the merkle root",
        &[claim(CLAIM_AMOUNT + 1)],
        &[&upload_authority],
    )?;
    ctx.send("claim", &[claim(CLAIM_AMOUNT)], &[&upload_authority])?;
    ensure!(ctx.rpc.get_balance(&claimant)? == CLAIM_AMOUNT);
    let root = ctx.read_tda(&tda)?.merkle_root.unwrap();
    ensure!(root.total_funds_claimed == CLAIM_AMOUNT && root.num_nodes_claimed == 1);
    println!("       claimant {claimant} received {CLAIM_AMOUNT} lamports");
    ctx.expect_fail("claim twice", &[claim(CLAIM_AMOUNT)], &[&upload_authority])?;
    Ok(())
}

fn distribution_phase3(ctx: &Ctx) -> Result<()> {
    let me = ctx.payer.pubkey();
    let vote = ctx.key("vote")?.pubkey();
    let claimant = ctx.key("claimant")?.pubkey();
    let created = ctx.load("tda_epoch")?;
    let config = ctx.pda(&ctx.dist, &[DistConfig::SEED]).0;
    let (tda, _) = ctx.tda(&vote, created);
    let expires_at = ctx.read_tda(&tda)?.expires_at;
    let epoch = ctx.epoch()?;
    ensure!(
        epoch > expires_at,
        "phase3 must run after epoch {expires_at} (now {epoch})"
    );

    let claim_status = ctx
        .pda(
            &ctx.dist,
            &[ClaimStatus::SEED, claimant.as_ref(), tda.as_ref()],
        )
        .0;
    ctx.send(
        "close_claim_status",
        &[jito_tip_distribution_sdk::sdk::close_claim_status(
            &ctx.dist,
            &config,
            &claim_status,
            &me,
        )],
        &[],
    )?;
    ensure!(!ctx.exists(&claim_status)?);

    let vote_before = ctx.rpc.get_balance(&vote)?;
    ctx.send(
        "close_tip_distribution_account",
        &[
            jito_tip_distribution_sdk::sdk::close_tip_distribution_account(
                &ctx.dist, &config, &me, &tda, &vote, &me, created,
            ),
        ],
        &[],
    )?;
    ensure!(!ctx.exists(&tda)?);
    println!(
        "       vote account received {} lamports of TDA rent",
        ctx.rpc.get_balance(&vote)? - vote_before
    );
    Ok(())
}

fn main() -> Result<()> {
    let phase = std::env::args().nth(1).unwrap_or_default();
    let dir = PathBuf::from(
        std::env::var("SMOKE_DIR").unwrap_or_else(|_| "/tmp/jito-testnet".to_string()),
    );
    fs::create_dir_all(&dir)?;
    let home = std::env::var("HOME")?;
    let payer = read_keypair_file(format!("{home}/.config/solana/id.json"))
        .map_err(|e| anyhow!("payer keypair: {e}"))?;
    let ctx = Ctx {
        rpc: RpcClient::new_with_commitment(URL.to_string(), CommitmentConfig::confirmed()),
        payer,
        dir,
        pay: Pubkey::from_str(PAYMENT_PROGRAM)?,
        dist: Pubkey::from_str(DISTRIBUTION_PROGRAM)?,
    };
    println!("payer {} | epoch {}", ctx.payer.pubkey(), ctx.epoch()?);

    match phase.as_str() {
        "phase1" => {
            payment(&ctx)?;
            distribution_phase1(&ctx)
        }
        "phase2" => distribution_phase2(&ctx),
        "phase3" => distribution_phase3(&ctx),
        _ => bail!("usage: testnet_smoke <phase1|phase2|phase3>"),
    }
}
