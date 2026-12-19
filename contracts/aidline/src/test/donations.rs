use super::*;
use soroban_sdk::{TryFromVal, Val, symbol_short};

// ─── Issue #3 Tests: Exact-goal donations ─────────────────────────────────────

#[test]
fn three_donors_reach_goal_exactly_fourth_fails() {
    let s = Setup::new();
    let id = s.campaign(); // goal 1000, milestones [300, 300, 400]
    let d1 = s.donor(400);
    let d2 = s.donor(400);
    let d3 = s.donor(400);
    let d4 = s.donor(400);

    // Three donors contribute 300 + 300 + 400 = 1000 (exactly the goal).
    s.client.donate(&d1, &id, &300);
    s.client.donate(&d2, &id, &300);
    s.client.donate(&d3, &id, &400);

    let c = s.client.get_campaign(&id);
    assert_eq!(c.raised, 1000);
    assert_eq!(c.raised, c.goal);

    // A fourth donation of any amount must fail with GoalExceeded.
    assert_eq!(
        s.client.try_donate(&d4, &id, &MIN_DONATION_AMOUNT),
        Err(Ok(Error::GoalExceeded))
    );
    assert_eq!(
        s.client.try_donate(&d4, &id, &100),
        Err(Ok(Error::GoalExceeded))
    );
}

#[test]
fn two_donors_reach_goal_exactly_campaign_fully_funded() {
    let s = Setup::new();
    // Single milestone campaign, goal 500.
    let id = s.client.create_campaign(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Climate,
        &String::from_str(&s.env, "ipfs://exact"),
        &(s.env.ledger().timestamp() + 30 * DAY),
        &vec![&s.env, 500],
    );
    let d1 = s.donor(300);
    let d2 = s.donor(300);

    s.client.donate(&d1, &id, &250);
    s.client.donate(&d2, &id, &250);

    let c = s.client.get_campaign(&id);
    assert_eq!(c.raised, 500);
    assert_eq!(c.raised, c.goal);

    // Campaign is exactly at goal, no room for even 1 more token.
    let d3 = s.donor(10);
    assert_eq!(
        s.client.try_donate(&d3, &id, &MIN_DONATION_AMOUNT),
        Err(Ok(Error::GoalExceeded))
    );

    // Milestone can be released since the goal is fully funded.
    let released = s.client.approve_milestone(&id, &s.proof());
    assert_eq!(released, 500);
    assert_eq!(s.token.balance(&s.beneficiary), 500);
}

#[test]
fn partial_donation_clamps_to_headroom_and_emits_accepted_amount() {
    let s = Setup::new();
    let id = s.campaign(); // goal 1000
    let donor1 = s.donor(1_000);
    let donor2 = s.donor(500);

    // Raise 950 first so 50 of goal headroom remains.
    assert_eq!(s.client.donate(&donor1, &id, &950), 950);
    assert_eq!(s.client.remaining_to_goal(&id), 50);

    // Donor2 offers 100: only 50 is transferred, returned, credited, and emitted.
    let accepted = s.client.donate(&donor2, &id, &100);
    let events = s.env.events().all().filter_by_contract(&s.client.address);
    assert_eq!(accepted, 50);
    assert_eq!(s.token.balance(&donor2), 450);
    assert_eq!(s.token.balance(&s.client.address), 1_000);

    // Verify the Donated event carries the accepted amount (50), not offered (100).
    assert!(
        events.events().iter().any(|ev| {
            let soroban_sdk::xdr::ContractEventBody::V0(body) = &ev.body;
            if body.topics.len() != 3 {
                return false;
            }
            let topic0 = soroban_sdk::Symbol::try_from_val(&s.env, &body.topics[0]);
            let topic1 = Val::try_from_val(&s.env, &body.topics[1])
                .ok()
                .and_then(|v| u64::try_from_val(&s.env, &v).ok());
            let topic2 = Address::try_from_val(&s.env, &body.topics[2]);
            let data = Val::try_from_val(&s.env, &body.data)
                .ok()
                .and_then(|v| i128::try_from_val(&s.env, &v).ok());
            topic0 == Ok(symbol_short!("donated"))
                && topic1 == Some(id)
                && topic2 == Ok(donor2.clone())
                && data == Some(50)
        }),
        "expected Donated event with accepted amount 50"
    );

    let campaign = s.client.get_campaign(&id);
    assert_eq!(campaign.raised, campaign.goal);
    assert_eq!(campaign.raised, 1_000);
    assert_eq!(s.client.remaining_to_goal(&id), 0);
    assert_eq!(s.client.contribution_of(&id, &donor2), 50);

    // Subsequent donation fails with GoalExceeded once raised == goal.
    let donor3 = s.donor(100);
    assert_eq!(
        s.client.try_donate(&donor3, &id, &10),
        Err(Ok(Error::GoalExceeded))
    );
}
