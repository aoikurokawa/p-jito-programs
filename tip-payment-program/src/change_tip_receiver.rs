use jito_tip_payment_core::config::Config;
use jito_tip_payment_sdk::error::TipPaymentError;
use pinocchio::{
    error::ProgramError,
    sysvars::{rent::Rent, Sysvar},
    AccountView, Address,
};

use crate::{handle_payments, is_invalid_recipient, validate_tip_accounts};

/// Validator should invoke this instruction before executing any transactions that contain tips.
/// Validator should also ensure it calls it if there's a fork detected.
pub fn process_change_tip_receiver(
    program_id: &Address,
    accounts: &mut [AccountView],
) -> Result<(), ProgramError> {
    let [config_info, old_tip_receiver, new_tip_receiver, block_builder, tip_payment_account_0, tip_payment_account_1, tip_payment_account_2, tip_payment_account_3, tip_payment_account_4, tip_payment_account_5, tip_payment_account_6, tip_payment_account_7, signer] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !signer.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    let config = unsafe { Config::load_mut(program_id, config_info)? };

    if config.tip_receiver.ne(old_tip_receiver.address())
        || config.block_builder.ne(block_builder.address())
    {
        return Err(ProgramError::InvalidAccountData);
    }
    if !old_tip_receiver.is_writable() || !block_builder.is_writable() {
        return Err(ProgramError::InvalidAccountData);
    }

    if is_invalid_recipient(new_tip_receiver) {
        return Err(TipPaymentError::InvalidTipReceiver.into());
    }

    let tip_accounts = &mut [
        tip_payment_account_0,
        tip_payment_account_1,
        tip_payment_account_2,
        tip_payment_account_3,
        tip_payment_account_4,
        tip_payment_account_5,
        tip_payment_account_6,
        tip_payment_account_7,
    ];
    validate_tip_accounts(program_id, config, tip_accounts)?;

    let rent = Rent::get()?;
    handle_payments(
        &rent,
        tip_accounts,
        old_tip_receiver,
        block_builder,
        config.block_builder_commission_pct,
    )?;

    // set new funding account
    config.tip_receiver = *new_tip_receiver.address();

    Ok(())
}
