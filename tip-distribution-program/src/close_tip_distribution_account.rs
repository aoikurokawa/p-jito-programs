use jito_tip_core::{close_program_account, loader::load_signer};
use jito_tip_distribution_core::{
    config::Config, load_mut_unchecked, tip_distribution_account::TipDistributionAccount,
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
) -> Result<(), ProgramError> {
    let [config_info, expired_funds_account_info, tip_distribution_account_info, validator_vote_account_info, signer] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let current_epoch = Clock::get()?.epoch;

    let config = unsafe {
        Config::load(program_id, config_info, false)?;
        load_mut_unchecked::<Config>(&mut config_info.borrow_unchecked_mut()[8..])?
    };

    // `AccountView` is a `Copy` handle to the runtime account; borrowing the data through a copy
    // keeps `tip_distribution_account_info` usable while the deserialized account is alive.
    let mut tip_distribution_account_view = *tip_distribution_account_info;
    let tip_distribution_account = unsafe {
        TipDistributionAccount::load(
            program_id,
            tip_distribution_account_info,
            validator_vote_account_info.address(),
            current_epoch,
            false,
        )?;
        load_mut_unchecked::<TipDistributionAccount>(
            &mut tip_distribution_account_view.borrow_unchecked_mut()[8..],
        )?
    };

    load_signer(signer, false)?;

    if config
        .expired_funds_account
        .ne(expired_funds_account_info.address())
    {
        return Err(TipDistributionError::Unauthorized.into());
    }

    if Clock::get()?.epoch <= tip_distribution_account.expires_at {
        return Err(TipDistributionError::PrematureCloseTipDistributionAccount.into());
    }

    let _expired_amount = TipDistributionAccount::claim_expired(
        tip_distribution_account_info,
        expired_funds_account_info,
    )?;

    tip_distribution_account.validate()?;

    unsafe {
        close_program_account(program_id, tip_distribution_account_info, signer)?;
    }

    Ok(())
}
