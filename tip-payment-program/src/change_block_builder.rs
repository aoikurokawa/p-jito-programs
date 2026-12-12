use jito_tip_payment_core::{config::Config, load_mut_unchecked};
use pinocchio::{
    error::ProgramError,
    sysvars::{rent::Rent, Sysvar},
    AccountView, Address,
};

use crate::handle_payments;

/// Changes the block builder.
///
/// The block builder takes a cut on tips transferred out by
/// this program. In order for the block builder to be changed, all previous tips must have been
/// drained.
pub fn process_change_block_builder(
    _program_id: &Address,
    accounts: &mut [AccountView],
    block_builder_commission: u64,
) -> Result<(), ProgramError> {
    let [config, tip_receiver, old_block_builder, new_block_builder, tip_payment_account_0, tip_payment_account_1, tip_payment_account_2, tip_payment_account_3, tip_payment_account_4, tip_payment_account_5, tip_payment_account_6, tip_payment_account_7, _signer] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let rent = Rent::get()?;

    // Create PDA signer seeds
    // let seeds = [
    //     Seed::from(b"vault"),
    //     Seed::from(self.accounts.owner.address().as_ref()),
    //     Seed::from(&self.accounts.bumps),
    // ];
    // let signers = [Signer::from(&seeds)];

    // Transfer all lamports from vault to owner
    // Transfer {
    //     from: self.accounts.vault,
    //     to: self.accounts.owner,
    //     lamports: self.accounts.vault.lamports(),
    // }
    // .invoke_signed(&signers)?;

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

    let config = unsafe { load_mut_unchecked::<Config>(config.borrow_unchecked_mut())? };

    unsafe {
        handle_payments(
            &rent,
            tip_accounts,
            tip_receiver,
            old_block_builder,
            config.block_builder_commission_pct,
        )?;
    }

    config.block_builder = *new_block_builder.address();
    config.block_builder_commission_pct = block_builder_commission;

    Ok(())
}
