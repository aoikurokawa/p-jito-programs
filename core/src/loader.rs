use pinocchio::{error::ProgramError, AccountView};
use pinocchio_log::log;

/// Loads the account as a signer, returning an error if it is not or if it is not writable while
/// expected to be.
///
/// # Arguments
/// * `info` - The account to load the signer from
/// * `expect_writable` - Whether the account should be writable
///
/// # Returns
/// * `Result<(), ProgramError>` - The result of the operation
pub fn load_signer(info: &AccountView, expect_writable: bool) -> Result<(), ProgramError> {
    if !info.is_signer() {
        log!("Account is not a signer");
        return Err(ProgramError::MissingRequiredSignature);
    }

    if expect_writable && !info.is_writable() {
        log!("Signer is not writable");
        return Err(ProgramError::InvalidAccountData);
    }

    Ok(())
}

/// Loads the account as a system program, returning an error if it is not.
///
/// # Arguments
/// * `info` - The account to load the system program from
///
/// # Returns
/// * `Result<(), ProgramError>` - The result of the operation
pub fn load_system_program(info: &AccountView) -> Result<(), ProgramError> {
    if info.address().ne(&pinocchio_system::ID) {
        log!("Account is not the system program");
        return Err(ProgramError::IncorrectProgramId);
    }

    Ok(())
}

/// Loads the account as a system account, returning an error if it is not or if it is not writable
/// while expected to be.
///
/// # Arguments
/// * `info` - The account to load the system account from
/// * `is_writable` - Whether the account should be writable
///
/// # Returns
/// * `Result<(), ProgramError>` - The result of the operation
///
/// # Safety
pub unsafe fn load_system_account(
    info: &AccountView,
    is_writable: bool,
) -> Result<(), ProgramError> {
    if !info.owned_by(&pinocchio_system::ID) {
        log!("Account is not owned by the system program");
        return Err(ProgramError::InvalidAccountOwner);
    }

    if !info.is_data_empty() {
        log!("Account data is not empty");
        return Err(ProgramError::AccountAlreadyInitialized);
    }

    if is_writable && !info.is_writable() {
        log!("Account is not writable");
        return Err(ProgramError::InvalidAccountData);
    }

    Ok(())
}
