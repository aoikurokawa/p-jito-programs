use jito_tip_core::{find_program_address, transmutable::Transmutable};
// Aliased so `shank` emits `publicKey` for these fields in the generated IDL.
use pinocchio::Address as Pubkey;
use pinocchio::{error::ProgramError, AccountView};
use shank::ShankAccount;

use crate::init_bumps::InitBumps;

/// Stores program config metadata.
///
/// The layout matches the Anchor (Borsh) layout of the original program, so the account data is
/// `[DISCRIMINATOR (8 bytes) | Config]` and the struct is packed (no padding).
#[derive(Clone, Copy, Debug, Default, ShankAccount)]
#[repr(C, packed)]
pub struct Config {
    /// The account claiming tips from the mev_payment accounts.
    pub tip_receiver: Pubkey,

    /// Block builder that receives a % of fees
    pub block_builder: Pubkey,

    /// The percentage of block builder commission
    pub block_builder_commission_pct: u64,

    /// Bumps used to derive PDAs
    pub bumps: InitBumps,
}

unsafe impl Transmutable for Config {
    const LEN: usize = core::mem::size_of::<Self>();
}

impl Config {
    /// Anchor account discriminator: `sha256("account:Config")[..8]`.
    pub const DISCRIMINATOR: [u8; 8] = [155, 12, 170, 224, 30, 250, 204, 130];

    /// Size of the account data, including the discriminator.
    pub const SIZE: usize = 8 + Self::LEN;

    pub const SEED: &'static [u8] = b"CONFIG_ACCOUNT";

    /// Initialize a [`Config`]
    pub fn new(
        tip_receiver: Pubkey,
        block_builder: Pubkey,
        block_builder_commission_pct: u64,
    ) -> Self {
        Self {
            tip_receiver,
            block_builder,
            block_builder_commission_pct,
            bumps: InitBumps::default(),
        }
    }

    pub const fn seeds() -> &'static [&'static [u8]] {
        &[Self::SEED]
    }

    /// Find the program address for the global configuration account
    ///
    /// # Arguments
    /// * `program_id` - The program ID
    /// # Returns
    /// * `Pubkey` - The program address
    /// * `u8` - The bump seed
    pub fn find_program_address(program_id: &Pubkey) -> (Pubkey, u8) {
        find_program_address(Self::seeds(), program_id)
    }

    /// Validates the config account (owner, discriminator, size and PDA) and returns a mutable
    /// reference to its data.
    ///
    /// # Safety
    ///
    /// The caller must ensure there are no other active borrows of the account data.
    pub unsafe fn load_mut<'a>(
        program_id: &Pubkey,
        account: &'a mut AccountView,
    ) -> Result<&'a mut Self, ProgramError> {
        if !account.owned_by(program_id) {
            return Err(ProgramError::InvalidAccountOwner);
        }
        if !account.is_writable() {
            return Err(ProgramError::InvalidAccountData);
        }

        let address = *account.address();
        let data = account.borrow_unchecked_mut();
        if data.len() < Self::SIZE || data[..8] != Self::DISCRIMINATOR {
            return Err(ProgramError::InvalidAccountData);
        }

        let config = &mut *(data[8..].as_mut_ptr() as *mut Self);
        let bump = config.bumps.config;
        if Pubkey::derive_address(&[Self::SEED], Some(bump), program_id) != address {
            return Err(ProgramError::InvalidSeeds);
        }

        Ok(config)
    }
}
