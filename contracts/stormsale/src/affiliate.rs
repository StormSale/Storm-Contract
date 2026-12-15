use crate::admin::{check_role, require_not_paused};
use crate::errors::Error;
use crate::storage::{
    get_campaign, get_sale, get_token_address, set_campaign, set_sale, RoleType, Sale, MAX_BPS,
};
use soroban_sdk::{symbol_short, token, Address, Env};

/// Log a sale (Advertiser or authorized B2B Campaign Operator).
/// If an unclaimed sale already exists for `(campaign_id, affiliate)`, accumulates the
/// new sale amount and commission safely instead of overwriting prior unpaid earnings.
pub fn log_sale(
    env: Env,
    caller: Address,
    campaign_id: u32,
    affiliate: Address,
    amount: i128,
) -> Result<(), Error> {
    require_not_paused(&env)?;
    caller.require_auth();

    let mut campaign = get_campaign(&env, campaign_id).ok_or(Error::CampaignNotFound)?;

    let is_authorized = campaign.advertiser == caller
        || crate::storage::is_campaign_operator(&env, campaign_id, &caller);

    if !is_authorized {
        return Err(Error::Unauthorized);
    }

    if !campaign.active {
        return Err(Error::CampaignInactive);
    }

    if amount <= 0 {
        return Err(Error::InvalidAmount);
    }

    // Checked commission calculation (e.g., 500 = 5%)
    let commission = amount
        .checked_mul(campaign.commission_rate as i128)
        .ok_or(Error::Overflow)?
        .checked_div(MAX_BPS as i128)
        .ok_or(Error::Overflow)?;

    if commission <= 0 {
        return Err(Error::InvalidAmount);
    }

    if campaign.budget < commission {
        return Err(Error::InsufficientBudget);
    }

    // Deduct the commission from the campaign's escrow budget
    campaign.budget = campaign
        .budget
        .checked_sub(commission)
        .ok_or(Error::Overflow)?;
    set_campaign(&env, campaign_id, &campaign);

    let timestamp = env.ledger().timestamp();
    let sale = match get_sale(&env, campaign_id, &affiliate) {
        Some(existing) if !existing.claimed => Sale {
            amount: existing.amount.checked_add(amount).ok_or(Error::Overflow)?,
            commission: existing
                .commission
                .checked_add(commission)
                .ok_or(Error::Overflow)?,
            timestamp,
            claimed: false,
            approved_by_auditor: false, // Re-audit required when new volume is added
        },
        _ => Sale {
            amount,
            commission,
            timestamp,
            claimed: false,
            approved_by_auditor: false,
        },
    };

    set_sale(&env, campaign_id, &affiliate, &sale);

    env.events().publish(
        (symbol_short!("sale"), symbol_short!("logged")),
        (campaign_id, affiliate, amount, commission),
    );

    Ok(())
}

/// Auditor approves a sale
pub fn audit_sale(
    env: Env,
    auditor: Address,
    campaign_id: u32,
    affiliate: Address,
) -> Result<(), Error> {
    require_not_paused(&env)?;
    auditor.require_auth();
    check_role(&env, &auditor, RoleType::Auditor)?;

    let mut sale = get_sale(&env, campaign_id, &affiliate).ok_or(Error::SaleNotFound)?;
    if sale.claimed {
        return Err(Error::SaleAlreadyClaimed);
    }

    sale.approved_by_auditor = true;
    set_sale(&env, campaign_id, &affiliate, &sale);

    env.events().publish(
        (symbol_short!("sale"), symbol_short!("audited")),
        (campaign_id, affiliate),
    );

    Ok(())
}

/// Affiliate claims cleared & audited commission payout from escrow
pub fn claim_payout(env: Env, affiliate: Address, campaign_id: u32) -> Result<(), Error> {
    require_not_paused(&env)?;
    affiliate.require_auth();

    let campaign = get_campaign(&env, campaign_id).ok_or(Error::CampaignNotFound)?;
    let mut sale = get_sale(&env, campaign_id, &affiliate).ok_or(Error::SaleNotFound)?;

    if sale.claimed {
        return Err(Error::SaleAlreadyClaimed);
    }

    if !sale.approved_by_auditor {
        return Err(Error::SaleNotAudited);
    }

    let unlock_time = sale
        .timestamp
        .checked_add(campaign.clearing_period as u64)
        .ok_or(Error::Overflow)?;
    let current_time = env.ledger().timestamp();
    if current_time < unlock_time {
        return Err(Error::ClearingPeriodNotMet);
    }

    let token_addr = get_token_address(&env).ok_or(Error::NotInitialized)?;
    let client = token::Client::new(&env, &token_addr);

    // Checks-Effects-Interactions: mark as claimed before external token transfer
    let payout_amount = sale.commission;
    sale.claimed = true;
    set_sale(&env, campaign_id, &affiliate, &sale);

    client.transfer(&env.current_contract_address(), &affiliate, &payout_amount);

    env.events().publish(
        (symbol_short!("payout"), symbol_short!("claimed")),
        (campaign_id, affiliate, payout_amount),
    );

    Ok(())
}
