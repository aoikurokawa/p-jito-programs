use pinocchio::{
    cpi::Signer, error::ProgramError, sysvars::rent::Rent, AccountView, Address, ProgramResult,
    Resize,
};
use pinocchio_system::instructions::{Allocate, Assign, CreateAccount, Transfer};

pub mod loader;
pub mod transmutable;

/// Creates a new account or initializes an existing account
///
/// # Arguments
///
/// * `payer` - The account that will pay for the lamports
/// * `new_account` - The account to create or initialize
/// * `system_program` - The system program account
/// * `program_owner` - The owner of the program
/// * `rent` - The rent sysvar
/// * `space` - The space to allocate
/// * `seeds` - The seeds to use for the PDA
///
/// # Returns
///
/// * `ProgramResult` - The result of the operation
#[inline(always)]
pub fn create_account(
    payer: &AccountView,
    new_account: &AccountView,
    _system_program: &AccountView,
    program_owner: &Address,
    rent: &Rent,
    space: u64,
    signers: &[Signer],
) -> ProgramResult {
    let current_lamports = new_account.lamports();
    if current_lamports == 0 {
        // If there are no lamports in the new account, we create it with the create_account instruction
        CreateAccount {
            from: payer,
            to: new_account,
            lamports: rent.try_minimum_balance(space as usize)?,
            space,
            owner: program_owner,
        }
        .invoke_signed(signers)
    } else {
        // someone can transfer lamports to accounts before they're initialized
        // in that case, creating the account won't work.
        // in order to get around it, you need to find the account with enough lamports to be rent exempt,
        // then allocate the required space and set the owner to the current program
        let required_lamports = rent
            .try_minimum_balance(space as usize)?
            .max(1)
            .saturating_sub(current_lamports);
        if required_lamports > 0 {
            Transfer {
                from: payer,
                to: new_account,
                lamports: required_lamports,
            }
            .invoke()?;
        }
        // Allocate space.
        Allocate {
            account: new_account,
            space,
        }
        .invoke_signed(signers)?;

        // Assign to the specified program
        Assign {
            account: new_account,
            owner: program_owner,
        }
        .invoke_signed(signers)
    }
}

/// Closes the program account
///
/// # Safety
pub unsafe fn close_program_account(
    program_id: &Address,
    account_to_close: &mut AccountView,
    destination_account: &mut AccountView,
) -> ProgramResult {
    // Check if the account is owned by the program
    if !account_to_close.owned_by(program_id) {
        return Err(ProgramError::IllegalOwner);
    }

    let new_destination_lamports = destination_account
        .lamports()
        .checked_add(account_to_close.lamports())
        .ok_or(ProgramError::ArithmeticOverflow)?;
    destination_account.set_lamports(new_destination_lamports);

    account_to_close.set_lamports(0);

    account_to_close.assign(&pinocchio_system::ID);
    account_to_close.resize(0)?;

    Ok(())
}

pub fn realloc(
    account: &mut AccountView,
    new_size: usize,
    payer: &AccountView,
    rent: &Rent,
) -> ProgramResult {
    let new_minimum_balance = rent.try_minimum_balance(new_size)?;

    let lamports_diff = new_minimum_balance.saturating_sub(account.lamports());
    Transfer {
        from: payer,
        to: &*account,
        lamports: lamports_diff,
    }
    .invoke()?;
    account.resize(new_size)?;

    Ok(())
}

/// Finds a program derived address and its bump seed.
///
/// On-chain this uses the `sol_try_find_program_address` syscall. Off-chain it panics, matching
/// the behavior of `pinocchio` prior to 0.10 (which had no off-chain implementation).
#[inline(always)]
pub fn find_program_address(seeds: &[&[u8]], program_id: &Address) -> (Address, u8) {
    #[cfg(any(target_os = "solana", target_arch = "bpf"))]
    {
        Address::find_program_address(seeds, program_id)
    }

    #[cfg(not(any(target_os = "solana", target_arch = "bpf")))]
    {
        core::hint::black_box((seeds, program_id));
        panic!("find_program_address is only available on-chain")
    }
}
