use super::*;

// ─── Sponsor matching pools (issue #27) ───────────────────────────────────────

#[test]
fn pool_config_is_validated() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(10_000_000);

    for (ratio, amount) in [
        (0, 1_000_000),
        (10_001, 1_000_000),
        (5_000, 0),
        (5_000, -5),
        (5_000, 10),
        (5_000, 999_999),
    ] {
        assert_eq!(
            s.client
                .try_deposit_sponsor_pool(&sponsor, &id, &ratio, &amount),
            Err(Ok(Error::InvalidMatchingConfig)),
            "ratio {ratio}, amount {amount}"
        );
    }
    assert_eq!(s.token.balance(&sponsor), 10_000_000);
}

#[test]
fn sponsor_pool_below_minimum_is_rejected_and_exact_minimum_succeeds() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(2_000_000);

    assert_eq!(
        s.client
            .try_deposit_sponsor_pool(&sponsor, &id, &5_000, &10),
        Err(Ok(Error::InvalidMatchingConfig))
    );
    assert_eq!(
        s.client
            .try_deposit_sponsor_pool(&sponsor, &id, &5_000, &999_999),
        Err(Ok(Error::InvalidMatchingConfig))
    );

    s.client
        .deposit_sponsor_pool(&sponsor, &id, &5_000, &1_000_000);
    let pool = s.client.get_sponsor_pool(&id, &sponsor).unwrap();
    assert_eq!(pool.cap, 1_000_000);
    assert_eq!(pool.deposited, 1_000_000);
    assert_eq!(pool.remaining, 1_000_000);
    assert_eq!(s.token.balance(&sponsor), 1_000_000);
}

#[test]
fn pool_needs_an_open_campaign() {
    let s = Setup::new();
    let sponsor = s.donor(10_000_000);
    assert_eq!(
        s.client
            .try_deposit_sponsor_pool(&sponsor, &9, &5_000, &1_000_000),
        Err(Ok(Error::CampaignNotFound))
    );

    let id = s.campaign();
    s.pass_deadline();
    assert_eq!(
        s.client
            .try_deposit_sponsor_pool(&sponsor, &id, &5_000, &1_000_000),
        Err(Ok(Error::CampaignExpired))
    );
}

#[test]
fn a_sponsor_can_only_open_one_pool_per_campaign() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(10_000_000);
    s.client
        .deposit_sponsor_pool(&sponsor, &id, &5_000, &1_000_000);
    assert_eq!(
        s.client
            .try_deposit_sponsor_pool(&sponsor, &id, &5_000, &1_000_000),
        Err(Ok(Error::SponsorPoolExists))
    );
    assert_eq!(s.token.balance(&sponsor), 9_000_000);
}

#[test]
fn matching_credits_the_campaign_at_the_pool_ratio() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(10_000_000);
    let donor = s.donor(1_000);
    s.client
        .deposit_sponsor_pool(&sponsor, &id, &5_000, &1_000_000);

    s.client.donate(&donor, &id, &200);
    assert_eq!(s.client.apply_matching(&sponsor, &id, &donor, &200), 100);

    assert_eq!(s.client.get_campaign(&id).raised, 300);
    let pool = s.client.get_sponsor_pool(&id, &sponsor).unwrap();
    assert_eq!(pool.matched, 100);
    assert_eq!(pool.remaining, 999_900);
}

#[test]
fn matching_ignores_donors_who_never_donated() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(10_000_000);
    let stranger = s.donor(1_000);
    s.client
        .deposit_sponsor_pool(&sponsor, &id, &10_000, &1_000_000);

    assert_eq!(s.client.apply_matching(&sponsor, &id, &stranger, &400), 0);
    let pool = s.client.get_sponsor_pool(&id, &sponsor).unwrap();
    assert_eq!(pool.remaining, 1_000_000);
    assert_eq!(s.client.get_campaign(&id).raised, 0);
}

#[test]
fn matching_is_capped_to_the_actual_donation_and_cannot_repeat() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(10_000_000);
    let donor = s.donor(1_000);
    s.client
        .deposit_sponsor_pool(&sponsor, &id, &10_000, &1_000_000);

    s.client.donate(&donor, &id, &100);
    // Claims 400 but only 100 was donated.
    assert_eq!(s.client.apply_matching(&sponsor, &id, &donor, &400), 100);
    // The same donation cannot be matched twice.
    assert_eq!(s.client.apply_matching(&sponsor, &id, &donor, &400), 0);
    assert_eq!(
        s.client.get_sponsor_pool(&id, &sponsor).unwrap().matched,
        100
    );
}

#[test]
fn matching_stops_at_the_pool_cap() {
    let s = Setup::new();
    let id = s.client.create_campaign(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Emergency,
        &String::from_str(&s.env, "ipfs://cap-test"),
        &(s.env.ledger().timestamp() + 30 * DAY),
        &vec![&s.env, 3_000_000],
    );
    let sponsor = s.donor(10_000_000);
    let donor = s.donor(2_000_000);
    s.client
        .deposit_sponsor_pool(&sponsor, &id, &10_000, &1_000_000);

    s.client.donate(&donor, &id, &1_500_000);
    assert_eq!(
        s.client.apply_matching(&sponsor, &id, &donor, &1_500_000),
        1_000_000
    );
    assert_eq!(
        s.client.apply_matching(&sponsor, &id, &donor, &1_500_000),
        0
    );
}

#[test]
fn matching_never_pushes_a_campaign_past_its_goal() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(10_000_000);
    let donor = s.donor(2_000);
    s.client
        .deposit_sponsor_pool(&sponsor, &id, &10_000, &1_000_000);

    s.client.donate(&donor, &id, &900);
    assert_eq!(s.client.apply_matching(&sponsor, &id, &donor, &900), 100);
    assert_eq!(s.client.get_campaign(&id).raised, 1_000);
}

#[test]
fn matching_a_tiny_donation_rounds_to_nothing() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(10_000_000);
    let donor = s.donor(100);
    s.client.deposit_sponsor_pool(&sponsor, &id, &1, &1_000_000);
    assert_eq!(s.client.apply_matching(&sponsor, &id, &donor, &1), 0);
}

#[test]
fn matching_validates_amount_and_pool() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(10_000);
    let donor = s.donor(100);

    assert_eq!(
        s.client.try_apply_matching(&sponsor, &id, &donor, &0),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        s.client.try_apply_matching(&sponsor, &id, &donor, &10),
        Err(Ok(Error::SponsorPoolNotFound))
    );
}

#[test]
fn pool_cannot_be_returned_while_the_campaign_is_open() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(10_000_000);
    s.client
        .deposit_sponsor_pool(&sponsor, &id, &5_000, &1_000_000);
    assert_eq!(
        s.client.try_return_sponsor_pool(&sponsor, &id),
        Err(Ok(Error::PoolNotReturnable))
    );
}

#[test]
fn unmatched_pool_balance_returns_to_the_sponsor_after_the_deadline() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor = s.donor(10_000_000);
    let donor = s.donor(1_000);
    s.client
        .deposit_sponsor_pool(&sponsor, &id, &5_000, &1_000_000);
    s.client.donate(&donor, &id, &200);
    s.client.apply_matching(&sponsor, &id, &donor, &200);

    s.pass_deadline();
    assert_eq!(s.client.return_sponsor_pool(&sponsor, &id), 999_900);
    assert_eq!(s.token.balance(&sponsor), 9_999_900);

    let returned_pool = s.client.get_sponsor_pool(&id, &sponsor).unwrap();
    assert_eq!(returned_pool.deposited, 1_000_000);
    assert_eq!(returned_pool.matched, 100);
    assert_eq!(returned_pool.remaining, 0);
    assert_eq!(returned_pool.status, SponsorPoolStatus::Returned);

    assert_eq!(
        s.client.try_return_sponsor_pool(&sponsor, &id),
        Err(Ok(Error::PoolNotReturnable))
    );
}

#[test]
fn fully_matched_pool_retains_returned_status_and_rejects_second_return() {
    let s = Setup::new();
    let id = s.client.create_campaign(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Emergency,
        &String::from_str(&s.env, "ipfs://full-match"),
        &(s.env.ledger().timestamp() + 30 * DAY),
        &vec![&s.env, 2_000_000],
    );
    let sponsor = s.donor(2_000_000);
    let donor = s.donor(1_000_000);
    s.client
        .deposit_sponsor_pool(&sponsor, &id, &10_000, &1_000_000);
    s.client.donate(&donor, &id, &1_000_000);
    assert_eq!(
        s.client.apply_matching(&sponsor, &id, &donor, &1_000_000),
        1_000_000
    );

    let active_pool = s.client.get_sponsor_pool(&id, &sponsor).unwrap();
    assert_eq!(active_pool.status, SponsorPoolStatus::Active);
    assert_eq!(active_pool.remaining, 0);

    s.pass_deadline();
    assert_eq!(s.client.return_sponsor_pool(&sponsor, &id), 0);

    let returned_pool = s.client.get_sponsor_pool(&id, &sponsor).unwrap();
    assert_eq!(returned_pool.deposited, 1_000_000);
    assert_eq!(returned_pool.matched, 1_000_000);
    assert_eq!(returned_pool.remaining, 0);
    assert_eq!(returned_pool.status, SponsorPoolStatus::Returned);

    assert_eq!(
        s.client.try_return_sponsor_pool(&sponsor, &id),
        Err(Ok(Error::PoolNotReturnable))
    );
}

#[test]
fn return_sponsor_pool_with_zero_remaining_skips_token_transfer() {
    let s = Setup::new();
    let id = s.client.create_campaign(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Climate,
        &String::from_str(&s.env, "ipfs://zero-pool-return"),
        &(s.env.ledger().timestamp() + 30 * DAY),
        &vec![&s.env, 2_000_000],
    );
    let sponsor = s.donor(1_000_000);
    let donor = s.donor(1_000_000);

    s.client
        .deposit_sponsor_pool(&sponsor, &id, &10_000, &1_000_000, &1_000_000);
    s.client.donate(&donor, &id, &1_000_000);
    assert_eq!(
        s.client.apply_matching(&sponsor, &id, &donor, &1_000_000),
        1_000_000
    );

    s.pass_deadline();
    let returned = s.client.return_sponsor_pool(&sponsor, &id);
    assert_eq!(returned, 0);
    assert_eq!(s.token.balance(&sponsor), 0);

    let events = s.env.events().all();
    assert_eq!(
        events.events().len(),
        1,
        "only SponsorPoolReturned event should be emitted without a token transfer"
    );
}

#[test]
fn deposit_sponsor_pool_rejected_when_campaign_fully_funded() {
    let s = Setup::new();
    let id = s.campaign(); // goal: 1_000
    let donor = s.donor(1_000);
    let sponsor = s.donor(1_000_000);

    s.client.donate(&donor, &id, &1_000);

    assert_eq!(
        s.client
            .try_deposit_sponsor_pool(&sponsor, &id, &5_000, &1_000_000, &1_000_000),
        Err(Ok(Error::GoalExceeded))
    );
    assert!(s.client.get_sponsor_pool(&id, &sponsor).is_none());
    assert_eq!(s.token.balance(&sponsor), 1_000_000);

    // Completed campaigns remain rejected as inactive.
    s.client.approve_milestone(&id, &s.proof());
    s.client.approve_milestone(&id, &s.proof());
    s.client.approve_milestone(&id, &s.proof());
    assert_eq!(
        s.client
            .try_deposit_sponsor_pool(&sponsor, &id, &5_000, &1_000_000, &1_000_000),
        Err(Ok(Error::CampaignNotActive))
    );
}

#[test]
fn deposit_sponsor_pool_succeeds_when_partially_funded() {
    let s = Setup::new();
    let id = s.campaign(); // goal: 1_000
    let donor = s.donor(500);
    let sponsor = s.donor(1_000_000);

    s.client.donate(&donor, &id, &500);

    s.client
        .deposit_sponsor_pool(&sponsor, &id, &5_000, &1_000_000, &1_000_000);
    let pool = s.client.get_sponsor_pool(&id, &sponsor).unwrap();
    assert_eq!(pool.deposited, 1_000_000);
    assert_eq!(pool.remaining, 1_000_000);
    assert_eq!(s.token.balance(&sponsor), 0);
}

#[test]
fn get_sponsor_pools_for_campaign_returns_all_active_pools() {
    let s = Setup::new();
    let id = s.campaign();
    let sponsor_a = s.donor(2_000_000);
    let sponsor_b = s.donor(3_000_000);

    // No pools deposited yet (and unknown campaigns) return empty.
    assert!(s.client.get_sponsor_pools_for_campaign(&id).is_empty());
    assert!(s.client.get_sponsor_pools_for_campaign(&999_999).is_empty());

    s.client
        .deposit_sponsor_pool(&sponsor_a, &id, &5_000, &1_000_000);
    s.client
        .deposit_sponsor_pool(&sponsor_b, &id, &10_000, &2_000_000);

    let pools = s.client.get_sponsor_pools_for_campaign(&id);
    assert_eq!(pools.len(), 2);

    let pool_a = pools.get(0).unwrap();
    assert_eq!(pool_a.sponsor, sponsor_a);
    assert_eq!(pool_a.campaign_id, id);
    assert_eq!(pool_a.ratio_bps, 5_000);
    assert_eq!(pool_a.deposited, 1_000_000);
    assert_eq!(pool_a.status, SponsorPoolStatus::Active);

    let pool_b = pools.get(1).unwrap();
    assert_eq!(pool_b.sponsor, sponsor_b);
    assert_eq!(pool_b.campaign_id, id);
    assert_eq!(pool_b.ratio_bps, 10_000);
    assert_eq!(pool_b.deposited, 2_000_000);
    assert_eq!(pool_b.status, SponsorPoolStatus::Active);

    // Returning one pool excludes it from active pools while retaining historical record.
    s.pass_deadline();
    s.client.return_sponsor_pool(&sponsor_a, &id);

    let remaining_pools = s.client.get_sponsor_pools_for_campaign(&id);
    assert_eq!(remaining_pools.len(), 1);
    assert_eq!(remaining_pools.get(0).unwrap().sponsor, sponsor_b);
    assert_eq!(
        s.client.get_sponsor_pool(&id, &sponsor_a).unwrap().status,
        SponsorPoolStatus::Returned
    );

    s.client.return_sponsor_pool(&sponsor_b, &id);
    assert!(s.client.get_sponsor_pools_for_campaign(&id).is_empty());
}
