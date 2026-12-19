#![no_std]
mod types;

use soroban_sdk::{contract, contractimpl, Address, Env};
pub use types::{ConfigData, DataKey, EscrowRecord};

#[contract]
pub struct EscrowContract;

#[contractimpl]
impl EscrowContract {
    pub fn init(env: Env, admin: Address, ttl_threshold: u32, ttl_extend_to: u32) {
        let cfg = ConfigData {
            admin,
            total_locked: 0,
            total_released: 0,
            total_refunded: 0,
            total_held: 0,
            ttl_threshold,
            ttl_extend_to,
        };
        env.storage().instance().set(&DataKey::Config, &cfg);
        env.storage().instance().extend_ttl(ttl_threshold, ttl_extend_to);
    }

    pub fn deposit(
        env: Env,
        id: u64,
        depositor: Address,
        beneficiary: Address,
        amount: i128,
        deadline_ledger: u32,
    ) {
        assert!(amount > 0, "amount must be positive");
        assert!(
            !env.storage().persistent().has(&DataKey::Escrow(id)),
            "escrow already exists"
        );

        let mut cfg: ConfigData = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .expect("config missing");
        env.storage()
            .instance()
            .extend_ttl(cfg.ttl_threshold, cfg.ttl_extend_to);

        let record = EscrowRecord {
            id,
            depositor,
            beneficiary,
            amount,
            deadline_ledger,
            approved: false,
            released: false,
            refunded: false,
        };

        env.storage().persistent().set(&DataKey::Escrow(id), &record);
        env.storage()
            .persistent()
            .extend_ttl(&DataKey::Escrow(id), cfg.ttl_threshold, cfg.ttl_extend_to);

        cfg.total_locked += amount;
        cfg.total_held += amount;
        env.storage().instance().set(&DataKey::Config, &cfg);
    }

    pub fn approve(env: Env, id: u64) {
        let cfg: ConfigData = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .expect("config missing");
        env.storage()
            .instance()
            .extend_ttl(cfg.ttl_threshold, cfg.ttl_extend_to);

        env.storage()
            .persistent()
            .extend_ttl(&DataKey::Escrow(id), cfg.ttl_threshold, cfg.ttl_extend_to);
        let mut record: EscrowRecord = env
            .storage()
            .persistent()
            .get(&DataKey::Escrow(id))
            .expect("escrow missing");
        assert!(!record.released && !record.refunded, "escrow already settled");

        record.approved = true;
        env.storage().persistent().set(&DataKey::Escrow(id), &record);
        env.storage()
            .persistent()
            .extend_ttl(&DataKey::Escrow(id), cfg.ttl_threshold, cfg.ttl_extend_to);
    }

    pub fn release(env: Env, id: u64) {
        let mut cfg: ConfigData = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .expect("config missing");
        env.storage()
            .instance()
            .extend_ttl(cfg.ttl_threshold, cfg.ttl_extend_to);

        env.storage()
            .persistent()
            .extend_ttl(&DataKey::Escrow(id), cfg.ttl_threshold, cfg.ttl_extend_to);
        let mut record: EscrowRecord = env
            .storage()
            .persistent()
            .get(&DataKey::Escrow(id))
            .expect("escrow missing");
        assert!(record.approved, "release requires approval");
        assert!(!record.released && !record.refunded, "escrow already settled");

        record.released = true;
        cfg.total_released += record.amount;
        cfg.total_held -= record.amount;

        env.storage().persistent().set(&DataKey::Escrow(id), &record);
        env.storage()
            .persistent()
            .extend_ttl(&DataKey::Escrow(id), cfg.ttl_threshold, cfg.ttl_extend_to);
        env.storage().instance().set(&DataKey::Config, &cfg);
    }

    pub fn refund(env: Env, id: u64) {
        let mut cfg: ConfigData = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .expect("config missing");
        env.storage()
            .instance()
            .extend_ttl(cfg.ttl_threshold, cfg.ttl_extend_to);

        env.storage()
            .persistent()
            .extend_ttl(&DataKey::Escrow(id), cfg.ttl_threshold, cfg.ttl_extend_to);
        let mut record: EscrowRecord = env
            .storage()
            .persistent()
            .get(&DataKey::Escrow(id))
            .expect("escrow missing");
        assert!(
            env.ledger().sequence() >= record.deadline_ledger,
            "deadline not reached"
        );
        assert!(!record.released && !record.refunded, "escrow already settled");

        record.refunded = true;
        cfg.total_refunded += record.amount;
        cfg.total_held -= record.amount;

        env.storage().persistent().set(&DataKey::Escrow(id), &record);
        env.storage()
            .persistent()
            .extend_ttl(&DataKey::Escrow(id), cfg.ttl_threshold, cfg.ttl_extend_to);
        env.storage().instance().set(&DataKey::Config, &cfg);
    }

    pub fn extend_escrow_ttl(env: Env, id: u64) {
        let cfg: ConfigData = env
            .storage()
            .instance()
            .get(&DataKey::Config)
            .expect("config missing");
        env.storage()
            .instance()
            .extend_ttl(cfg.ttl_threshold, cfg.ttl_extend_to);
        if env.storage().persistent().has(&DataKey::Escrow(id)) {
            env.storage()
                .persistent()
                .extend_ttl(&DataKey::Escrow(id), cfg.ttl_threshold, cfg.ttl_extend_to);
        }
    }

    pub fn locked(env: Env) -> i128 {
        env.storage()
            .instance()
            .get::<_, ConfigData>(&DataKey::Config)
            .map(|c| c.total_locked)
            .unwrap_or(0)
    }

    pub fn released(env: Env) -> i128 {
        env.storage()
            .instance()
            .get::<_, ConfigData>(&DataKey::Config)
            .map(|c| c.total_released)
            .unwrap_or(0)
    }

    pub fn refunded(env: Env) -> i128 {
        env.storage()
            .instance()
            .get::<_, ConfigData>(&DataKey::Config)
            .map(|c| c.total_refunded)
            .unwrap_or(0)
    }

    pub fn held(env: Env) -> i128 {
        env.storage()
            .instance()
            .get::<_, ConfigData>(&DataKey::Config)
            .map(|c| c.total_held)
            .unwrap_or(0)
    }

    pub fn is_recoverable(env: Env, id: u64) -> bool {
        env.storage().persistent().has(&DataKey::Escrow(id))
    }

    pub fn get_escrow(env: Env, id: u64) -> Option<EscrowRecord> {
        env.storage().persistent().get(&DataKey::Escrow(id))
    }
}
