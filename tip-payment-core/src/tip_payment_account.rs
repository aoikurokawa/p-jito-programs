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

    /// Validates that `account` is the tip payment account derived from `seed` and `bump`, is
    /// owned by this program, is writable and has a valid discriminator.
    pub fn validate(
        program_id: &Address,
        account: &AccountView,
        seed: &[u8],
        bump: u8,
    ) -> Result<(), ProgramError> {
        if !account.owned_by(program_id) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        if !account.is_writable() {
            return Err(ProgramError::InvalidAccountData);
        }
        if Address::derive_address(&[seed], Some(bump), program_id).ne(account.address()) {
            return Err(ProgramError::InvalidSeeds);
        }
        let data = account.try_borrow()?;
        if data.len() < Self::SIZE || data[..8] != Self::DISCRIMINATOR {
            return Err(ProgramError::InvalidAccountData);
        }

        Ok(())
    }

    /// Drains the tip accounts, leaves enough lamports for rent exemption.
    #[inline(always)]
    pub fn drain_accounts(
        rent: &Rent,
        accounts: &mut [&mut AccountView],
    ) -> Result<u64, ProgramError> {
        let mut total_tips: u64 = 0;
        for a in accounts {
            total_tips = total_tips
                .checked_add(Self::drain_account(rent, a)?)
                .ok_or(TipPaymentError::ArithmeticError)?;
        }

        Ok(total_tips)
    }

    #[inline(always)]
    fn drain_account(rent: &Rent, account: &mut AccountView) -> Result<u64, ProgramError> {
        // Tips after rent exemption.
        let tips = account
            .lamports()
            .checked_sub(rent.try_minimum_balance(account.data_len())?)
            .ok_or(TipPaymentError::ArithmeticError)?;

        let new_lamports = account
            .lamports()
            .checked_sub(tips)
            .ok_or(TipPaymentError::ArithmeticError)?;
        account.set_lamports(new_lamports);

        Ok(tips)
    }
}
