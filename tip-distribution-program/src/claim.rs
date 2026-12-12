use jito_tip_core::{
    create_account,
    loader::{load_signer, load_system_program},
    transmutable::Transmutable,
};
use jito_tip_distribution_core::{
    claim_status::ClaimStatus, config::Config, load_mut_unchecked,
    tip_distribution_account::TipDistributionAccount,
};
use jito_tip_distribution_sdk::error::TipDistributionError;
use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    sysvars::{clock::Clock, rent::Rent, Sysvar},
    AccountView, Address,
};
use pinocchio_log::log;

use crate::verify;

/// Claims tokens from the [TipDistributionAccount].
pub fn process_claim(
    program_id: &Address,
    accounts: &mut [AccountView],
    bump: u8,
    amount: u64,
    proof: Vec<[u8; 32]>,
) -> Result<(), ProgramError> {
    let [config_info, tip_distribution_account_info, merkle_root_upload_authority_info, claim_status_info, claimant_info, payer_info, system_program_info] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    unsafe {
        Config::load(program_id, config_info, false)?;
    }

    let mut tip_distribution_account =
        TipDistributionAccount::try_from_account(program_id, tip_distribution_account_info, true)?;

    if tip_distribution_account
        .merkle_root_upload_authority
        .ne(merkle_root_upload_authority_info.address())
    {
        return Err(TipDistributionError::Unauthorized.into());
    }

    load_signer(merkle_root_upload_authority_info, false)?;
    load_signer(payer_info, true)?;
    load_system_program(system_program_info)?;
    if !claimant_info.is_writable() {
        return Err(ProgramError::InvalidAccountData);
    }

    let clock = Clock::get()?;
    if clock.epoch > tip_distribution_account.expires_at {
        return Err(TipDistributionError::ExpiredTipDistributionAccount.into());
    }

    // Create the claim status account. This fails if it already exists, which prevents the same
    // claimant from claiming twice from the same tip distribution account.
    let (claim_status_pubkey, claim_status_bump) = ClaimStatus::find_program_address(
        program_id,
        claimant_info.address(),
        tip_distribution_account_info.address(),
    );
    if claim_status_pubkey.ne(claim_status_info.address()) {
        log!("ClaimStatus account is not at the correct PDA");
        return Err(ProgramError::InvalidSeeds);
    }

    let claim_status_bump_slice = [claim_status_bump];
    let claim_status_seeds = [
        Seed::from(ClaimStatus::SEED),
        Seed::from(claimant_info.address().as_ref()),
        Seed::from(tip_distribution_account_info.address().as_ref()),
        Seed::from(claim_status_bump_slice.as_slice()),
    ];
    let signers = [Signer::from(claim_status_seeds.as_slice())];

    let space = 8usize
        .checked_add(ClaimStatus::LEN)
        .ok_or(TipDistributionError::ArithmeticError)?;
    create_account(
        payer_info,
        claim_status_info,
        system_program_info,
        program_id,
        &Rent::get()?,
        space as u64,
        &signers,
    )?;

    let merkle_root = tip_distribution_account
        .merkle_root
        .as_mut()
        .ok_or(TipDistributionError::RootNotUploaded)?;

    // Verify the merkle proof.
    let node = &solana_program::hash::hashv(&[
        &[0u8],
        &solana_program::hash::hashv(&[claimant_info.address().as_ref(), &amount.to_le_bytes()])
            .to_bytes(),
    ]);

    if !verify(proof, merkle_root.root, node.to_bytes()) {
        return Err(TipDistributionError::InvalidProof.into());
    }

    merkle_root.total_funds_claimed = merkle_root
        .total_funds_claimed
        .checked_add(amount)
        .ok_or(TipDistributionError::ArithmeticError)?;
    if merkle_root.total_funds_claimed > merkle_root.max_total_claim {
        return Err(TipDistributionError::ExceedsMaxClaim.into());
    }

    merkle_root.num_nodes_claimed = merkle_root
        .num_nodes_claimed
        .checked_add(1)
        .ok_or(TipDistributionError::ArithmeticError)?;
    if merkle_root.num_nodes_claimed > merkle_root.max_num_nodes {
        return Err(TipDistributionError::ExceedsMaxNumNodes.into());
    }

    TipDistributionAccount::claim(tip_distribution_account_info, claimant_info, amount)?;

    // Mark it claimed.
    let claim_status = unsafe {
        let data = claim_status_info.borrow_unchecked_mut();
        data[0..8].copy_from_slice(ClaimStatus::DISCRIMINATOR);
        load_mut_unchecked::<ClaimStatus>(&mut data[8..])?
    };
    claim_status.bump = bump;
    claim_status.amount = amount;
    claim_status.is_claimed = true;
    claim_status.slot_claimed_at = clock.slot;
    claim_status.claimant = *claimant_info.address();
    claim_status.claim_status_payer = *payer_info.address();
    claim_status.expires_at = tip_distribution_account.expires_at;

    tip_distribution_account.validate()?;
    tip_distribution_account.save(tip_distribution_account_info)?;

    Ok(())
}
