use crate::admin::require_not_paused;
use crate::errors::Error;
use crate::storage::{
    extend_instance_ttl, set_split, DataKey, SplitRecipient, SplitRecord, MAX_BPS,
    MAX_SPLIT_RECIPIENTS,
};
use soroban_sdk::{symbol_short, token, Address, Env, Vec};

/// Atomically split `total_amount` of ANY Stellar asset (XLM, USDC, EURC, etc.)
/// across 1..=25 recipients (e.g. hackathon teams, bounties, project contributors,
/// or temporary Stellar receive accounts).
///
/// Shares are specified in basis points (`share_bps`) and must sum to exactly `10_000` (100%).
/// Any integer rounding remainder is added to the final recipient so zero dust is lost.
pub fn execute_split(
    env: Env,
    payer: Address,
    token_addr: Address,
    total_amount: i128,
    recipients: Vec<SplitRecipient>,
) -> Result<u32, Error> {
    require_not_paused(&env)?;
    payer.require_auth();

    if total_amount <= 0 {
        return Err(Error::InvalidAmount);
    }

    let count = recipients.len();
    if count == 0 || count > MAX_SPLIT_RECIPIENTS {
        return Err(Error::InvalidSplitConfig);
    }

    let mut total_bps: u32 = 0;
    for entry in recipients.iter() {
        if entry.share_bps == 0 {
            return Err(Error::InvalidSplitConfig);
        }
        total_bps = total_bps
            .checked_add(entry.share_bps)
            .ok_or(Error::Overflow)?;
    }

    if total_bps != MAX_BPS {
        return Err(Error::InvalidSplitConfig);
    }

    let split_count: u32 = env
        .storage()
        .instance()
        .get(&DataKey::SplitCount)
        .unwrap_or(0);
    let next_split_id = split_count.checked_add(1).ok_or(Error::Overflow)?;

    let client = token::Client::new(&env, &token_addr);
    let mut distributed: i128 = 0;

    for (idx, entry) in recipients.iter().enumerate() {
        let is_last = (idx as u32) + 1 == count;
        let share_amount = if is_last {
            total_amount
                .checked_sub(distributed)
                .ok_or(Error::Overflow)?
        } else {
            total_amount
                .checked_mul(entry.share_bps as i128)
                .ok_or(Error::Overflow)?
                .checked_div(MAX_BPS as i128)
                .ok_or(Error::Overflow)?
        };

        if share_amount > 0 {
            client.transfer(&payer, &entry.recipient, &share_amount);
            distributed = distributed
                .checked_add(share_amount)
                .ok_or(Error::Overflow)?;
        }
    }

    let record = SplitRecord {
        id: next_split_id,
        payer: payer.clone(),
        token: token_addr.clone(),
        total_amount,
        recipient_count: count,
        timestamp: env.ledger().timestamp(),
    };

    set_split(&env, next_split_id, &record);
    env.storage()
        .instance()
        .set(&DataKey::SplitCount, &next_split_id);
    extend_instance_ttl(&env);

    env.events().publish(
        (symbol_short!("split"), symbol_short!("executed")),
        (next_split_id, payer, token_addr, total_amount, count),
    );

    Ok(next_split_id)
}
