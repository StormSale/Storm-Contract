use soroban_sdk::{contracttype, Address, Env};

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudienceType {
    B2C = 0, // Consumer, Influencer & Creator Affiliate Programs
    B2B = 1, // Enterprise, Merchant & SaaS Partner Networks
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    Admin,
    Role(Address),
    Token,
    Paused,
    CampaignCount,
    Campaign(u32),
    Sale(u32, Address),
    CampaignOperator(u32, Address),
    SplitCount,
    Split(u32),
}

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoleType {
    Admin,
    Advertiser,
    Affiliate,
    Auditor,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Campaign {
    pub id: u32,
    pub advertiser: Address,
    pub commission_rate: u32, // basis points: 1..=10_000 (500 = 5%)
    pub clearing_period: u32, // seconds until a payout can be claimed
    pub budget: i128,         // remaining escrow budget locked in the contract
    pub active: bool,
    pub audience: AudienceType,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sale {
    pub amount: i128,
    pub commission: i128,
    pub timestamp: u64,
    pub claimed: bool,
    pub approved_by_auditor: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SplitRecipient {
    pub recipient: Address,
    pub share_bps: u32, // basis points summing to 10_000 across all recipients
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SplitRecord {
    pub id: u32,
    pub payer: Address,
    pub token: Address,
    pub total_amount: i128,
    pub recipient_count: u32,
    pub timestamp: u64,
}

pub const LEDGER_THRESHOLD: u32 = 100_000;
pub const LEDGER_EXTEND: u32 = 200_000;
pub const MAX_BPS: u32 = 10_000;
pub const MAX_SPLIT_RECIPIENTS: u32 = 25;

pub fn extend_instance_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(LEDGER_THRESHOLD, LEDGER_EXTEND);
}

pub fn get_admin(env: &Env) -> Option<Address> {
    extend_instance_ttl(env);
    env.storage().instance().get(&DataKey::Admin)
}

pub fn get_token_address(env: &Env) -> Option<Address> {
    extend_instance_ttl(env);
    env.storage().instance().get(&DataKey::Token)
}

pub fn is_paused(env: &Env) -> bool {
    extend_instance_ttl(env);
    env.storage()
        .instance()
        .get(&DataKey::Paused)
        .unwrap_or(false)
}

pub fn set_paused(env: &Env, paused: bool) {
    env.storage().instance().set(&DataKey::Paused, &paused);
    extend_instance_ttl(env);
}

pub fn get_role(env: &Env, account: &Address) -> RoleType {
    let key = DataKey::Role(account.clone());
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, LEDGER_THRESHOLD, LEDGER_EXTEND);
        return env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or(RoleType::Affiliate);
    }
    RoleType::Affiliate
}

pub fn set_role(env: &Env, account: &Address, role: RoleType) {
    let key = DataKey::Role(account.clone());
    env.storage().persistent().set(&key, &role);
    env.storage()
        .persistent()
        .extend_ttl(&key, LEDGER_THRESHOLD, LEDGER_EXTEND);
}

pub fn remove_role(env: &Env, account: &Address) {
    let key = DataKey::Role(account.clone());
    if env.storage().persistent().has(&key) {
        env.storage().persistent().remove(&key);
    }
}

pub fn get_campaign(env: &Env, id: u32) -> Option<Campaign> {
    let key = DataKey::Campaign(id);
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, LEDGER_THRESHOLD, LEDGER_EXTEND);
    }
    env.storage().persistent().get(&key)
}

pub fn set_campaign(env: &Env, id: u32, campaign: &Campaign) {
    let key = DataKey::Campaign(id);
    env.storage().persistent().set(&key, campaign);
    env.storage()
        .persistent()
        .extend_ttl(&key, LEDGER_THRESHOLD, LEDGER_EXTEND);
}

pub fn get_sale(env: &Env, campaign_id: u32, affiliate: &Address) -> Option<Sale> {
    let key = DataKey::Sale(campaign_id, affiliate.clone());
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, LEDGER_THRESHOLD, LEDGER_EXTEND);
    }
    env.storage().persistent().get(&key)
}

pub fn set_sale(env: &Env, campaign_id: u32, affiliate: &Address, sale: &Sale) {
    let key = DataKey::Sale(campaign_id, affiliate.clone());
    env.storage().persistent().set(&key, sale);
    env.storage()
        .persistent()
        .extend_ttl(&key, LEDGER_THRESHOLD, LEDGER_EXTEND);
}

pub fn is_campaign_operator(env: &Env, campaign_id: u32, operator: &Address) -> bool {
    let key = DataKey::CampaignOperator(campaign_id, operator.clone());
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, LEDGER_THRESHOLD, LEDGER_EXTEND);
    }
    env.storage().persistent().get(&key).unwrap_or(false)
}

pub fn set_campaign_operator(env: &Env, campaign_id: u32, operator: &Address, approved: bool) {
    let key = DataKey::CampaignOperator(campaign_id, operator.clone());
    if approved {
        env.storage().persistent().set(&key, &true);
        env.storage()
            .persistent()
            .extend_ttl(&key, LEDGER_THRESHOLD, LEDGER_EXTEND);
    } else {
        env.storage().persistent().remove(&key);
    }
}

pub fn get_split(env: &Env, id: u32) -> Option<SplitRecord> {
    let key = DataKey::Split(id);
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, LEDGER_THRESHOLD, LEDGER_EXTEND);
    }
    env.storage().persistent().get(&key)
}

pub fn set_split(env: &Env, id: u32, record: &SplitRecord) {
    let key = DataKey::Split(id);
    env.storage().persistent().set(&key, record);
    env.storage()
        .persistent()
        .extend_ttl(&key, LEDGER_THRESHOLD, LEDGER_EXTEND);
}
