use pinocchio::{error::ProgramError, Address};

/// Maximum number of nodes in a merkle proof accepted by [`JitoTipDistributionInstruction::Claim`].
pub const MAX_PROOF_LEN: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum JitoTipDistributionInstruction {
    /// Initialize
    Initialize {
        authority: Address,
        expired_funds_account: Address,
        num_epochs_valid: u64,
        max_validator_commission_bps: u16,
        bump: u8,
    },

    /// Initialize Tip Distribution Account
    InitializeTipDistributionAccount {
        merkle_root_upload_authority: Address,
        validator_commission_bps: u16,
        bump: u8,
    },

    /// Update config
    UpdateConfig {
        authority: Address,
        expired_funds_account: Address,
        num_epochs_valid: u64,
        max_validator_commission_bps: u16,
    },

    /// Upload merkle root
    UploadMerkleRoot {
        root: [u8; 32],
        max_total_claim: u64,
        max_num_nodes: u64,
    },

    /// Close claim status
    CloseClaimStatus,

    /// Close tip distribution account
    CloseTipDistributionAccount { epoch: u64 },

    // Claim
    Claim {
        bump: u8,
        amount: u64,
        proof: Vec<[u8; 32]>,
    },

    /// Initialize merkle root upload config
    InitializeMerkleRootUploadConfig {
        authority: Address,
        original_authority: Address,
    },

    /// Initialize merkle root upload config
    UpdateMerkleRootUploadConfig {
        authority: Address,
        original_authority: Address,
    },

    /// Initialize merkle root upload config
    MigrateTdaMerkleRootUploadAuthority,
}

/// Bounds-checked little-endian reader over instruction data.
struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    const fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], ProgramError> {
        let (head, rest) = self
            .data
            .split_first_chunk::<N>()
            .ok_or(ProgramError::InvalidInstructionData)?;
        self.data = rest;
        Ok(*head)
    }

    fn address(&mut self) -> Result<Address, ProgramError> {
        Ok(Address::new_from_array(self.bytes::<32>()?))
    }

    fn u8(&mut self) -> Result<u8, ProgramError> {
        Ok(self.bytes::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, ProgramError> {
        Ok(u16::from_le_bytes(self.bytes::<2>()?))
    }

    fn u32(&mut self) -> Result<u32, ProgramError> {
        Ok(u32::from_le_bytes(self.bytes::<4>()?))
    }

    fn u64(&mut self) -> Result<u64, ProgramError> {
        Ok(u64::from_le_bytes(self.bytes::<8>()?))
    }
}

impl JitoTipDistributionInstruction {
    pub fn try_from_slice(instruction_data: &[u8]) -> Result<Self, ProgramError> {
        let mut reader = Reader::new(instruction_data);
        let discriminator = reader.bytes::<8>()?;

        match discriminator {
            // Initialize
            [175, 175, 109, 31, 13, 152, 155, 237] => Ok(Self::Initialize {
                authority: reader.address()?,
                expired_funds_account: reader.address()?,
                num_epochs_valid: reader.u64()?,
                max_validator_commission_bps: reader.u16()?,
                bump: reader.u8()?,
            }),

            // Initialize tip distribution account
            [120, 191, 25, 182, 111, 49, 179, 55] => Ok(Self::InitializeTipDistributionAccount {
                merkle_root_upload_authority: reader.address()?,
                validator_commission_bps: reader.u16()?,
                bump: reader.u8()?,
            }),

            // Update config. The argument is a serialized `Config`; its trailing `bump` is ignored.
            [29, 158, 252, 191, 10, 83, 219, 99] => Ok(Self::UpdateConfig {
                authority: reader.address()?,
                expired_funds_account: reader.address()?,
                num_epochs_valid: reader.u64()?,
                max_validator_commission_bps: reader.u16()?,
            }),

            // Upload merkle root
            [70, 3, 110, 29, 199, 190, 205, 176] => Ok(Self::UploadMerkleRoot {
                root: reader.bytes::<32>()?,
                max_total_claim: reader.u64()?,
                max_num_nodes: reader.u64()?,
            }),

            // Close claim status
            [163, 214, 191, 165, 245, 188, 17, 185] => Ok(Self::CloseClaimStatus),

            // Close tip distribution account
            [47, 136, 208, 190, 125, 243, 74, 227] => Ok(Self::CloseTipDistributionAccount {
                epoch: reader.u64()?,
            }),

            // Claim
            [62, 198, 214, 193, 213, 159, 108, 210] => {
                let bump = reader.u8()?;
                let amount = reader.u64()?;
                let proof_len = reader.u32()? as usize;
                if proof_len > MAX_PROOF_LEN {
                    return Err(ProgramError::InvalidInstructionData);
                }
                let mut proof = Vec::with_capacity(proof_len);
                for _ in 0..proof_len {
                    proof.push(reader.bytes::<32>()?);
                }

                Ok(Self::Claim {
                    bump,
                    amount,
                    proof,
                })
            }

            // Initialize merkle root upload config
            [232, 87, 72, 14, 89, 40, 40, 27] => Ok(Self::InitializeMerkleRootUploadConfig {
                authority: reader.address()?,
                original_authority: reader.address()?,
            }),

            // Update merkle root upload config
            [128, 227, 159, 139, 176, 128, 118, 2] => Ok(Self::UpdateMerkleRootUploadConfig {
                authority: reader.address()?,
                original_authority: reader.address()?,
            }),

            // Migrate tda merkle root upload authority
            [13, 226, 163, 144, 56, 202, 214, 23] => Ok(Self::MigrateTdaMerkleRootUploadAuthority),

            _ => Err(ProgramError::InvalidInstructionData),
        }
    }
}
