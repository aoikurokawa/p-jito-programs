use jito_tip_payment_core::config::Config;
use jito_tip_payment_sdk::error::TipPaymentError;
use pinocchio::{
    error::ProgramError,
    sysvars::{rent::Rent, Sysvar},
    AccountView, Address,
};

use crate::{handle_payments, is_invalid_recipient, validate_tip_accounts, ALLOWED_BLOCK_BUILDERS};

/// Changes the block builder.
///
/// The block builder takes a cut on tips transferred out by
/// this program. In order for the block builder to be changed, all previous tips must have been
/// drained.
pub fn process_change_block_builder(
    program_id: &Address,
    accounts: &mut [AccountView],
    block_builder_commission: u64,
) -> Result<(), ProgramError> {
    let [config_info, tip_receiver, old_block_builder, new_block_builder, tip_payment_account_0, tip_payment_account_1, tip_payment_account_2, tip_payment_account_3, tip_payment_account_4, tip_payment_account_5, tip_payment_account_6, tip_payment_account_7, signer] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !signer.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    if block_builder_commission > 100 {
        return Err(TipPaymentError::InvalidFee.into());
    }

    if is_invalid_recipient(new_block_builder) {
        return Err(TipPaymentError::InvalidBlockBuilder.into());
    }

    let new_block_builder_address = *new_block_builder.address();
    if !ALLOWED_BLOCK_BUILDERS.contains(&(new_block_builder_address, block_builder_commission)) {
        if ALLOWED_BLOCK_BUILDERS
            .iter()
            .any(|(builder, _)| builder.eq(&new_block_builder_address))
        {
            return Err(TipPaymentError::InvalidFee.into());
        }
        return Err(TipPaymentError::InvalidBlockBuilder.into());
    }

    let config = unsafe { Config::load_mut(program_id, config_info)? };

    if config.tip_receiver.ne(tip_receiver.address())
        || config.block_builder.ne(old_block_builder.address())
    {
        return Err(ProgramError::InvalidAccountData);
    }
    if !tip_receiver.is_writable() || !old_block_builder.is_writable() {
        return Err(ProgramError::InvalidAccountData);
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
        tip_receiver,
        old_block_builder,
        // old block builder commission so new block builder can't rug the old one
        config.block_builder_commission_pct,
    )?;

    config.block_builder = new_block_builder_address;
    config.block_builder_commission_pct = block_builder_commission;

    Ok(())
}
