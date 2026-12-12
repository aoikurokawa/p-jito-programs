#![allow(dead_code)]
//! This code was mostly copy-pasta'd from [here](https://github.com/solana-labs/solana/blob/df128573127c324cb5b53634a7e2d77427c6f2d8/programs/vote/src/vote_state/mod.rs#L1).
//! In all current releases [VoteState] is defined in the `solana-vote-program` crate which is not compatible
//! with programs targeting BPF bytecode due to some BPF-incompatible libraries being pulled in.

use std::collections::{BTreeMap, VecDeque};

use jito_tip_core::transmutable::Transmutable;
use pinocchio::{error::ProgramError, AccountView, Address};

type Epoch = u64;
type Slot = u64;
type UnixTimestamp = i64;

#[derive(Clone)]
pub struct Lockout {
    pub slot: Slot,
    pub confirmation_count: u32,
}

#[derive(Clone, Default)]
struct AuthorizedVoters {
    authorized_voters: BTreeMap<Epoch, Address>,
}

impl AuthorizedVoters {
    pub fn new(epoch: Epoch, pubkey: Address) -> Self {
        let mut authorized_voters = BTreeMap::new();
        authorized_voters.insert(epoch, pubkey);
        Self { authorized_voters }
    }
}

const MAX_ITEMS: usize = 32;

#[derive(Default, Clone)]
pub struct CircBuf<I> {
    buf: [I; MAX_ITEMS],
    /// next pointer
    idx: usize,
    is_empty: bool,
}

#[derive(Clone, Default)]
pub struct BlockTimestamp {
    pub slot: Slot,
    pub timestamp: UnixTimestamp,
}

#[derive(Clone)]
pub enum VoteStateVersions {
    V0_23_5(Box<VoteState0_23_5>),
    V1_14_11(Box<VoteState1_14_11>),
    Current(Box<VoteState>),
}

unsafe impl Transmutable for VoteStateVersions {
    const LEN: usize = std::mem::size_of::<Self>();
}

impl VoteStateVersions {
    pub fn convert_to_current(self) -> Box<VoteState> {
        match self {
            Self::V0_23_5(state) => {
                let authorized_voters =
                    AuthorizedVoters::new(state.authorized_voter_epoch, state.authorized_voter);

                Box::new(VoteState {
                    node_pubkey: state.node_pubkey,

                    authorized_withdrawer: state.authorized_withdrawer,

                    commission: state.commission,

                    votes: Self::landed_votes_from_lockouts(state.votes),

                    root_slot: state.root_slot,

                    authorized_voters,

                    prior_voters: CircBuf::default(),

                    epoch_credits: state.epoch_credits.clone(),

                    last_timestamp: state.last_timestamp.clone(),
                })
            }
            Self::V1_14_11(state) => Box::new(VoteState {
                node_pubkey: state.node_pubkey,
                authorized_withdrawer: state.authorized_withdrawer,
                commission: state.commission,

                votes: Self::landed_votes_from_lockouts(state.votes),

                root_slot: state.root_slot,

                authorized_voters: state.authorized_voters.clone(),

                prior_voters: state.prior_voters,

                epoch_credits: state.epoch_credits,

                last_timestamp: state.last_timestamp,
            }),
            Self::Current(state) => state,
        }
    }

    fn landed_votes_from_lockouts(lockouts: VecDeque<Lockout>) -> VecDeque<LandedVote> {
        lockouts.into_iter().map(|lockout| lockout.into()).collect()
    }
}

#[derive(Clone)]
pub struct VoteState1_14_11 {
    /// the node that votes in this account
    pub node_pubkey: Address,

    /// the signer for withdrawals
    pub authorized_withdrawer: Address,
    /// percentage (0-100) that represents what part of a rewards
    ///  payout should be given to this VoteAccount
    pub commission: u8,

    pub votes: VecDeque<Lockout>,

    /// This usually the last Lockout which was popped from self.votes.
    /// However, it can be arbitrary slot, when being used inside Tower
    pub root_slot: Option<Slot>,

    /// the signer for vote transactions
    authorized_voters: AuthorizedVoters,

    /// history of prior authorized voters and the epochs for which
    /// they were set, the bottom end of the range is inclusive,
    /// the top of the range is exclusive
    prior_voters: CircBuf<(Address, Epoch, Epoch)>,

    /// history of how many credits earned by the end of each epoch
    ///  each tuple is (Epoch, credits, prev_credits)
    pub(crate) epoch_credits: Vec<(Epoch, u64, u64)>,

    /// most recent timestamp submitted with a vote
    pub last_timestamp: BlockTimestamp,
}

#[derive(Clone)]
pub struct VoteState0_23_5 {
    /// the node that votes in this account
    pub node_pubkey: Address,

    /// the signer for vote transactions
    pub authorized_voter: Address,
    /// when the authorized voter was set/initialized
    pub authorized_voter_epoch: Epoch,

    /// history of prior authorized voters and the epoch ranges for which
    ///  they were set
    pub prior_voters: CircBuf<(Address, Epoch, Epoch, Slot)>,

    /// the signer for withdrawals
    pub authorized_withdrawer: Address,
    /// percentage (0-100) that represents what part of a rewards
    /// payout should be given to this VoteAccount
    pub commission: u8,

    pub votes: VecDeque<Lockout>,

    pub root_slot: Option<u64>,

    /// history of how many credits earned by the end of each epoch
    ///  each tuple is (Epoch, credits, prev_credits)
    pub epoch_credits: Vec<(Epoch, u64, u64)>,

    /// most recent timestamp submitted with a vote
    pub last_timestamp: BlockTimestamp,
}

#[derive(Clone)]
pub struct VoteState {
    /// the node that votes in this account
    pub node_pubkey: Address,

    /// the signer for withdrawals
    pub authorized_withdrawer: Address,
    /// percentage (0-100) that represents what part of a rewards
    ///  payout should be given to this VoteAccount
    pub commission: u8,

    pub votes: VecDeque<LandedVote>,

    // This usually the last Lockout which was popped from self.votes.
    // However, it can be arbitrary slot, when being used inside Tower
    pub root_slot: Option<Slot>,

    /// the signer for vote transactions
    authorized_voters: AuthorizedVoters,

    /// history of prior authorized voters and the epochs for which
    /// they were set, the bottom end of the range is inclusive,
    /// the top of the range is exclusive
    prior_voters: CircBuf<(Address, Epoch, Epoch)>,

    /// history of how many credits earned by the end of each epoch
    ///  each tuple is (Epoch, credits, prev_credits)
    pub epoch_credits: Vec<(Epoch, u64, u64)>,

    /// most recent timestamp submitted with a vote
    pub last_timestamp: BlockTimestamp,
}

#[derive(Clone)]
pub struct LandedVote {
    // Latency is the difference in slot number between the slot that was voted on (lockout.slot) and the slot in
    // which the vote that added this Lockout landed.  For votes which were cast before versions of the validator
    // software which recorded vote latencies, latency is recorded as 0.
    pub latency: u8,
    pub lockout: Lockout,
}

impl LandedVote {
    pub const fn slot(&self) -> Slot {
        self.lockout.slot
    }

    pub const fn confirmation_count(&self) -> u32 {
        self.lockout.confirmation_count
    }
}

impl From<LandedVote> for Lockout {
    fn from(landed_vote: LandedVote) -> Self {
        landed_vote.lockout
    }
}

impl From<Lockout> for LandedVote {
    fn from(lockout: Lockout) -> Self {
        Self {
            latency: 0,
            lockout,
        }
    }
}

impl VoteState {
    /// Reads the node pubkey from a vote account.
    ///
    /// Every serialized `VoteStateVersions` variant starts with a 4-byte enum tag followed by the
    /// 32-byte node pubkey.
    pub fn deserialize_node_pubkey(account: &AccountView) -> Result<Address, ProgramError> {
        if !account.owned_by(&Address::new_from_array(
            solana_program::vote::program::id().to_bytes(),
        )) {
            return Err(ProgramError::InvalidAccountOwner);
        }

        let data = account.try_borrow()?;
        let node_pubkey: [u8; 32] = data
            .get(4..36)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(ProgramError::InvalidAccountData)?;

        Ok(Address::new_from_array(node_pubkey))
    }

    /// Deserialize VoteState
    ///
    /// # Safety
    ///
    /// It is up to the type implementing this trait to guarantee that the cast is
    /// safe, i.e., the fields of the type are well aligned and there are no padding
    /// bytes.
    pub unsafe fn deserialize(account_info: &AccountView) -> Result<Box<Self>, ProgramError> {
        if !account_info.owned_by(&Address::new_from_array(
            solana_program::vote::program::id().to_bytes(),
        )) {
            return Err(ProgramError::InvalidAccountOwner);
        }

        let data = account_info.borrow_unchecked();

        let vote_state_versions = load_unchecked::<VoteStateVersions>(data)?;
        let vote_state_versions = vote_state_versions.clone();
        let vote_state = vote_state_versions.convert_to_current();
        Ok(vote_state)
    }
}

/// Return a `T` reference from the given bytes.
///
/// This function does not check if the data is initialized.
///
/// # Safety
///
/// The caller must ensure that `bytes` contains a valid representation of `T`.
#[inline(always)]
pub const unsafe fn load_unchecked<T: Transmutable>(bytes: &[u8]) -> Result<&T, ProgramError> {
    if bytes.len() != T::LEN {
        return Err(ProgramError::InvalidAccountData);
    }
    Ok(&*(bytes.as_ptr() as *const T))
}
