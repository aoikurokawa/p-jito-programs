use jito_tip_core::find_program_address;
use jito_tip_payment_sdk::error::TipPaymentError;
use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    sysvars::rent::Rent,
    AccountView, Address,
};
use pinocchio_system::instructions::CreateAccount;

#[derive(Debug, Default, Clone)]
pub struct TipPaymentAccount {}

impl TipPaymentAccount {
    /// Size of the account data: just the Anchor discriminator.
    pub const SIZE: usize = 8;

    /// Anchor account discriminator: `sha256("account:TipPaymentAccount")[..8]`.
    pub const DISCRIMINATOR: [u8; 8] = [201, 33, 244, 116, 224, 68, 97, 40];

    /// Initialize a [`TipPaymentAccount`]
    pub fn initialize(
        seeds: &[u8],
        program_id: &Address,
        account_info: &mut AccountView,
        payer: &AccountView,
        _system_program: &AccountView,
        rent: &Rent,
    ) -> Result<u8, ProgramError> {
        let space = Self::SIZE;

        // Validate PDA
        let (pubkey, bump) = find_program_address(&[seeds], program_id);
        if pubkey.ne(account_info.address()) {
            return Err(ProgramError::InvalidSeeds);
        }

        // This requirement simplifies the CPIs and checks required
        if account_info.lamports().ne(&0) {
            return Err(ProgramError::InvalidAccountData);
        }

        let required_lamports = rent.try_minimum_balance(space)?;

        let bindings = [bump];
        let signer_seeds = [Seed::from(seeds), Seed::from(&bindings)];
        let signers = [Signer::from(&signer_seeds)];
        CreateAccount {
            from: payer,
            to: account_info,
            lamports: required_lamports,
            space: space as u64,
            owner: program_id,
        }
        .invoke_signed(&signers)?;

        // Set the discriminator
        account_info.try_borrow_mut()?[..8].copy_from_slice(&Self::DISCRIMINATOR);

        Ok(bump)
    }

    /// Drains the tip accounts, leaves enough lamports for rent exemption.
    ///
    /// The accounts must be the tip payment PDAs. Tip payment accounts are never resized, so they all have [`Self::SIZE`] bytes of data and the same rent-exempt
    /// minimum.
    #[inline(always)]
    pub fn drain_accounts(
        rent: &Rent,
        accounts: &mut [&mut AccountView],
    ) -> Result<u64, ProgramError> {
        let rent_exempt_minimum = rent.try_minimum_balance(Self::SIZE)?;

        let mut total_tips: u64 = 0;
        for account in accounts {
            // Tips after rent exemption.
            let tips = account
                .lamports()
                .checked_sub(rent_exempt_minimum)
                .ok_or(TipPaymentError::ArithmeticError)?;
            account.set_lamports(rent_exempt_minimum);

            total_tips = total_tips
                .checked_add(tips)
                .ok_or(TipPaymentError::ArithmeticError)?;
        }

        Ok(total_tips)
    }
}
