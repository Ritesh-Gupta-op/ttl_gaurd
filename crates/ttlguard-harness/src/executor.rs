use crate::events::{SimEvent, TargetVariant};
use soroban_sdk::testutils::{Address as _, Ledger as _};
use soroban_sdk::{Address, Env};
use std::collections::{BTreeMap, BTreeSet};
use trustless_escrow::{EscrowContract, EscrowContractClient};
use trustless_escrow_buggy::{BuggyEscrowContract, BuggyEscrowContractClient};
use ttlguard_report::SequenceStepReport;
use ttlguard_spec::{CompiledSpec, TimeScope};

#[derive(Debug, Clone)]
struct GhostEscrow {
    amount: i128,
    created_ledger: u32,
    deadline_ledger: u32,
    approved: bool,
    released: bool,
    refunded: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct InvariantFailure {
    pub invariant: String,
    pub time_scope: String,
    pub reason: String,
    pub ledger_gap: u32,
    pub affected_entries: Vec<String>,
    pub trace: Vec<SequenceStepReport>,
}

enum ContractClient<'a> {
    Clean(EscrowContractClient<'a>),
    Buggy(BuggyEscrowContractClient<'a>),
}

impl<'a> ContractClient<'a> {
    fn init(&self, admin: &Address, threshold: u32, extend_to: u32) {
        match self {
            Self::Clean(c) => c.init(admin, &threshold, &extend_to),
            Self::Buggy(c) => c.init(admin, &threshold, &extend_to),
        }
    }

    fn deposit(
        &self,
        id: u64,
        depositor: &Address,
        beneficiary: &Address,
        amount: i128,
        deadline: u32,
    ) {
        match self {
            Self::Clean(c) => c.deposit(&id, depositor, beneficiary, &amount, &deadline),
            Self::Buggy(c) => c.deposit(&id, depositor, beneficiary, &amount, &deadline),
        }
    }

    fn approve(&self, id: u64) {
        match self {
            Self::Clean(c) => c.approve(&id),
            Self::Buggy(c) => c.approve(&id),
        }
    }

    fn release(&self, id: u64) {
        match self {
            Self::Clean(c) => c.release(&id),
            Self::Buggy(c) => c.release(&id),
        }
    }

    fn refund(&self, id: u64) {
        match self {
            Self::Clean(c) => c.refund(&id),
            Self::Buggy(c) => c.refund(&id),
        }
    }

    fn extend_escrow_ttl(&self, id: u64) {
        match self {
            Self::Clean(c) => c.extend_escrow_ttl(&id),
            Self::Buggy(_) => {}
        }
    }

    fn locked(&self) -> i128 {
        match self {
            Self::Clean(c) => c.locked(),
            Self::Buggy(c) => c.locked(),
        }
    }

    fn released(&self) -> i128 {
        match self {
            Self::Clean(c) => c.released(),
            Self::Buggy(c) => c.released(),
        }
    }

    fn refunded(&self) -> i128 {
        match self {
            Self::Clean(c) => c.refunded(),
            Self::Buggy(c) => c.refunded(),
        }
    }

    fn held(&self) -> i128 {
        match self {
            Self::Clean(c) => c.held(),
            Self::Buggy(c) => c.held(),
        }
    }
}

/// Inspects raw Soroban host storage entries (without triggering Recording-mode auto-restore)
/// and returns whether any persistent `Escrow(id)` entry has `live_until_ledger < current_seq`.
fn has_expired_escrow_entry(env: &Env, current_seq: u32) -> bool {
    let entries = match env.host().get_stored_entries() {
        Ok(e) => e,
        Err(_) => return false,
    };
    for (key, maybe_val) in entries {
        if let Some((_entry, Some(live_until))) = maybe_val {
            let dbg = format!("{:?}", key);
            if dbg.contains("Persistent") && dbg.contains("Escrow") && live_until < current_seq {
                return true;
            }
        }
    }
    false
}

pub(crate) fn execute_sequence(
    variant: TargetVariant,
    spec: &CompiledSpec,
    events: &[SimEvent],
    max_horizon: u32,
) -> Result<(), InvariantFailure> {
    let env = Env::default();
    let contract_id = match variant {
        TargetVariant::Clean => env.register(EscrowContract, ()),
        TargetVariant::Buggy => env.register(BuggyEscrowContract, ()),
    };
    let client = match variant {
        TargetVariant::Clean => ContractClient::Clean(EscrowContractClient::new(&env, &contract_id)),
        TargetVariant::Buggy => {
            ContractClient::Buggy(BuggyEscrowContractClient::new(&env, &contract_id))
        }
    };

    let admin = Address::generate(&env);
    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);

    let start_seq: u32 = 100;
    env.ledger().with_mut(|li| {
        li.sequence_number = start_seq;
        li.timestamp = 1_700_000_000;
        li.min_persistent_entry_ttl = 1_000;
        li.max_entry_ttl = 1_200_000;
    });

    client.init(&admin, 500_000, 550_000);

    let mut ghost: BTreeMap<u64, GhostEscrow> = BTreeMap::new();
    let mut archived_ids: BTreeSet<u64> = BTreeSet::new();
    let mut trace: Vec<SequenceStepReport> = Vec::new();
    let mut last_deposit_seq: BTreeMap<u64, u32> = BTreeMap::new();

    for (idx, ev) in events.iter().enumerate() {
        let cur_seq = env.ledger().sequence();
        match ev {
            SimEvent::Deposit {
                id,
                amount,
                deadline_offset,
            } => {
                if !ghost.contains_key(id) && *amount > 0 {
                    let deadline = cur_seq.saturating_add(*deadline_offset);
                    client.deposit(*id, &depositor, &beneficiary, *amount, deadline);
                    ghost.insert(
                        *id,
                        GhostEscrow {
                            amount: *amount,
                            created_ledger: cur_seq,
                            deadline_ledger: deadline,
                            approved: false,
                            released: false,
                            refunded: false,
                        },
                    );
                    last_deposit_seq.insert(*id, cur_seq);
                    archived_ids.remove(id);
                    trace.push(SequenceStepReport {
                        step: idx + 1,
                        event_kind: ev.kind_label().to_string(),
                        description: ev.describe(),
                        ledger_sequence: cur_seq,
                    });
                }
            }
            SimEvent::Approve { id } => {
                if let Some(g) = ghost.get_mut(id) {
                    if !g.released && !g.refunded && !archived_ids.contains(id) {
                        client.approve(*id);
                        g.approved = true;
                        trace.push(SequenceStepReport {
                            step: idx + 1,
                            event_kind: ev.kind_label().to_string(),
                            description: ev.describe(),
                            ledger_sequence: cur_seq,
                        });
                    }
                }
            }
            SimEvent::Release { id } => {
                if let Some(g) = ghost.get_mut(id) {
                    if g.approved && !g.released && !g.refunded && !archived_ids.contains(id) {
                        client.release(*id);
                        g.released = true;
                        trace.push(SequenceStepReport {
                            step: idx + 1,
                            event_kind: ev.kind_label().to_string(),
                            description: ev.describe(),
                            ledger_sequence: cur_seq,
                        });
                    }
                }
            }
            SimEvent::Refund { id } => {
                if let Some(g) = ghost.get_mut(id) {
                    if cur_seq >= g.deadline_ledger && !g.released && !g.refunded {
                        if archived_ids.contains(id) {
                            trace.push(SequenceStepReport {
                                step: idx + 1,
                                event_kind: ev.kind_label().to_string(),
                                description: format!(
                                    "{} -> FAILED (Escrow({id}) was archived at ledger {cur_seq})",
                                    ev.describe()
                                ),
                                ledger_sequence: cur_seq,
                            });
                            let gap = cur_seq.saturating_sub(
                                *last_deposit_seq.get(id).unwrap_or(&g.created_ledger),
                            );
                            return Err(InvariantFailure {
                                invariant: "no_stranded_funds".to_string(),
                                time_scope: spec
                                    .invariants
                                    .iter()
                                    .find(|i| i.name == "no_stranded_funds")
                                    .map(|i| i.raw_time.clone())
                                    .unwrap_or_else(|| format!("advance {max_horizon} ledgers")),
                                reason: format!(
                                    "Escrow({id}) with {} held funds was archived after {} ledgers before refund() could execute",
                                    g.amount, gap
                                ),
                                ledger_gap: gap,
                                affected_entries: vec![format!("Escrow({id})")],
                                trace,
                            });
                        }
                        client.refund(*id);
                        g.refunded = true;
                        trace.push(SequenceStepReport {
                            step: idx + 1,
                            event_kind: ev.kind_label().to_string(),
                            description: ev.describe(),
                            ledger_sequence: cur_seq,
                        });
                    }
                }
            }
            SimEvent::ExtendTtl { id } => {
                if ghost.contains_key(id) && !archived_ids.contains(id) {
                    client.extend_escrow_ttl(*id);
                    trace.push(SequenceStepReport {
                        step: idx + 1,
                        event_kind: ev.kind_label().to_string(),
                        description: ev.describe(),
                        ledger_sequence: cur_seq,
                    });
                }
            }
            SimEvent::AdvanceLedgers { delta } => {
                let elapsed = cur_seq.saturating_sub(start_seq);
                let remaining = max_horizon.saturating_sub(elapsed);
                let capped_delta = (*delta).min(remaining);
                if capped_delta == 0 {
                    continue;
                }
                let new_seq = cur_seq.saturating_add(capped_delta);
                env.ledger().with_mut(|li| {
                    li.sequence_number = new_seq;
                    li.timestamp = li.timestamp.saturating_add(capped_delta as u64 * 5);
                });
                trace.push(SequenceStepReport {
                    step: idx + 1,
                    event_kind: ev.kind_label().to_string(),
                    description: format!("advance_ledgers(+{capped_delta} ledgers)"),
                    ledger_sequence: new_seq,
                });

                if has_expired_escrow_entry(&env, new_seq) {
                    for (&id, g) in &ghost {
                        if !g.released && !g.refunded && archived_ids.insert(id) {
                            trace.push(SequenceStepReport {
                                step: idx + 1,
                                event_kind: "ArchivalEvent".to_string(),
                                description: format!(
                                    "Escrow({id}) expired and archived (TTL exhausted at ledger {new_seq})"
                                ),
                                ledger_sequence: new_seq,
                            });
                        }
                    }
                }
            }
            SimEvent::RestoreEntry { id } => {
                if archived_ids.remove(id) {
                    trace.push(SequenceStepReport {
                        step: idx + 1,
                        event_kind: ev.kind_label().to_string(),
                        description: ev.describe(),
                        ledger_sequence: cur_seq,
                    });
                }
            }
        }

        let now_seq = env.ledger().sequence();
        for inv in &spec.invariants {
            let within_scope = match &inv.scope {
                TimeScope::Any => true,
                TimeScope::AdvanceLedgers(n) => now_seq.saturating_sub(start_seq) <= *n,
                TimeScope::AfterEvent(_) => !archived_ids.is_empty(),
            };
            if !within_scope {
                continue;
            }

            match inv.name.as_str() {
                "funds_conserved" => {
                    let locked = client.locked();
                    let released = client.released();
                    let refunded = client.refunded();
                    let held = client.held();
                    if locked != released + refunded + held {
                        return Err(InvariantFailure {
                            invariant: inv.name.clone(),
                            time_scope: inv.raw_time.clone(),
                            reason: format!(
                                "Accounting mismatch: locked ({locked}) != released ({released}) + refunded ({refunded}) + held ({held})"
                            ),
                            ledger_gap: now_seq.saturating_sub(start_seq),
                            affected_entries: vec!["Config".to_string()],
                            trace,
                        });
                    }
                }
                "release_gated_by_approval" => {
                    for (id, g) in &ghost {
                        if g.released && !g.approved {
                            return Err(InvariantFailure {
                                invariant: inv.name.clone(),
                                time_scope: inv.raw_time.clone(),
                                reason: format!("Escrow({id}) released without approval"),
                                ledger_gap: now_seq.saturating_sub(g.created_ledger),
                                affected_entries: vec![format!("Escrow({id})")],
                                trace,
                            });
                        }
                    }
                }
                "no_stranded_funds" => {
                    for (id, g) in &ghost {
                        if !g.released
                            && !g.refunded
                            && archived_ids.contains(id)
                            && now_seq >= g.deadline_ledger
                        {
                            let gap = now_seq.saturating_sub(
                                *last_deposit_seq.get(id).unwrap_or(&g.created_ledger),
                            );
                            return Err(InvariantFailure {
                                invariant: inv.name.clone(),
                                time_scope: inv.raw_time.clone(),
                                reason: format!(
                                    "Escrow({id}) with {} held funds was archived after {} ledgers, stranding funds past deadline",
                                    g.amount, gap
                                ),
                                ledger_gap: gap,
                                affected_entries: vec![format!("Escrow({id})")],
                                trace,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
    }

    Ok(())
}
