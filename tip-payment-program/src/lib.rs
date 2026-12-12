use change_block_builder::process_change_block_builder;
use change_tip_receiver::process_change_tip_receiver;
use initialize::process_initialize;
use jito_tip_payment_core::{config::Config, fees::Fees, tip_payment_account::TipPaymentAccount};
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
pinocchio::address::declare_id!("HSN53QR9W7KZq9C9NycrHEi6ffFbTC69SMGUvHBSfLgD");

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

    match instruction {
        JitoTipPaymentInstruction::Initialize => {
            log!("Instruction: InitializeConfig");
            process_initialize(program_id, accounts)
        }
        JitoTipPaymentInstruction::ChangeTipReceiver => {
            log!("Instruction: ChangeTipReceiver");
            process_change_tip_receiver(program_id, accounts)
        }
        JitoTipPaymentInstruction::ChangeBlockBuilder {
            block_builder_commission,
        } => {
            log!("Instruction: ChangeBlockBuilder");
            process_change_block_builder(program_id, accounts, block_builder_commission)
        }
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

/// Validates the 8 tip payment accounts against the bumps stored in the config.
#[inline(always)]
fn validate_tip_accounts(
    program_id: &Address,
    config: &Config,
    tip_accounts: &[&mut AccountView; 8],
) -> Result<(), ProgramError> {
    let bumps = config.bumps;
    let tip_bumps = [
        bumps.tip_payment_account_0,
        bumps.tip_payment_account_1,
        bumps.tip_payment_account_2,
        bumps.tip_payment_account_3,
        bumps.tip_payment_account_4,
        bumps.tip_payment_account_5,
        bumps.tip_payment_account_6,
        bumps.tip_payment_account_7,
    ];

    for ((account, seed), bump) in tip_accounts.iter().zip(TIP_ACCOUNT_SEEDS).zip(tip_bumps) {
        TipPaymentAccount::validate(program_id, account, seed, bump)?;
    }

    Ok(())
}

#[inline(always)]
fn is_program(account: &AccountView) -> bool {
    let owner = account.owner().to_bytes();
    let address = account.address().to_bytes();

    owner == bpf_loader::id().to_bytes()
        || owner == bpf_loader_deprecated::id().to_bytes()
        || owner == bpf_loader_upgradeable::id().to_bytes()
        || owner == loader_v4::id().to_bytes()
        || owner == native_loader::id().to_bytes()
        || address == native_loader::id().to_bytes()
        // can remove once feature enable_secp256r1_precompile gets activated
        || address == secp256r1_program::id().to_bytes()
        // note: SIMD-0162 will remove support for this flag: https://github.com/solana-foundation/solana-improvement-documents/blob/main/proposals/0162-remove-accounts-executable-flag-checks.md
        || account.executable()
}

#[inline(always)]
fn is_sysvar(account: &AccountView) -> bool {
    account.owner().to_bytes() == sysvar::id().to_bytes()
}

#[inline(always)]
fn is_config(account: &AccountView) -> bool {
    account.owner().to_bytes() == config::id().to_bytes()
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
        && rent.is_exempt(balance_post_transfer, receiver.data_len())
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
