use jito_tip_core::close_program_account;
use jito_tip_distribution_core::{claim_status::ClaimStatus, config::Config, load_unchecked};
use jito_tip_distribution_sdk::error::TipDistributionError;
use pinocchio::{
    error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    AccountView, Address,
};

/// Anyone can invoke this only after the [ClaimStatus] has expired.
/// This instruction will return any rent back to `claim_status_payer` and close the account.
pub fn process_close_claim_status(
    program_id: &Address,
    accounts: &mut [AccountView],
) -> Result<(), ProgramError> {
    let [config_info, claim_status_info, claim_status_payer_info] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    unsafe {
        Config::load(program_id, config_info, false)?;
    }

    let claim_status = unsafe {
        ClaimStatus::load(program_id, claim_status_info, true)?;
        *load_unchecked::<ClaimStatus>(&claim_status_info.borrow_unchecked()[8..])?
    };

    if claim_status
        .claim_status_payer
        .ne(claim_status_payer_info.address())
    {
        return Err(ProgramError::InvalidAccountData);
    }
    if !claim_status_payer_info.is_writable() {
        return Err(ProgramError::InvalidAccountData);
    }

    // can only close after claim_status has expired to prevent draining.
    if Clock::get()?.epoch <= claim_status.expires_at {
        return Err(TipDistributionError::PrematureCloseClaimStatus.into());
    }

    unsafe {
        close_program_account(program_id, claim_status_info, claim_status_payer_info)?;
    }

    Ok(())
}
