use jito_tip_core::{
    create_account,
    loader::{load_signer, load_system_program},
    transmutable::Transmutable,
};
use jito_tip_distribution_core::{
    config::Config, load_mut_unchecked, load_unchecked,
    merkle_root_upload_config::MerkleRootUploadConfig,
};
use jito_tip_distribution_sdk::error::TipDistributionError;
use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    sysvars::{rent::Rent, Sysvar},
    AccountView, Address,
};
use pinocchio_log::log;

pub fn process_initialize_merkle_root_upload_config(
    program_id: &Address,
    accounts: &mut [AccountView],
    authority: Address,
    original_authority: Address,
) -> Result<(), ProgramError> {
    let [config_info, merkle_root_upload_config_info, authority_info, payer_info, system_program_info] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    let config = unsafe {
        Config::load(program_id, config_info, false)?;
        load_unchecked::<Config>(&config_info.borrow_unchecked()[8..])?
    };

    // Call the authorize function
    if config.authority.ne(authority_info.address()) {
        return Err(TipDistributionError::Unauthorized.into());
    }

    load_signer(authority_info, true)?;
    load_signer(payer_info, true)?;
    load_system_program(system_program_info)?;

    let rent = Rent::get()?;
    let space = 8usize
        .checked_add(MerkleRootUploadConfig::LEN)
        .ok_or(TipDistributionError::ArithmeticError)?;

    let (merkle_root_upload_config_pubkey, merkle_root_upload_config_bump) =
        MerkleRootUploadConfig::find_program_address(program_id);

    if merkle_root_upload_config_pubkey.ne(merkle_root_upload_config_info.address()) {
        log!("MerkleRootUploadConfig account is not at the correct PDA");
        return Err(ProgramError::InvalidAccountData);
    }

    let merkle_root_upload_config_bump_slice = [merkle_root_upload_config_bump];

    // Create the seeds for the PDA (assuming MerkleRootUploadConfig uses similar seed structure)
    let merkle_root_upload_config_seeds = [
        Seed::from(b"MERKLE_ROOT_UPLOAD_CONFIG".as_slice()), // Adjust this based on actual seed
        Seed::from(merkle_root_upload_config_bump_slice.as_slice()),
    ];

    let signers = [Signer::from(merkle_root_upload_config_seeds.as_slice())];

    log!(
        "Initializing MerkleRootUploadConfig at address {}",
        merkle_root_upload_config_info.address().as_array()
    );

    create_account(
        payer_info,
        merkle_root_upload_config_info,
        system_program_info,
        program_id,
        &rent,
        space as u64,
        &signers,
    )?;

    let merkle_root_upload_config = unsafe {
        let merkle_root_upload_config_data = merkle_root_upload_config_info.borrow_unchecked_mut();
        merkle_root_upload_config_data[0..8].copy_from_slice(MerkleRootUploadConfig::DISCRIMINATOR);
        load_mut_unchecked::<MerkleRootUploadConfig>(&mut merkle_root_upload_config_data[8..])?
    };

    // Set the bump and override authority
    merkle_root_upload_config.override_authority = authority;
    merkle_root_upload_config.original_upload_authority = original_authority;
    merkle_root_upload_config.bump = merkle_root_upload_config_bump;

    Ok(())
}
