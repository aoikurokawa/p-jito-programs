use change_block_builder::process_change_block_builder;
use change_tip_receiver::process_change_tip_receiver;
use initialize::process_initialize;
use jito_tip_payment_core::{fees::Fees, tip_payment_account::TipPaymentAccount};
use jito_tip_payment_sdk::{error::TipPaymentError, instruction::JitoTipPaymentInstruction};
use pinocchio::{
    entrypoint, error::ProgramError, sysvars::rent::Rent, AccountView, Address, ProgramResult,
};
use pinocchio_log::log;
use solana_sdk_ids::{
    bpf_loader, bpf_loader_deprecated, bpf_loader_upgradeable, config, loader_v4, native_loader,
    secp256r1_program, sysvar,
};

mod change_block_builder;
mod change_tip_receiver;
mod initialize;

entrypoint!(process_instruction);
// nostd_panic_handler!();

// pinocchio::address::declare_id!("T1pyyaTNZsKv2WcRAB8oVnk93mLJw2XzjtVYqCsaHqt");
// const TIP_ACCOUNT_BUMPS: [u8; 8] = [255, 254, 255, 255, 252, 255, 252, 255];
pinocchio::address::declare_id!("HSN53QR9W7KZq9C9NycrHEi6ffFbTC69SMGUvHBSfLgD");

/// Bumps of the tip payment PDAs of [`ID`], used to derive [`TIP_ACCOUNTS`] at compile time.
///
/// Must be updated together with the program ID: the `tip_accounts_are_pdas` test checks them.
const TIP_ACCOUNT_BUMPS: [u8; 8] = [252, 255, 255, 255, 255, 255, 255, 249];

/// We've decided to hardcode the seeds, effectively meaning the following PDAs owned by this program are singleton.
///
/// This ensures that `initialize` can only be invoked once,
/// otherwise the tx would fail since the accounts would have
/// already been initialized on subsequent calls.
pub const CONFIG_ACCOUNT_SEED: &[u8] = b"CONFIG_ACCOUNT";
pub const TIP_ACCOUNT_SEED_0: &[u8] = b"TIP_ACCOUNT_0";
pub const TIP_ACCOUNT_SEED_1: &[u8] = b"TIP_ACCOUNT_1";
pub const TIP_ACCOUNT_SEED_2: &[u8] = b"TIP_ACCOUNT_2";
pub const TIP_ACCOUNT_SEED_3: &[u8] = b"TIP_ACCOUNT_3";
pub const TIP_ACCOUNT_SEED_4: &[u8] = b"TIP_ACCOUNT_4";
pub const TIP_ACCOUNT_SEED_5: &[u8] = b"TIP_ACCOUNT_5";
pub const TIP_ACCOUNT_SEED_6: &[u8] = b"TIP_ACCOUNT_6";
pub const TIP_ACCOUNT_SEED_7: &[u8] = b"TIP_ACCOUNT_7";

#[inline(always)]
pub fn process_instruction(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    if *program_id != id() {
        return Err(ProgramError::IncorrectProgramId);
    }

    let instruction = JitoTipPaymentInstruction::try_from_slice(instruction_data)?;

    // The hot instructions (called by validators every leader slot) don't log the instruction
    // name: each log costs ~100 CU.
    match instruction {
        JitoTipPaymentInstruction::Initialize => {
            log!("Instruction: InitializeConfig");
            process_initialize(program_id, accounts)
        }
        JitoTipPaymentInstruction::ChangeTipReceiver => {
            process_change_tip_receiver(program_id, accounts)
        }
        JitoTipPaymentInstruction::ChangeBlockBuilder {
            block_builder_commission,
        } => process_change_block_builder(program_id, accounts, block_builder_commission),
    }
}

/// Block builders that may be set via `change_block_builder`, with their required commission.
#[cfg(not(feature = "testnet"))]
pub const ALLOWED_BLOCK_BUILDERS: &[(Address, u64)] = &[
    // Jito block engine
    (
        Address::from_str_const("GSyXx6WRm2o6Qu4RWxTH17swLZKpTKQdQTS2uGcus1NF"),
        3,
    ),
];

/// Block builders that may be set via `change_block_builder`, with their required commission.
#[cfg(feature = "testnet")]
pub const ALLOWED_BLOCK_BUILDERS: &[(Address, u64)] = &[
    // Jito testnet block engine
    (
        Address::from_str_const("FJJycCDD55ZJ79nrYnhR8S89bbNdawUAoCzhUQZoApVk"),
        3,
    ),
];

pub const TIP_ACCOUNT_SEEDS: [&[u8]; 8] = [
    TIP_ACCOUNT_SEED_0,
    TIP_ACCOUNT_SEED_1,
    TIP_ACCOUNT_SEED_2,
    TIP_ACCOUNT_SEED_3,
    TIP_ACCOUNT_SEED_4,
    TIP_ACCOUNT_SEED_5,
    TIP_ACCOUNT_SEED_6,
    TIP_ACCOUNT_SEED_7,
];

/// The 8 tip payment PDAs, derived at compile time from [`TIP_ACCOUNT_SEEDS`] and
/// [`TIP_ACCOUNT_BUMPS`].
pub const TIP_ACCOUNTS: [Address; 8] = {
    let mut tip_accounts = [ID; 8];
    let mut i = 0;
    while i < 8 {
        tip_accounts[i] =
            Address::derive_address_const(&[TIP_ACCOUNT_SEEDS[i]], Some(TIP_ACCOUNT_BUMPS[i]), &ID);
        i += 1;
    }
    tip_accounts
};

/// Validates that the 8 tip payment accounts are the 8 tip payment PDAs, in order.
///
/// Comparing against the compile-time [`TIP_ACCOUNTS`] avoids re-deriving the PDAs (a SHA-256
/// each). Owner, writability and discriminator aren't checked:
/// - The PDAs are created by `initialize` in the same instruction as the config, which the
///   caller has already loaded, and the program never closes or reassigns them, so they are
///   owned by this program with the tip payment account discriminator.
/// - The runtime rejects the instruction if lamports of a read-only account change.
#[inline(always)]
fn validate_tip_accounts(tip_accounts: &[&mut AccountView; 8]) -> Result<(), ProgramError> {
    for (account, tip_account) in tip_accounts.iter().zip(TIP_ACCOUNTS.iter()) {
        if !eq(account.address(), tip_account) {
            return Err(ProgramError::InvalidSeeds);
        }
    }

    Ok(())
}

/// Returns a reference to the account's owner without copying it (`AccountView::owner` returns
/// a copy).
#[inline(always)]
fn owner(account: &AccountView) -> &Address {
    // SAFETY: `account_ptr` points to the runtime account, which outlives `account`.
    unsafe { &(*account.account_ptr()).owner }
}

/// Address comparison as 4 `u64` comparisons. `==` on `Address` compiles to a `sol_memcmp_`
/// syscall, which costs ~10 CU per call.
#[inline(always)]
fn eq(a: &Address, b: &Address) -> bool {
    pinocchio::address::address_eq(a, b)
}

const BPF_LOADER: Address = Address::new_from_array(bpf_loader::id().to_bytes());
const BPF_LOADER_DEPRECATED: Address =
    Address::new_from_array(bpf_loader_deprecated::id().to_bytes());
const BPF_LOADER_UPGRADEABLE: Address =
    Address::new_from_array(bpf_loader_upgradeable::id().to_bytes());
const LOADER_V4: Address = Address::new_from_array(loader_v4::id().to_bytes());
const NATIVE_LOADER: Address = Address::new_from_array(native_loader::id().to_bytes());
const SECP256R1_PROGRAM: Address = Address::new_from_array(secp256r1_program::id().to_bytes());
const SYSVAR: Address = Address::new_from_array(sysvar::id().to_bytes());
const CONFIG: Address = Address::new_from_array(config::id().to_bytes());

#[inline(always)]
fn is_program(account: &AccountView) -> bool {
    let owner = owner(account);
    let address = account.address();

    // note: SIMD-0162 will remove support for this flag: https://github.com/solana-foundation/solana-improvement-documents/blob/main/proposals/0162-remove-accounts-executable-flag-checks.md
    account.executable()
        || eq(owner, &BPF_LOADER)
        || eq(owner, &BPF_LOADER_DEPRECATED)
        || eq(owner, &BPF_LOADER_UPGRADEABLE)
        || eq(owner, &LOADER_V4)
        || eq(owner, &NATIVE_LOADER)
        || eq(address, &NATIVE_LOADER)
        // can remove once feature enable_secp256r1_precompile gets activated
        || eq(address, &SECP256R1_PROGRAM)
}

#[inline(always)]
fn is_sysvar(account: &AccountView) -> bool {
    eq(owner(account), &SYSVAR)
}

#[inline(always)]
fn is_config(account: &AccountView) -> bool {
    eq(owner(account), &CONFIG)
}

/// Returns `true` if `account` must not be used as a tip receiver or block builder.
#[inline(always)]
fn is_invalid_recipient(account: &AccountView) -> bool {
    is_program(account) || is_sysvar(account) || is_config(account)
}

/// Assumptions:
/// - The transfer_amount are "dangling" lamports and need to be transferred somewhere to have a balanced instruction.
/// - The receiver needs to remain rent exempt
#[inline(always)]
fn transfer_or_credit_tip_pda(
    rent: &Rent,
    receiver: &mut AccountView,
    transfer_amount: u64,
    tip_pda_fallback: &mut AccountView,
) -> Result<u64, ProgramError> {
    let balance_post_transfer = receiver
        .lamports()
        .checked_add(transfer_amount)
        .ok_or(TipPaymentError::ArithmeticError)?;

    // Ensure the transfer amount is greater than 0, the account is rent-exempt after the transfer, and
    // the transfer is not to a program
    let can_transfer = transfer_amount > 0
        && balance_post_transfer >= rent.try_minimum_balance(receiver.data_len())?
        // programs can't receive lamports until remove_accounts_executable_flag_checks is activated
        && !is_program(receiver);

    if can_transfer {
        receiver.set_lamports(balance_post_transfer);
        // Transfer {
        //     from:
        //     to:
        //     amount
        // }.invoke()?;
        Ok(transfer_amount)
    } else {
        // These lamports can't be left dangling
        let new_tip_pda_balance = tip_pda_fallback
            .lamports()
            .checked_add(transfer_amount)
            .ok_or(TipPaymentError::ArithmeticError)?;
        tip_pda_fallback.set_lamports(new_tip_pda_balance);
        Ok(0)
    }
}

/// Handles payment of the tips to the block builder and tip receiver
/// Assumptions:
/// - block_builder_commission_percent is a valid number (<= 100)
#[inline(always)]
fn handle_payments(
    rent: &Rent,
    tip_accounts: &mut [&mut AccountView],
    tip_receiver: &mut AccountView,
    block_builder: &mut AccountView,
    block_builder_commission_percent: u64,
) -> Result<(), ProgramError> {
    let total_tips = TipPaymentAccount::drain_accounts(rent, tip_accounts)?;

    let Fees {
        block_builder_fee_lamports,
        tip_receiver_fee_lamports,
    } = Fees::calculate(total_tips, block_builder_commission_percent)?;

    let amount_transferred_to_tip_receiver = if tip_receiver_fee_lamports > 0 {
        let amount_transferred_to_tip_receiver = transfer_or_credit_tip_pda(
            rent,
            tip_receiver,
            tip_receiver_fee_lamports,
            tip_accounts
                .first_mut()
                .ok_or(ProgramError::NotEnoughAccountKeys)?,
        )?;
        if amount_transferred_to_tip_receiver == 0 {
            log!(
                "WARN: did not transfer tip receiver lamports to {}",
                tip_receiver.address().as_array()
            );
        }
        amount_transferred_to_tip_receiver
    } else {
        0
    };

    let amount_transferred_to_block_builder = if block_builder_fee_lamports > 0 {
        let amount_transferred_to_block_builder = transfer_or_credit_tip_pda(
            rent,
            block_builder,
            block_builder_fee_lamports,
            tip_accounts
                .first_mut()
                .ok_or(ProgramError::NotEnoughAccountKeys)?,
        )?;
        if amount_transferred_to_block_builder == 0 {
            log!(
                "WARN: did not transfer block builder lamports to {}",
                block_builder.address().as_array()
            );
        }
        amount_transferred_to_block_builder
    } else {
        0
    };

    if amount_transferred_to_tip_receiver > 0 || amount_transferred_to_block_builder > 0 {
        let _tip_receiver = if amount_transferred_to_tip_receiver > 0 {
            tip_receiver.address()
        } else {
            &Address::default()
        };
        let _block_builder = if amount_transferred_to_block_builder > 0 {
            block_builder.address()
        } else {
            &Address::default()
        };

        // emit!(TipsClaimed {
        //     tip_receiver,
        //     tip_receiver_amount: amount_transferred_to_tip_receiver,
        //     block_builder,
        //     block_builder_amount: amount_transferred_to_block_builder,
        // });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use solana_pubkey::Pubkey;

    use super::*;

    #[test]
    fn tip_accounts_are_pdas() {
        let program_id = Pubkey::new_from_array(ID.to_bytes());
        for (seed, tip_account) in TIP_ACCOUNT_SEEDS.iter().zip(TIP_ACCOUNTS.iter()) {
            let (pda, _) = Pubkey::find_program_address(&[seed], &program_id);
            assert_eq!(
                pda.to_bytes(),
                tip_account.to_bytes(),
                "TIP_ACCOUNT_BUMPS doesn't match the program ID"
            );
        }
    }
}
