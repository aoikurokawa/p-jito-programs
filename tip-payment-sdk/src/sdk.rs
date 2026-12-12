use solana_instruction::{AccountMeta, Instruction};
use solana_pubkey::Pubkey;

#[allow(clippy::too_many_arguments)]
pub fn initialize_config(
    program_id: &Pubkey,
    config: &Pubkey,
    tip_payment_account_0: &Pubkey,
    tip_payment_account_1: &Pubkey,
    tip_payment_account_2: &Pubkey,
    tip_payment_account_3: &Pubkey,
    tip_payment_account_4: &Pubkey,
    tip_payment_account_5: &Pubkey,
    tip_payment_account_6: &Pubkey,
    tip_payment_account_7: &Pubkey,
    payer: &Pubkey,
) -> Instruction {
    let accounts = vec![
        AccountMeta::new(*config, false),
        AccountMeta::new(*tip_payment_account_0, false),
        AccountMeta::new(*tip_payment_account_1, false),
        AccountMeta::new(*tip_payment_account_2, false),
        AccountMeta::new(*tip_payment_account_3, false),
        AccountMeta::new(*tip_payment_account_4, false),
        AccountMeta::new(*tip_payment_account_5, false),
        AccountMeta::new(*tip_payment_account_6, false),
        AccountMeta::new(*tip_payment_account_7, false),
        AccountMeta::new_readonly(solana_system_interface::program::id(), false),
        AccountMeta::new(*payer, true),
    ];
    // Discriminator followed by the (ignored) `InitBumps` argument of the original program.
    let mut data = vec![175, 175, 109, 31, 13, 152, 155, 237];
    data.extend_from_slice(&[0; 9]);
    Instruction {
        program_id: *program_id,
        accounts,
        data,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn change_tip_receiver(
    program_id: &Pubkey,
    config: &Pubkey,
    old_tip_receiver: &Pubkey,
    new_tip_receiver: &Pubkey,
    block_builder: &Pubkey,
    tip_payment_account_0: &Pubkey,
    tip_payment_account_1: &Pubkey,
    tip_payment_account_2: &Pubkey,
    tip_payment_account_3: &Pubkey,
    tip_payment_account_4: &Pubkey,
    tip_payment_account_5: &Pubkey,
    tip_payment_account_6: &Pubkey,
    tip_payment_account_7: &Pubkey,
    signer: &Pubkey,
) -> Instruction {
    let accounts = vec![
        AccountMeta::new(*config, false),
        AccountMeta::new(*old_tip_receiver, false),
        AccountMeta::new(*new_tip_receiver, false),
        AccountMeta::new(*block_builder, false),
        AccountMeta::new(*tip_payment_account_0, false),
        AccountMeta::new(*tip_payment_account_1, false),
        AccountMeta::new(*tip_payment_account_2, false),
        AccountMeta::new(*tip_payment_account_3, false),
        AccountMeta::new(*tip_payment_account_4, false),
        AccountMeta::new(*tip_payment_account_5, false),
        AccountMeta::new(*tip_payment_account_6, false),
        AccountMeta::new(*tip_payment_account_7, false),
        AccountMeta::new(*signer, true),
    ];
    Instruction {
        program_id: *program_id,
        accounts,
        data: vec![69, 99, 22, 71, 11, 231, 86, 143],
    }
}

#[allow(clippy::too_many_arguments)]
pub fn change_block_builder(
    program_id: &Pubkey,
    config: &Pubkey,
    tip_receiver: &Pubkey,
    old_block_builder: &Pubkey,
    new_block_builder: &Pubkey,
    tip_payment_account_0: &Pubkey,
    tip_payment_account_1: &Pubkey,
    tip_payment_account_2: &Pubkey,
    tip_payment_account_3: &Pubkey,
    tip_payment_account_4: &Pubkey,
    tip_payment_account_5: &Pubkey,
    tip_payment_account_6: &Pubkey,
    tip_payment_account_7: &Pubkey,
    signer: &Pubkey,
    block_builder_commission: u64,
) -> Instruction {
    let accounts = vec![
        AccountMeta::new(*config, false),
        AccountMeta::new(*tip_receiver, false),
        AccountMeta::new(*old_block_builder, false),
        AccountMeta::new(*new_block_builder, false),
        AccountMeta::new(*tip_payment_account_0, false),
        AccountMeta::new(*tip_payment_account_1, false),
        AccountMeta::new(*tip_payment_account_2, false),
        AccountMeta::new(*tip_payment_account_3, false),
        AccountMeta::new(*tip_payment_account_4, false),
        AccountMeta::new(*tip_payment_account_5, false),
        AccountMeta::new(*tip_payment_account_6, false),
        AccountMeta::new(*tip_payment_account_7, false),
        AccountMeta::new(*signer, true),
    ];
    let mut data = vec![134, 80, 38, 137, 165, 21, 114, 123];
    data.extend_from_slice(&block_builder_commission.to_le_bytes());
    Instruction {
        program_id: *program_id,
        accounts,
        data,
    }
}
