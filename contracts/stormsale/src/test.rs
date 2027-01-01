#![cfg(test)]
#![allow(clippy::inconsistent_digit_grouping)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    token, Address, Env,
};

fn setup_test_env<'a>() -> (
    Env,
    StormSaleContractClient<'a>,
    Address, // admin
    Address, // token_admin
    Address, // token_address
    token::Client<'a>,
    token::StellarAssetClient<'a>,
) {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(StormSaleContract, ());
    let client = StormSaleContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = token_contract.address();

    let token_client = token::Client::new(&env, &token_address);
    let token_asset_client = token::StellarAssetClient::new(&env, &token_address);

    (
        env,
        client,
        admin,
        token_admin,
        token_address,
        token_client,
        token_asset_client,
    )
}

#[test]
fn test_init_and_role_management() {
    let (env, client, admin, _t_admin, token_address, _tc, _tac) = setup_test_env();

    let advertiser = Address::generate(&env);
    let auditor = Address::generate(&env);

    // Initialize the contract
    client.init(&admin, &token_address);

    // Grant roles
    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);
    client.grant_role(&admin, &auditor, &RoleType::Auditor);

    // Verify initializing again fails with AlreadyInitialized error
    let res = client.try_init(&admin, &token_address);
    assert_eq!(res, Err(Ok(Error::AlreadyInitialized)));
}

#[test]
fn test_create_campaign_without_advertiser_role() {
    let (env, client, admin, _t_admin, token_address, _tc, _tac) = setup_test_env();
    let non_advertiser = Address::generate(&env);

    client.init(&admin, &token_address);

    // Attempting to create campaign without Advertiser role should fail
    let res = client.try_create_campaign(&non_advertiser, &1000u32, &604800u32, &100_0000000i128);
    assert_eq!(res, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_create_campaign_and_escrow_deposit() {
    let (env, client, admin, _t_admin, token_address, token_client, token_asset_client) =
        setup_test_env();

    client.init(&admin, &token_address);

    let advertiser = Address::generate(&env);
    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);

    let budget = 5_000_0000000i128; // 5,000 XLM in stroops
    token_asset_client.mint(&advertiser, &10_000_0000000i128);

    let campaign_id = client.create_campaign(
        &advertiser,
        &1000u32,   // 10% commission rate (1000 bps)
        &604800u32, // 7 days clearing period
        &budget,
    );

    assert_eq!(campaign_id, 1);
    assert_eq!(token_client.balance(&advertiser), 5_000_0000000i128);
    assert_eq!(token_client.balance(&client.address), 5_000_0000000i128);

    let campaign = client.get_campaign(&campaign_id);
    assert_eq!(campaign.id, 1);
    assert_eq!(campaign.advertiser, advertiser);
    assert_eq!(campaign.commission_rate, 1000);
    assert_eq!(campaign.clearing_period, 604800);
    assert_eq!(campaign.budget, budget);
    assert!(campaign.active);
}

#[test]
fn test_top_up_budget() {
    let (env, client, admin, _t_admin, token_address, token_client, token_asset_client) =
        setup_test_env();

    client.init(&admin, &token_address);

    let advertiser = Address::generate(&env);
    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);

    token_asset_client.mint(&advertiser, &10_000_0000000i128);

    let campaign_id = client.create_campaign(&advertiser, &1000u32, &604800u32, &5_000_0000000i128);

    // Top up with 2,000 XLM
    client.top_up_budget(&advertiser, &campaign_id, &2_000_0000000i128);

    assert_eq!(token_client.balance(&advertiser), 3_000_0000000i128);
    assert_eq!(token_client.balance(&client.address), 7_000_0000000i128);

    let campaign = client.get_campaign(&campaign_id);
    assert_eq!(campaign.budget, 7_000_0000000i128);

    // Unauthorized top-up rejection
    let stranger = Address::generate(&env);
    let res = client.try_top_up_budget(&stranger, &campaign_id, &1_000_0000000i128);
    assert_eq!(res, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_log_sale_and_budget_deduction() {
    let (env, client, admin, _t_admin, token_address, _token_client, token_asset_client) =
        setup_test_env();

    client.init(&admin, &token_address);

    let advertiser = Address::generate(&env);
    let affiliate = Address::generate(&env);
    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);

    token_asset_client.mint(&advertiser, &5_000_0000000i128);
    let campaign_id = client.create_campaign(
        &advertiser,
        &1000u32, // 10%
        &604800u32,
        &5_000_0000000i128,
    );

    // Sale of 1,000 XLM -> 10% commission = 100 XLM (100_0000000 stroops)
    let sale_amount = 1_000_0000000i128;
    client.log_sale(&advertiser, &campaign_id, &affiliate, &sale_amount);

    let campaign = client.get_campaign(&campaign_id);
    assert_eq!(campaign.budget, 4_900_0000000i128); // 5000 - 100

    let sale = client.get_sale(&campaign_id, &affiliate);
    assert_eq!(sale.amount, sale_amount);
    assert_eq!(sale.commission, 100_0000000i128);
    assert!(!sale.claimed);
    assert!(!sale.approved_by_auditor);
}

#[test]
fn test_log_sale_insufficient_budget() {
    let (env, client, admin, _t_admin, token_address, _tc, token_asset_client) = setup_test_env();

    client.init(&admin, &token_address);

    let advertiser = Address::generate(&env);
    let affiliate = Address::generate(&env);
    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);

    token_asset_client.mint(&advertiser, &100_0000000i128);
    let campaign_id = client.create_campaign(
        &advertiser,
        &1000u32, // 10%
        &604800u32,
        &100_0000000i128, // Only 100 XLM budget
    );

    // Sale of 2,000 XLM -> 10% = 200 XLM commission > 100 XLM budget
    let res = client.try_log_sale(&advertiser, &campaign_id, &affiliate, &2_000_0000000i128);
    assert_eq!(res, Err(Ok(Error::InsufficientBudget)));
}

#[test]
fn test_full_audit_and_claim_payout_flow() {
    let (env, client, admin, _t_admin, token_address, token_client, token_asset_client) =
        setup_test_env();

    client.init(&admin, &token_address);

    let advertiser = Address::generate(&env);
    let affiliate = Address::generate(&env);
    let auditor = Address::generate(&env);

    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);
    client.grant_role(&admin, &auditor, &RoleType::Auditor);

    token_asset_client.mint(&advertiser, &1_000_0000000i128);
    let clearing_period = 3600u32; // 1 hour
    let campaign_id = client.create_campaign(
        &advertiser,
        &500u32, // 5%
        &clearing_period,
        &1_000_0000000i128,
    );

    // Log sale: 1,000 XLM -> 5% commission = 50 XLM (50_0000000 stroops)
    client.log_sale(&advertiser, &campaign_id, &affiliate, &1_000_0000000i128);

    // 1. Attempt claim without auditor approval -> SaleNotAudited
    let fail_audit = client.try_claim_payout(&affiliate, &campaign_id);
    assert_eq!(fail_audit, Err(Ok(Error::SaleNotAudited)));

    // 2. Auditor approves sale
    client.audit_sale(&auditor, &campaign_id, &affiliate);
    let audited_sale = client.get_sale(&campaign_id, &affiliate);
    assert!(audited_sale.approved_by_auditor);

    // 3. Attempt claim before clearing period -> ClearingPeriodNotMet
    let fail_clearing = client.try_claim_payout(&affiliate, &campaign_id);
    assert_eq!(fail_clearing, Err(Ok(Error::ClearingPeriodNotMet)));

    // 4. Advance ledger timestamp past clearing period
    env.ledger().with_mut(|li| {
        li.timestamp += clearing_period as u64 + 10;
    });

    // 5. Successful claim
    client.claim_payout(&affiliate, &campaign_id);

    assert_eq!(token_client.balance(&affiliate), 50_0000000i128);
    let claimed_sale = client.get_sale(&campaign_id, &affiliate);
    assert!(claimed_sale.claimed);

    // 6. Double claim rejected -> SaleAlreadyClaimed
    let fail_double = client.try_claim_payout(&affiliate, &campaign_id);
    assert_eq!(fail_double, Err(Ok(Error::SaleAlreadyClaimed)));
}

#[test]
fn test_refund_escrow_flow() {
    let (env, client, admin, _t_admin, token_address, token_client, token_asset_client) =
        setup_test_env();

    client.init(&admin, &token_address);

    let advertiser = Address::generate(&env);
    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);

    let initial_budget = 5_000_0000000i128;
    token_asset_client.mint(&advertiser, &initial_budget);

    let campaign_id = client.create_campaign(&advertiser, &1000u32, &604800u32, &initial_budget);

    assert_eq!(token_client.balance(&advertiser), 0);

    // Stranger cannot refund
    let stranger = Address::generate(&env);
    let fail_stranger = client.try_refund_escrow(&stranger, &campaign_id);
    assert_eq!(fail_stranger, Err(Ok(Error::Unauthorized)));

    // Advertiser refunds escrow
    let refunded = client.refund_escrow(&advertiser, &campaign_id);
    assert_eq!(refunded, initial_budget);

    assert_eq!(token_client.balance(&advertiser), initial_budget);
    assert_eq!(token_client.balance(&client.address), 0);

    let campaign = client.get_campaign(&campaign_id);
    assert_eq!(campaign.budget, 0);
    assert!(!campaign.active);

    // Once inactive, cannot top up or log sales
    let affiliate = Address::generate(&env);
    let fail_sale = client.try_log_sale(&advertiser, &campaign_id, &affiliate, &1_000_0000000i128);
    assert_eq!(fail_sale, Err(Ok(Error::CampaignInactive)));

    let fail_topup = client.try_top_up_budget(&advertiser, &campaign_id, &1_000_0000000i128);
    assert_eq!(fail_topup, Err(Ok(Error::CampaignInactive)));
}

#[test]
fn test_targeted_campaign_b2b_and_b2c() {
    let (env, client, admin, _t_admin, token_address, _tc, token_asset_client) = setup_test_env();
    client.init(&admin, &token_address);

    let advertiser = Address::generate(&env);
    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);
    token_asset_client.mint(&advertiser, &10_000_0000000i128);

    // Default create_campaign targets B2C
    let b2c_id = client.create_campaign(&advertiser, &1000u32, &604800u32, &2_000_0000000i128);
    let b2c_campaign = client.get_campaign(&b2c_id);
    assert_eq!(b2c_campaign.audience, AudienceType::B2C);

    // Explicit B2B targeted campaign
    let b2b_id = client.create_targeted_campaign(
        &advertiser,
        &500u32,
        &1209600u32,
        &5_000_0000000i128,
        &AudienceType::B2B,
    );
    let b2b_campaign = client.get_campaign(&b2b_id);
    assert_eq!(b2b_campaign.audience, AudienceType::B2B);
}

#[test]
fn test_b2b_campaign_operator_delegation() {
    let (env, client, admin, _t_admin, token_address, _tc, token_asset_client) = setup_test_env();
    client.init(&admin, &token_address);

    let advertiser = Address::generate(&env);
    let operator = Address::generate(&env);
    let affiliate = Address::generate(&env);
    let stranger = Address::generate(&env);

    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);
    token_asset_client.mint(&advertiser, &5_000_0000000i128);

    let campaign_id = client.create_targeted_campaign(
        &advertiser,
        &1000u32,
        &604800u32,
        &5_000_0000000i128,
        &AudienceType::B2B,
    );

    // Unapproved operator cannot log sale
    let res_fail = client.try_log_sale(&operator, &campaign_id, &affiliate, &1_000_0000000i128);
    assert_eq!(res_fail, Err(Ok(Error::Unauthorized)));

    // Advertiser approves B2B operator (e.g. backend server / marketing lead)
    client.set_campaign_operator(&advertiser, &campaign_id, &operator, &true);
    assert!(client.is_operator(&campaign_id, &operator));

    // Operator successfully logs sale
    let res_ok = client.try_log_sale(&operator, &campaign_id, &affiliate, &1_000_0000000i128);
    assert!(res_ok.is_ok());

    // Stranger still rejected
    let res_stranger = client.try_log_sale(&stranger, &campaign_id, &affiliate, &1_000_0000000i128);
    assert_eq!(res_stranger, Err(Ok(Error::Unauthorized)));

    // Advertiser revokes operator
    client.set_campaign_operator(&advertiser, &campaign_id, &operator, &false);
    assert!(!client.is_operator(&campaign_id, &operator));

    let res_revoked = client.try_log_sale(&operator, &campaign_id, &affiliate, &1_000_0000000i128);
    assert_eq!(res_revoked, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_multi_sale_accumulation_preserves_unclaimed_commissions() {
    let (env, client, admin, _token_admin, token_address, token_client, token_asset_client) =
        setup_test_env();

    client.init(&admin, &token_address);

    let advertiser = Address::generate(&env);
    let auditor = Address::generate(&env);
    let affiliate = Address::generate(&env);

    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);
    client.grant_role(&admin, &auditor, &RoleType::Auditor);
    token_asset_client.mint(&advertiser, &5_000_0000000i128);

    // 10% commission, 0s clearing period for instant payout test
    let campaign_id = client.create_campaign(&advertiser, &1000u32, &0u32, &1_000_0000000i128);

    // Log two separate sales for the same affiliate before claiming
    client.log_sale(&advertiser, &campaign_id, &affiliate, &1_000_0000000i128);
    client.log_sale(&advertiser, &campaign_id, &affiliate, &500_0000000i128);

    let sale = client.get_sale(&campaign_id, &affiliate);
    assert_eq!(sale.amount, 1_500_0000000i128);
    assert_eq!(sale.commission, 150_0000000i128);
    assert!(!sale.claimed);

    client.audit_sale(&auditor, &campaign_id, &affiliate);
    client.claim_payout(&affiliate, &campaign_id);

    assert_eq!(token_client.balance(&affiliate), 150_0000000i128);
    assert_eq!(client.get_campaign(&campaign_id).budget, 850_0000000i128);
}

#[test]
fn test_commission_rate_bounds_validation() {
    let (env, client, admin, _token_admin, token_address, _token_client, token_asset_client) =
        setup_test_env();

    client.init(&admin, &token_address);
    let advertiser = Address::generate(&env);
    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);
    token_asset_client.mint(&advertiser, &1_000_0000000i128);

    assert_eq!(
        client.try_create_campaign(&advertiser, &0u32, &0u32, &100_0000000i128),
        Err(Ok(Error::InvalidCommissionRate))
    );
    assert_eq!(
        client.try_create_campaign(&advertiser, &10_001u32, &0u32, &100_0000000i128),
        Err(Ok(Error::InvalidCommissionRate))
    );
}

#[test]
fn test_emergency_pause_blocks_mutations_but_allows_escrow_refund() {
    let (env, client, admin, _token_admin, token_address, token_client, token_asset_client) =
        setup_test_env();

    client.init(&admin, &token_address);
    let advertiser = Address::generate(&env);
    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);
    token_asset_client.mint(&advertiser, &1_000_0000000i128);

    let campaign_id = client.create_campaign(&advertiser, &1000u32, &0u32, &500_0000000i128);

    client.set_paused(&admin, &true);
    assert!(client.is_paused());

    // State-mutating operations are blocked while paused
    assert_eq!(
        client.try_create_campaign(&advertiser, &1000u32, &0u32, &100_0000000i128),
        Err(Ok(Error::ContractPaused))
    );

    // Advertisers can still recover remaining unallocated escrow while paused
    let refunded = client.refund_escrow(&advertiser, &campaign_id);
    assert_eq!(refunded, 500_0000000i128);
    assert_eq!(token_client.balance(&advertiser), 1_000_0000000i128);

    // Unpause restores normal operations
    client.set_paused(&admin, &false);
    assert!(!client.is_paused());
}

#[test]
fn test_role_revocation_and_admin_rotation() {
    let (env, client, admin, _token_admin, token_address, _token_client, _token_asset_client) =
        setup_test_env();

    client.init(&admin, &token_address);
    let advertiser = Address::generate(&env);
    let new_admin = Address::generate(&env);

    client.grant_role(&admin, &advertiser, &RoleType::Advertiser);
    assert_eq!(client.get_role(&advertiser), RoleType::Advertiser);

    client.revoke_role(&admin, &advertiser);
    assert_eq!(client.get_role(&advertiser), RoleType::Affiliate);

    // Admin cannot revoke self
    assert_eq!(
        client.try_revoke_role(&admin, &admin),
        Err(Ok(Error::InvalidRoleTarget))
    );

    // Rotate admin ownership
    client.transfer_admin(&admin, &new_admin);
    assert_eq!(client.get_role(&new_admin), RoleType::Admin);
    assert_eq!(client.get_role(&admin), RoleType::Affiliate);
}

#[test]
fn test_execute_team_hackathon_split_pay_with_exact_dust_handling() {
    let (env, client, admin, _token_admin, token_address, token_client, token_asset_client) =
        setup_test_env();

    client.init(&admin, &token_address);

    let sponsor = Address::generate(&env);
    let dev_a = Address::generate(&env);
    let dev_b = Address::generate(&env);
    let dev_c = Address::generate(&env);

    // 100 stroops split 3 ways (33.33% / 33.33% / 33.34% -> 33 / 33 / 34 = 100 exact)
    token_asset_client.mint(&sponsor, &100i128);

    let recipients = soroban_sdk::vec![
        &env,
        SplitRecipient {
            recipient: dev_a.clone(),
            share_bps: 3333,
        },
        SplitRecipient {
            recipient: dev_b.clone(),
            share_bps: 3333,
        },
        SplitRecipient {
            recipient: dev_c.clone(),
            share_bps: 3334,
        },
    ];

    let split_id = client.execute_split(&sponsor, &token_address, &100i128, &recipients);
    assert_eq!(split_id, 1);

    assert_eq!(token_client.balance(&dev_a), 33);
    assert_eq!(token_client.balance(&dev_b), 33);
    assert_eq!(token_client.balance(&dev_c), 34);
    assert_eq!(token_client.balance(&sponsor), 0);

    let record = client.get_split(&split_id);
    assert_eq!(record.total_amount, 100);
    assert_eq!(record.recipient_count, 3);

    // Invalid bps (not summing to 10_000) must fail
    let bad_recipients = soroban_sdk::vec![
        &env,
        SplitRecipient {
            recipient: dev_a,
            share_bps: 5000,
        },
    ];
    assert_eq!(
        client.try_execute_split(&sponsor, &token_address, &100i128, &bad_recipients),
        Err(Ok(Error::InvalidSplitConfig))
    );
}
