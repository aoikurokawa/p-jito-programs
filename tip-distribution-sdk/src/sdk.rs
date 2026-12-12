//! Instruction builders. Account order and data layout match the original Anchor program.

use solana_instruction::{AccountMeta, Instruction};
use solana_pubkey::Pubkey;

pub const INITIALIZE_DISCRIMINATOR: [u8; 8] = [175, 175, 109, 31, 13, 152, 155, 237];
pub const INITIALIZE_TIP_DISTRIBUTION_ACCOUNT_DISCRIMINATOR: [u8; 8] =
    [120, 191, 25, 182, 111, 49, 179, 55];
pub const UPDATE_CONFIG_DISCRIMINATOR: [u8; 8] = [29, 158, 252, 191, 10, 83, 219, 99];
pub const UPLOAD_MERKLE_ROOT_DISCRIMINATOR: [u8; 8] = [70, 3, 110, 29, 199, 190, 205, 176];
pub const CLOSE_CLAIM_STATUS_DISCRIMINATOR: [u8; 8] = [163, 214, 191, 165, 245, 188, 17, 185];
pub const CLOSE_TIP_DISTRIBUTION_ACCOUNT_DISCRIMINATOR: [u8; 8] =
    [47, 136, 208, 190, 125, 243, 74, 227];
pub const CLAIM_DISCRIMINATOR: [u8; 8] = [62, 198, 214, 193, 213, 159, 108, 210];
pub const INITIALIZE_MERKLE_ROOT_UPLOAD_CONFIG_DISCRIMINATOR: [u8; 8] =
    [232, 87, 72, 14, 89, 40, 40, 27];
pub const UPDATE_MERKLE_ROOT_UPLOAD_CONFIG_DISCRIMINATOR: [u8; 8] =
    [128, 227, 159, 139, 176, 128, 118, 2];
pub const MIGRATE_TDA_MERKLE_ROOT_UPLOAD_AUTHORITY_DISCRIMINATOR: [u8; 8] =
    [13, 226, 163, 144, 56, 202, 214, 23];

const fn system_program() -> Pubkey {
    solana_system_interface::program::id()
}

#[allow(clippy::too_many_arguments)]
pub fn initialize_config(
    program_id: &Pubkey,
    config: &Pubkey,
    initializer: &Pubkey,
    authority: &Pubkey,
    expired_funds_account: &Pubkey,
    num_epochs_valid: u64,
    max_validator_commission_bps: u16,
    bump: u8,
) -> Instruction {
    let mut data = INITIALIZE_DISCRIMINATOR.to_vec();
    data.extend_from_slice(authority.as_ref());
    data.extend_from_slice(expired_funds_account.as_ref());
    data.extend_from_slice(&num_epochs_valid.to_le_bytes());
    data.extend_from_slice(&max_validator_commission_bps.to_le_bytes());
    data.push(bump);

    Instruction {
        program_id: *program_id,
        accounts: vec![
            AccountMeta::new(*config, false),
            AccountMeta::new_readonly(system_program(), false),
            AccountMeta::new(*initializer, true),
        ],
        data,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn initialize_tip_distribution_account(
    program_id: &Pubkey,
    config: &Pubkey,
    tip_distribution_account: &Pubkey,
    validator_vote_account: &Pubkey,
    signer: &Pubkey,
    merkle_root_upload_authority: &Pubkey,
    validator_commission_bps: u16,
    bump: u8,
) -> Instruction {
    let mut data = INITIALIZE_TIP_DISTRIBUTION_ACCOUNT_DISCRIMINATOR.to_vec();
    data.extend_from_slice(merkle_root_upload_authority.as_ref());
    data.extend_from_slice(&validator_commission_bps.to_le_bytes());
    data.push(bump);

    Instruction {
        program_id: *program_id,
        accounts: vec![
            AccountMeta::new_readonly(*config, false),
            AccountMeta::new(*tip_distribution_account, false),
            AccountMeta::new_readonly(*validator_vote_account, false),
            AccountMeta::new(*signer, true),
            AccountMeta::new_readonly(system_program(), false),
        ],
        data,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_config(
    program_id: &Pubkey,
    config: &Pubkey,
    authority: &Pubkey,
    new_authority: &Pubkey,
    expired_funds_account: &Pubkey,
    num_epochs_valid: u64,
    max_validator_commission_bps: u16,
    bump: u8,
) -> Instruction {
    // The argument is a serialized `Config`.
    let mut data = UPDATE_CONFIG_DISCRIMINATOR.to_vec();
    data.extend_from_slice(new_authority.as_ref());
    data.extend_from_slice(expired_funds_account.as_ref());
    data.extend_from_slice(&num_epochs_valid.to_le_bytes());
    data.extend_from_slice(&max_validator_commission_bps.to_le_bytes());
    data.push(bump);

    Instruction {
        program_id: *program_id,
        accounts: vec![
            AccountMeta::new(*config, false),
            AccountMeta::new(*authority, true),
        ],
        data,
    }
}

pub fn upload_merkle_root(
    program_id: &Pubkey,
    config: &Pubkey,
    tip_distribution_account: &Pubkey,
    merkle_root_upload_authority: &Pubkey,
    root: [u8; 32],
    max_total_claim: u64,
    max_num_nodes: u64,
) -> Instruction {
    let mut data = UPLOAD_MERKLE_ROOT_DISCRIMINATOR.to_vec();
    data.extend_from_slice(&root);
    data.extend_from_slice(&max_total_claim.to_le_bytes());
    data.extend_from_slice(&max_num_nodes.to_le_bytes());

    Instruction {
        program_id: *program_id,
        accounts: vec![
            AccountMeta::new_readonly(*config, false),
            AccountMeta::new(*tip_distribution_account, false),
            AccountMeta::new(*merkle_root_upload_authority, true),
        ],
        data,
    }
}

pub fn close_claim_status(
    program_id: &Pubkey,
    config: &Pubkey,
    claim_status: &Pubkey,
    claim_status_payer: &Pubkey,
) -> Instruction {
    Instruction {
        program_id: *program_id,
        accounts: vec![
            AccountMeta::new_readonly(*config, false),
            AccountMeta::new(*claim_status, false),
            AccountMeta::new(*claim_status_payer, false),
        ],
        data: CLOSE_CLAIM_STATUS_DISCRIMINATOR.to_vec(),
    }
}

pub fn close_tip_distribution_account(
    program_id: &Pubkey,
    config: &Pubkey,
    expired_funds_account: &Pubkey,
    tip_distribution_account: &Pubkey,
    validator_vote_account: &Pubkey,
    signer: &Pubkey,
    epoch: u64,
) -> Instruction {
    let mut data = CLOSE_TIP_DISTRIBUTION_ACCOUNT_DISCRIMINATOR.to_vec();
    data.extend_from_slice(&epoch.to_le_bytes());

    Instruction {
        program_id: *program_id,
        accounts: vec![
            AccountMeta::new_readonly(*config, false),
            AccountMeta::new(*expired_funds_account, false),
            AccountMeta::new(*tip_distribution_account, false),
            AccountMeta::new(*validator_vote_account, false),
            AccountMeta::new(*signer, true),
        ],
        data,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn claim(
    program_id: &Pubkey,
    config: &Pubkey,
    tip_distribution_account: &Pubkey,
    merkle_root_upload_authority: &Pubkey,
    claim_status: &Pubkey,
    claimant: &Pubkey,
    payer: &Pubkey,
    bump: u8,
    amount: u64,
    proof: &[[u8; 32]],
) -> Instruction {
    let mut data = CLAIM_DISCRIMINATOR.to_vec();
    data.push(bump);
    data.extend_from_slice(&amount.to_le_bytes());
    data.extend_from_slice(&(proof.len() as u32).to_le_bytes());
    for node in proof {
        data.extend_from_slice(node);
    }

    Instruction {
        program_id: *program_id,
        accounts: vec![
            AccountMeta::new_readonly(*config, false),
            AccountMeta::new(*tip_distribution_account, false),
            AccountMeta::new_readonly(*merkle_root_upload_authority, true),
            AccountMeta::new(*claim_status, false),
            AccountMeta::new(*claimant, false),
            AccountMeta::new(*payer, true),
            AccountMeta::new_readonly(system_program(), false),
        ],
        data,
    }
}

pub fn initialize_merkle_root_upload_config(
    program_id: &Pubkey,
    config: &Pubkey,
    merkle_root_upload_config: &Pubkey,
    authority: &Pubkey,
    payer: &Pubkey,
    override_authority: &Pubkey,
    original_authority: &Pubkey,
) -> Instruction {
    let mut data = INITIALIZE_MERKLE_ROOT_UPLOAD_CONFIG_DISCRIMINATOR.to_vec();
    data.extend_from_slice(override_authority.as_ref());
    data.extend_from_slice(original_authority.as_ref());

    Instruction {
        program_id: *program_id,
        accounts: vec![
            AccountMeta::new(*config, false),
            AccountMeta::new(*merkle_root_upload_config, false),
            AccountMeta::new_readonly(*authority, true),
            AccountMeta::new(*payer, true),
            AccountMeta::new_readonly(system_program(), false),
        ],
        data,
    }
}

pub fn update_merkle_root_upload_config(
    program_id: &Pubkey,
    config: &Pubkey,
    merkle_root_upload_config: &Pubkey,
    authority: &Pubkey,
    override_authority: &Pubkey,
    original_authority: &Pubkey,
) -> Instruction {
    let mut data = UPDATE_MERKLE_ROOT_UPLOAD_CONFIG_DISCRIMINATOR.to_vec();
    data.extend_from_slice(override_authority.as_ref());
    data.extend_from_slice(original_authority.as_ref());

    Instruction {
        program_id: *program_id,
        accounts: vec![
            AccountMeta::new_readonly(*config, false),
            AccountMeta::new(*merkle_root_upload_config, false),
            AccountMeta::new_readonly(*authority, true),
            AccountMeta::new_readonly(system_program(), false),
        ],
        data,
    }
}

pub fn migrate_tda_merkle_root_upload_authority(
    program_id: &Pubkey,
    tip_distribution_account: &Pubkey,
    merkle_root_upload_config: &Pubkey,
) -> Instruction {
    Instruction {
        program_id: *program_id,
        accounts: vec![
            AccountMeta::new(*tip_distribution_account, false),
            AccountMeta::new_readonly(*merkle_root_upload_config, false),
        ],
        data: MIGRATE_TDA_MERKLE_ROOT_UPLOAD_AUTHORITY_DISCRIMINATOR.to_vec(),
    }
}
