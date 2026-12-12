use borsh::BorshSerialize;
use jito_tip_core::{
    create_account,
    loader::{load_signer, load_system_program},
    transmutable::Transmutable,
};
use jito_tip_distribution_core::{
    config::Config, load_unchecked, tip_distribution_account::TipDistributionAccount,
};
use jito_tip_distribution_sdk::error::TipDistributionError;
use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    sysvars::{clock::Clock, rent::Rent, Sysvar},
    AccountView, Address,
};
use pinocchio_log::log;
use vote_state::VoteState;

/// Initialize a new [TipDistributionAccount] associated with the given validator vote key
/// and current epoch.
pub fn process_initialize_tip_distribution_account(
    program_id: &Address,
    accounts: &mut [AccountView],
    merkle_root_upload_authority: Address,
    validator_commission_bps: u16,
    bump: u8,
) -> Result<(), ProgramError> {
    let [config_info, tip_distribution_account_info, validator_vote_account_info, signer_info, system_program_info] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    load_signer(signer_info, true)?;
    load_system_program(system_program_info)?;

    let cfg = unsafe {
        Config::load(program_id, config_info, false)?;
        load_unchecked::<Config>(&config_info.borrow_unchecked()[8..])?
    };

    if validator_commission_bps > cfg.max_validator_commission_bps {
        log!(
            "Validator commission BPS {} should be less than {}",
            validator_commission_bps,
            cfg.max_validator_commission_bps
        );
        return Err(TipDistributionError::MaxValidatorCommissionFeeBpsExceeded.into());
    }

    // Only the validator's node identity may create its tip distribution account.
    let validator_vote_account_node_pubkey =
        VoteState::deserialize_node_pubkey(validator_vote_account_info)?;
    if validator_vote_account_node_pubkey.ne(signer_info.address()) {
        return Err(TipDistributionError::Unauthorized.into());
    }

    let current_epoch = Clock::get()?.epoch;
    let rent = Rent::get()?;
    // let space = 8usize
    //     .checked_add(TipDistributionAccount::LEN)
    //     .ok_or(TipDistributionError::ArithmeticError)?;
    let space = TipDistributionAccount::LEN;

    let (tip_distribution_account_pubkey, tip_distribution_account_bump) =
        TipDistributionAccount::find_program_address(
            program_id,
            validator_vote_account_info.address(),
            current_epoch,
        );

    if tip_distribution_account_pubkey.ne(tip_distribution_account_info.address()) {
        log!("TipDistributionAccount account is not at the correct PDA");
        return Err(ProgramError::InvalidAccountData);
    }

    let tip_distribution_account_bump_slice = [tip_distribution_account_bump];

    // Create the seeds for the PDA
    let current_epoch_bytes = current_epoch.to_le_bytes();
    let tip_distribution_account_seeds = [
        Seed::from(b"TIP_DISTRIBUTION_ACCOUNT".as_slice()),
        Seed::from(validator_vote_account_info.address().as_ref()),
        Seed::from(current_epoch_bytes.as_slice()),
        Seed::from(tip_distribution_account_bump_slice.as_slice()),
    ];

    let signers = [Signer::from(tip_distribution_account_seeds.as_slice())];

    create_account(
        signer_info,
        tip_distribution_account_info,
        system_program_info,
        program_id,
        &rent,
        space as u64,
        &signers,
    )?;

    let tip_distribution_account = unsafe {
        let tip_distribution_account_data = tip_distribution_account_info.borrow_unchecked_mut();
        tip_distribution_account_data[0..8].copy_from_slice(TipDistributionAccount::DISCRIMINATOR);

        let account = TipDistributionAccount::new(
            *validator_vote_account_info.address(),
            current_epoch,
            validator_commission_bps,
            merkle_root_upload_authority,
            bump,
            cfg.num_epochs_valid,
        )?;
        let mut writer = &mut tip_distribution_account_data[8..];
        account
            .serialize(&mut writer)
            .map_err(|_e| ProgramError::BorshIoError)?;

        account
    };

    tip_distribution_account.validate()?;

    Ok(())
}
