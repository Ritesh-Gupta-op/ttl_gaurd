use proptest::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetVariant {
    Clean,
    Buggy,
}

impl TargetVariant {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Buggy => "buggy",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimEvent {
    Deposit {
        id: u64,
        amount: i128,
        deadline_offset: u32,
    },
    Approve {
        id: u64,
    },
    Release {
        id: u64,
    },
    Refund {
        id: u64,
    },
    ExtendTtl {
        id: u64,
    },
    AdvanceLedgers {
        delta: u32,
    },
    RestoreEntry {
        id: u64,
    },
}

impl SimEvent {
    pub fn kind_label(&self) -> &'static str {
        match self {
            Self::Deposit { .. } => "ContractCall::deposit",
            Self::Approve { .. } => "ContractCall::approve",
            Self::Release { .. } => "ContractCall::release",
            Self::Refund { .. } => "ContractCall::refund",
            Self::ExtendTtl { .. } => "ContractCall::extend_escrow_ttl",
            Self::AdvanceLedgers { .. } => "LedgerAdvance",
            Self::RestoreEntry { .. } => "RestoreOp",
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Self::Deposit {
                id,
                amount,
                deadline_offset,
            } => format!(
                "deposit(id={id}, amount={amount}, deadline=+{deadline_offset} ledgers)"
            ),
            Self::Approve { id } => format!("approve(id={id})"),
            Self::Release { id } => format!("release(id={id})"),
            Self::Refund { id } => format!("refund(id={id})"),
            Self::ExtendTtl { id } => format!("extend_escrow_ttl(id={id})"),
            Self::AdvanceLedgers { delta } => format!("advance_ledgers(+{delta} ledgers)"),
            Self::RestoreEntry { id } => format!("restore_entry(Escrow({id}))"),
        }
    }

    pub fn to_rust_snippet(&self) -> String {
        match self {
            Self::Deposit {
                id,
                amount,
                deadline_offset,
            } => format!(
                "let deadline = env.ledger().sequence() + {deadline_offset};\nclient.deposit(&{id}, &depositor, &beneficiary, &{amount}, &deadline);"
            ),
            Self::Approve { id } => format!("client.approve(&{id});"),
            Self::Release { id } => format!("client.release(&{id});"),
            Self::Refund { id } => {
                format!("client.refund(&{id}); // fails when Escrow({id}) is archived!")
            }
            Self::ExtendTtl { id } => format!("client.extend_escrow_ttl(&{id});"),
            Self::AdvanceLedgers { delta } => format!(
                "env.ledger().with_mut(|li| {{\n    li.sequence_number += {delta};\n    li.timestamp += {delta} as u64 * 5;\n}});"
            ),
            Self::RestoreEntry { id } => format!("// restore_entry(DataKey::Escrow({id}))"),
        }
    }
}

pub(crate) fn arb_event(max_advance: u32) -> impl Strategy<Value = SimEvent> {
    let step_max = max_advance.max(2_000);
    prop_oneof![
        3 => (1u64..=3, 100i128..=10_000, 100u32..=5_000).prop_map(|(id, amount, deadline_offset)| {
            SimEvent::Deposit { id, amount, deadline_offset }
        }),
        2 => (1u64..=3).prop_map(|id| SimEvent::Approve { id }),
        2 => (1u64..=3).prop_map(|id| SimEvent::Release { id }),
        3 => (1u64..=3).prop_map(|id| SimEvent::Refund { id }),
        1 => (1u64..=3).prop_map(|id| SimEvent::ExtendTtl { id }),
        3 => (500u32..=step_max).prop_map(|delta| SimEvent::AdvanceLedgers { delta }),
    ]
}

pub(crate) fn arb_sequence(max_advance: u32) -> impl Strategy<Value = Vec<SimEvent>> {
    prop::collection::vec(arb_event(max_advance), 2..=14)
}
