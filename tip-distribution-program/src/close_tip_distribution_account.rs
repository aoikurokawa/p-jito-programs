use jito_tip_core::{close_program_account, loader::load_signer};
use jito_tip_distribution_core::{
    config::Config, load_unchecked, tip_distribution_account::TipDistributionAccount,
};
use jito_tip_distribution_sdk::error::TipDistributionError;
use pinocchio::{
    error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    AccountView, Address,
};

/// Anyone can invoke this only after the [TipDistributionAccount] has expired.
/// This instruction will send any unclaimed funds to the designated `expired_funds_account`
/// before closing and returning the rent exempt funds to the validator.
pub fn process_close_tip_distribution_account(
    program_id: &Address,
    accounts: &mut [AccountView],
    epoch: u64,
) -> Result<(), ProgramError> {
    let [config_info, expired_funds_account_info, tip_distribution_account_info, validator_vote_account_info, signer] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let config = unsafe {
        Config::load(program_id, config_info, false)?;
        load_unchecked::<Config>(&config_info.borrow_unchecked()[8..])?
    };

    let tip_distribution_account = TipDistributionAccount::load(
        program_id,
        tip_distribution_account_info,
        validator_vote_account_info.address(),
        epoch,
        true,
    )?;

    load_signer(signer, true)?;

    if config
        .expired_funds_account
        .ne(expired_funds_account_info.address())
    {
        return Err(TipDistributionError::Unauthorized.into());
    }
    if !expired_funds_account_info.is_writable() || !validator_vote_account_info.is_writable() {
        return Err(ProgramError::InvalidAccountData);
    }

    if Clock::get()?.epoch <= tip_distribution_account.expires_at {
        return Err(TipDistributionError::PrematureCloseTipDistributionAccount.into());
    }

    let _expired_amount = TipDistributionAccount::claim_expired(
        tip_distribution_account_info,
        expired_funds_account_info,
    )?;

    tip_distribution_account.validate()?;

    // Return the rent-exempt lamports to the validator.
    unsafe {
        close_program_account(
            program_id,
            tip_distribution_account_info,
            validator_vote_account_info,
        )?;
    }

    Ok(())
}
