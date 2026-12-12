use borsh::{BorshDeserialize, BorshSerialize};
use jito_tip_core::find_program_address;
use jito_tip_distribution_sdk::error::TipDistributionError;
use pinocchio::{
    error::ProgramError,
    sysvars::{rent::Rent, Sysvar},
    AccountView, Address,
};
use pinocchio_log::log;

use crate::{merkle_root::MerkleRoot, Transmutable};

/// The account that validators register as **tip_receiver** with the tip-payment program.
#[derive(Debug, Default, BorshSerialize, BorshDeserialize)]
pub struct TipDistributionAccount {
    /// The validator's vote account, also the recipient of remaining lamports after
    /// upon closing this account.
    pub validator_vote_account: Address,

    /// The only account authorized to upload a merkle-root for this account.
    pub merkle_root_upload_authority: Address,

    /// The merkle root used to verify user claims from this account.
    pub merkle_root: Option<MerkleRoot>,

    /// Epoch for which this account was created.  
    pub epoch_created_at: u64,

    /// The commission basis points this validator charges.
    pub validator_commission_bps: u16,

    /// The epoch (upto and including) that tip funds can be claimed.
    pub expires_at: u64,

    /// The bump used to generate this account
    pub bump: u8,
}

unsafe impl Transmutable for TipDistributionAccount {
    // header, fields, and InitBumps
    // const LEN: usize = 8 + core::mem::size_of::<Self>();
    const LEN: usize = 168;
}

impl TipDistributionAccount {
    pub const SEED: &'static [u8] = b"TIP_DISTRIBUTION_ACCOUNT";
    pub const DISCRIMINATOR: &'static [u8] = &[85, 64, 113, 198, 234, 94, 120, 123];

    #[inline(always)]
    pub fn new(
        validator_vote_account: Address,
        current_epoch: u64,
        validator_commission_bps: u16,
        merkle_root_upload_authority: Address,
        bump: u8,
        num_epochs_valid: u64,
    ) -> Result<Self, TipDistributionError> {
        let expires_at = current_epoch
            .checked_add(num_epochs_valid)
            .ok_or(TipDistributionError::ArithmeticError)?;

        Ok(Self {
            validator_vote_account,
            epoch_created_at: current_epoch,
            validator_commission_bps,
            merkle_root_upload_authority,
            merkle_root: None,
            expires_at,
            bump,
        })
    }

    #[inline(always)]
    pub fn validate(&self) -> Result<(), TipDistributionError> {
        let default_pubkey = Address::default();
        if self.validator_vote_account == default_pubkey
            || self.merkle_root_upload_authority == default_pubkey
        {
            return Err(TipDistributionError::AccountValidationFailure);
        }

        Ok(())
    }

    /// Moves all lamports above the rent-exempt minimum from `from` to `to`.
    #[inline(always)]
    pub fn claim_expired(
        from: &mut AccountView,
        to: &mut AccountView,
    ) -> Result<u64, ProgramError> {
        let rent = Rent::get()?;
        let min_rent_lamports = rent.try_minimum_balance(from.data_len())?;

        let amount = from
            .lamports()
            .checked_sub(min_rent_lamports)
            .ok_or(TipDistributionError::ArithmeticError)?;
        Self::transfer_lamports(from, to, amount)?;

        Ok(amount)
    }

    #[inline(always)]
    pub fn claim(
        from: &mut AccountView,
        to: &mut AccountView,
        amount: u64,
    ) -> Result<(), ProgramError> {
        Self::transfer_lamports(from, to, amount)
    }

    /// Moves lamports directly. `from` is owned by this program, so the System Program can't be
    /// used to debit it.
    #[inline(always)]
    fn transfer_lamports(
        from: &mut AccountView,
        to: &mut AccountView,
        amount: u64,
    ) -> Result<(), ProgramError> {
        // debit lamports
        let from_lamports = from
            .lamports()
            .checked_sub(amount)
            .ok_or(TipDistributionError::ArithmeticError)?;
        from.set_lamports(from_lamports);

        // credit lamports
        let to_lamports = to
            .lamports()
            .checked_add(amount)
            .ok_or(TipDistributionError::ArithmeticError)?;
        to.set_lamports(to_lamports);

        Ok(())
    }

    /// Validates the owner, discriminator and (optionally) writability of a
    /// [`TipDistributionAccount`] and deserializes it.
    ///
    /// The PDA is not checked: an account owned by this program with the
    /// `TipDistributionAccount` discriminator can only have been created by
    /// `initialize_tip_distribution_account`.
    pub fn try_from_account(
        program_id: &Address,
        account: &AccountView,
        expect_writable: bool,
    ) -> Result<Self, ProgramError> {
        if !account.owned_by(program_id) {
            log!("TipDistributionAccount has an invalid owner");
            return Err(ProgramError::InvalidAccountOwner);
        }
        if expect_writable && !account.is_writable() {
            log!("TipDistributionAccount is not writable");
            return Err(ProgramError::InvalidAccountData);
        }

        let data = account.try_borrow()?;
        if data.len() < 8 || data[0..8].ne(Self::DISCRIMINATOR) {
            log!("TipDistributionAccount discriminator is invalid");
            return Err(ProgramError::InvalidAccountData);
        }

        Self::deserialize(&mut &data[8..]).map_err(|_| ProgramError::InvalidAccountData)
    }

    /// Serializes `self` into the account data, after the discriminator.
    pub fn save(&self, account: &mut AccountView) -> Result<(), ProgramError> {
        let mut data = account.try_borrow_mut()?;
        let mut writer = data.get_mut(8..).ok_or(ProgramError::AccountDataTooSmall)?;
        self.serialize(&mut writer)
            .map_err(|_| ProgramError::AccountDataTooSmall)
    }

    /// Find the program address for the PDA
    #[inline(always)]
    pub fn find_program_address(
        program_id: &Address,
        validator_vote_account: &Address,
        epoch: u64,
    ) -> (Address, u8) {
        let epoch_bytes = epoch.to_le_bytes();
        let seeds = [
            b"TIP_DISTRIBUTION_ACCOUNT".as_slice(),
            validator_vote_account.as_ref(),
            epoch_bytes.as_ref(),
        ];

        find_program_address(&seeds, program_id)
    }

    /// Validates a [`TipDistributionAccount`] (see [`Self::try_from_account`]) and also checks
    /// that it's the PDA for `validator_vote_account` and `epoch`.
    #[inline(always)]
    pub fn load(
        program_id: &Address,
        tip_distribution_account: &AccountView,
        validator_vote_account: &Address,
        epoch: u64,
        expect_writable: bool,
    ) -> Result<Self, ProgramError> {
        let account =
            Self::try_from_account(program_id, tip_distribution_account, expect_writable)?;

        let expected_pubkey =
            Self::find_program_address(program_id, validator_vote_account, epoch).0;
        if tip_distribution_account.address().ne(&expected_pubkey) {
            log!("TipDistributionAccount is not at the correct PDA");
            return Err(ProgramError::InvalidSeeds);
        }

        Ok(account)
    }
}
