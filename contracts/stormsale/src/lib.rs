#![no_std]

mod admin;
mod affiliate;
mod campaign;
mod errors;
mod split;
mod storage;

#[cfg(test)]
mod test;

use errors::Error;
use soroban_sdk::{contract, contractimpl, Address, Env, Vec};
use storage::{AudienceType, Campaign, RoleType, Sale, SplitRecipient, SplitRecord};

#[contract]
pub struct StormSaleContract;

#[contractimpl]
impl StormSaleContract {
    /// Initialize the contract with an admin and the default escrow token address (e.g. XLM SAC)
    pub fn init(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        admin::init(env, admin, token)
    }

    /// Grant a role to an address (Admin only)
    pub fn grant_role(
        env: Env,
        admin: Address,
        target: Address,
        role: RoleType,
    ) -> Result<(), Error> {
        admin::grant_role(env, admin, target, role)
    }

    /// Revoke an elevated role from an address, returning it to default Affiliate (Admin only)
    pub fn revoke_role(env: Env, admin: Address, target: Address) -> Result<(), Error> {
        admin::revoke_role(env, admin, target)
    }

    /// Rotate contract ownership to a new admin address (Current Admin only)
    pub fn transfer_admin(
        env: Env,
        current_admin: Address,
        new_admin: Address,
    ) -> Result<(), Error> {
        admin::transfer_admin(env, current_admin, new_admin)
    }

    /// Emergency pause / unpause switch for state-mutating operations (Admin only)
    pub fn set_paused(env: Env, admin: Address, paused: bool) -> Result<(), Error> {
        admin::set_paused(env, admin, paused)
    }

    /// Read whether the contract is currently paused
    pub fn is_paused(env: Env) -> bool {
        storage::is_paused(&env)
    }

    /// Read the role assigned to an account (defaults to Affiliate)
    pub fn get_role(env: Env, account: Address) -> RoleType {
        storage::get_role(&env, &account)
    }

    /// Create a new affiliate campaign (Advertiser only, default B2C)
    pub fn create_campaign(
        env: Env,
        advertiser: Address,
        commission_rate: u32,
        clearing_period: u32,
        budget: i128,
    ) -> Result<u32, Error> {
        campaign::create_campaign(env, advertiser, commission_rate, clearing_period, budget)
    }

    /// Create a targeted affiliate campaign (Advertiser only, explicit B2B or B2C)
    pub fn create_targeted_campaign(
        env: Env,
        advertiser: Address,
        commission_rate: u32,
        clearing_period: u32,
        budget: i128,
        audience: AudienceType,
    ) -> Result<u32, Error> {
        campaign::create_targeted_campaign(
            env,
            advertiser,
            commission_rate,
            clearing_period,
            budget,
            audience,
        )
    }

    /// Authorize or revoke a B2B team operator to log sales on behalf of an advertiser
    pub fn set_campaign_operator(
        env: Env,
        advertiser: Address,
        campaign_id: u32,
        operator: Address,
        approved: bool,
    ) -> Result<(), Error> {
        campaign::set_campaign_operator(env, advertiser, campaign_id, operator, approved)
    }

    /// Check if an address is an authorized operator for a campaign
    pub fn is_operator(env: Env, campaign_id: u32, operator: Address) -> bool {
        storage::is_campaign_operator(&env, campaign_id, &operator)
    }

    /// Top up the budget of an existing campaign (Advertiser only)
    pub fn top_up_budget(
        env: Env,
        advertiser: Address,
        campaign_id: u32,
        amount: i128,
    ) -> Result<(), Error> {
        campaign::top_up_budget(env, advertiser, campaign_id, amount)
    }

    /// Refund remaining escrow budget and close campaign (Advertiser only)
    pub fn refund_escrow(env: Env, advertiser: Address, campaign_id: u32) -> Result<i128, Error> {
        campaign::refund_escrow(env, advertiser, campaign_id)
    }

    /// Log a sale (Advertiser or authorized B2B Operator)
    pub fn log_sale(
        env: Env,
        advertiser: Address,
        campaign_id: u32,
        affiliate: Address,
        amount: i128,
    ) -> Result<(), Error> {
        affiliate::log_sale(env, advertiser, campaign_id, affiliate, amount)
    }

    /// Auditor approves a sale
    pub fn audit_sale(
        env: Env,
        auditor: Address,
        campaign_id: u32,
        affiliate: Address,
    ) -> Result<(), Error> {
        affiliate::audit_sale(env, auditor, campaign_id, affiliate)
    }

    /// Affiliate claims payout
    pub fn claim_payout(env: Env, affiliate: Address, campaign_id: u32) -> Result<(), Error> {
        affiliate::claim_payout(env, affiliate, campaign_id)
    }

    /// Atomically split any Stellar asset (XLM, USDC, EURC, etc.) across a team/hackathon group
    pub fn execute_split(
        env: Env,
        payer: Address,
        token: Address,
        total_amount: i128,
        recipients: Vec<SplitRecipient>,
    ) -> Result<u32, Error> {
        split::execute_split(env, payer, token, total_amount, recipients)
    }

    /// Get campaign metadata
    pub fn get_campaign(env: Env, campaign_id: u32) -> Result<Campaign, Error> {
        storage::get_campaign(&env, campaign_id).ok_or(Error::CampaignNotFound)
    }

    /// Get sale metadata
    pub fn get_sale(env: Env, campaign_id: u32, affiliate: Address) -> Result<Sale, Error> {
        storage::get_sale(&env, campaign_id, &affiliate).ok_or(Error::SaleNotFound)
    }

    /// Get executed split receipt metadata
    pub fn get_split(env: Env, split_id: u32) -> Result<SplitRecord, Error> {
        storage::get_split(&env, split_id).ok_or(Error::InvalidSplitConfig)
    }
}
