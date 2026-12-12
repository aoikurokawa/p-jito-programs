use claim::process_claim;
use jito_tip_distribution_sdk::instruction::JitoTipDistributionInstruction;
use pinocchio::{entrypoint, error::ProgramError, AccountView, Address, ProgramResult};
use pinocchio_log::log;

use crate::{
    close_claim_status::process_close_claim_status,
    close_tip_distribution_account::process_close_tip_distribution_account,
    initialize::process_initialize,
    initialize_merkle_root_upload_config::process_initialize_merkle_root_upload_config,
    initialize_tip_distribution_account::process_initialize_tip_distribution_account,
    migrate_tda_merkle_root_upload_authority::process_migrate_tda_merkle_root_upload_authority,
    update_config::process_update_config,
    update_merkle_root_upload_config::process_update_merkle_root_upload_config,
    upload_merkle_root::process_upload_merkle_root,
};

mod claim;
mod close_claim_status;
mod close_tip_distribution_account;
mod initialize;
mod initialize_merkle_root_upload_config;
mod initialize_tip_distribution_account;
mod migrate_tda_merkle_root_upload_authority;
mod update_config;
mod update_merkle_root_upload_config;
mod upload_merkle_root;

entrypoint!(process_instruction);

// pinocchio::address::declare_id!("4R3gSG8BpU4t19KYj8CfnbtRpnT8gtk4dvTHxVRwc2r7");
pinocchio::address::declare_id!("4KYHXpzdZWTDZfDVMSum5b6GNRd97X8nEgE8sRimgCU3");

fn process_instruction(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    if *program_id != id() {
        return Err(ProgramError::IncorrectProgramId);
    }

    let instruction = JitoTipDistributionInstruction::try_from_slice(instruction_data)?;

    match instruction {
        JitoTipDistributionInstruction::Initialize {
            authority,
            expired_funds_account,
            num_epochs_valid,
            max_validator_commission_bps,
            bump,
        } => {
            log!("Instruction: InitializeConfig");
            process_initialize(
                program_id,
                accounts,
                authority,
                expired_funds_account,
                num_epochs_valid,
                max_validator_commission_bps,
                bump,
            )
        }
        JitoTipDistributionInstruction::InitializeTipDistributionAccount {
            merkle_root_upload_authority,
            validator_commission_bps,
            bump,
        } => {
            log!("Instruction: InitializeTipDistributionAccount");
            process_initialize_tip_distribution_account(
                program_id,
                accounts,
                merkle_root_upload_authority,
                validator_commission_bps,
                bump,
            )
        }
        JitoTipDistributionInstruction::UpdateConfig {
            authority,
            expired_funds_account,
            num_epochs_valid,
            max_validator_commission_bps,
        } => {
            log!("Instruction: UpdateConfig");
            process_update_config(
                program_id,
                accounts,
                authority,
                expired_funds_account,
                num_epochs_valid,
                max_validator_commission_bps,
            )
        }
        JitoTipDistributionInstruction::UploadMerkleRoot {
            root,
            max_total_claim,
            max_num_nodes,
        } => {
            log!("Instruction: UploadMerkleRoot");
            process_upload_merkle_root(program_id, accounts, root, max_total_claim, max_num_nodes)
        }
        JitoTipDistributionInstruction::CloseClaimStatus => {
            log!("Instruction: CloseClaimStatus");
            process_close_claim_status(program_id, accounts)
        }
        JitoTipDistributionInstruction::CloseTipDistributionAccount { epoch } => {
            log!("Instruction: CloseTipDistributionAccount");
            process_close_tip_distribution_account(program_id, accounts, epoch)
        }

        JitoTipDistributionInstruction::Claim {
            bump,
            amount,
            proof,
        } => {
            log!("Instruction: Claim");
            process_claim(program_id, accounts, bump, amount, proof)
        }

        JitoTipDistributionInstruction::InitializeMerkleRootUploadConfig {
            authority,
            original_authority,
        } => {
            log!("Instruction: InitializeMerkleRootUploadConfig");
            process_initialize_merkle_root_upload_config(
                program_id,
                accounts,
                authority,
                original_authority,
            )
        }
        JitoTipDistributionInstruction::UpdateMerkleRootUploadConfig {
            authority,
            original_authority,
        } => {
            log!("Instruction: UpdateMerkleRootUploadConfig");
            process_update_merkle_root_upload_config(
                program_id,
                accounts,
                authority,
                original_authority,
            )
        }
        JitoTipDistributionInstruction::MigrateTdaMerkleRootUploadAuthority => {
            log!("Instruction: MigrateTdaMerkleRootUploadAuthority");
            process_migrate_tda_merkle_root_upload_authority(program_id, accounts)
        }
    }
}

/// This function deals with verification of Merkle trees (hash trees).
///
/// Direct port of https://github.com/OpenZeppelin/openzeppelin-contracts/blob/v3.4.0/contracts/cryptography/MerkleProof.sol
/// Returns true if a `leaf` can be proved to be a part of a Merkle tree
/// defined by `root`. For this, a `proof` must be provided, containing
/// sibling hashes on the branch from the leaf to the root of the tree. Each
/// pair of leaves and each pair of pre-images are assumed to be sorted.
pub fn verify(proof: Vec<[u8; 32]>, root: [u8; 32], leaf: [u8; 32]) -> bool {
    let mut computed_hash = leaf;
    for proof_element in proof.into_iter() {
        if computed_hash <= proof_element {
            // Hash(current computed hash + current element of the proof)
            computed_hash =
                solana_program::hash::hashv(&[&[1u8], &computed_hash, &proof_element]).to_bytes();
        } else {
            // Hash(current element of the proof + current computed hash)
            computed_hash =
                solana_program::hash::hashv(&[&[1u8], &proof_element, &computed_hash]).to_bytes();
        }
    }
    // Check if the computed hash (root) is equal to the provided root
    computed_hash == root
}
