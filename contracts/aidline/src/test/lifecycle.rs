use super::*;

#[test]
fn test_full_lifecycle_combined_escrow() {
    let s = Setup::new();
    let env = &s.env;

    let now = env.ledger().timestamp();
    let id = s.client.create_campaign_with_due_dates(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Emergency,
        &String::from_str(env, "ipfs://full-lifecycle"),
        &(now + 30 * DAY),
        &vec![env, 300, 300, 400],
        &vec![env, now + 10 * DAY, now + 20 * DAY, now + 30 * DAY],
    );

    let d1 = s.donor(30);
    let d2 = s.donor(25);
    let d3 = s.donor(20);
    let d4 = s.donor(15);
    let d5 = s.donor(12);

    let sponsor_a = s.donor(1_000_000);
    let sponsor_b = s.donor(1_000_000);

    let p1 = s.donor(300);
    let p2 = s.donor(200);
    let p3 = s.donor(100);

    s.client.donate(&d1, &id, &30);
    s.client.donate(&d2, &id, &25);
    s.client.donate(&d3, &id, &20);
    s.client.donate(&d4, &id, &15);
    s.client.donate(&d5, &id, &12);

    s.client
        .deposit_sponsor_pool(&sponsor_a, &id, &5_000, &1_000_000);
    s.client
        .deposit_sponsor_pool(&sponsor_b, &id, &10_000, &1_000_000);

    let expiry = env.ledger().sequence() + 1_000;
    s.token.approve(&p1, &s.client.address, &300, &expiry);
    s.token.approve(&p2, &s.client.address, &200, &expiry);
    s.token.approve(&p3, &s.client.address, &100, &expiry);
    s.client.create_pledge(&p1, &id, &300);
    s.client.create_pledge(&p2, &id, &200);
    s.client.create_pledge(&p3, &id, &100);

    assert_eq!(s.client.emergency_fast_track(&id), 102);
    assert_eq!(s.client.approve_milestone(&id, &s.proof()), 300);

    assert_eq!(s.client.apply_matching(&sponsor_a, &id, &d1, &30), 15);
    assert_eq!(s.client.apply_matching(&sponsor_b, &id, &d2, &25), 25);

    let v2 = Address::generate(env);
    s.client.add_verifier(&s.admin, &v2);
    s.client.reassign_verifier(&id, &v2);

    env.ledger().set_timestamp(now + 21 * DAY);

    assert_eq!(s.client.refund(&d1, &id), 3);
    assert_eq!(s.client.refund(&d2, &id), 2);
    assert_eq!(s.client.refund(&d3, &id), 2);
    assert_eq!(s.client.refund(&d4, &id), 1);
    assert_eq!(s.client.refund(&d5, &id), 1);
    assert_eq!(s.client.refund(&p1, &id), 11);
    assert_eq!(s.client.refund(&p2, &id), 7);
    assert_eq!(s.client.refund(&p3, &id), 3);
    assert_eq!(s.client.refund(&sponsor_a, &id), 1);
    assert_eq!(s.client.refund(&sponsor_b, &id), 2);

    assert_eq!(s.client.return_sponsor_pool(&sponsor_a, &id), 999_985);
    assert_eq!(s.client.return_sponsor_pool(&sponsor_b, &id), 999_975);

    assert_eq!(s.token.balance(&d1), 3);
    assert_eq!(s.token.balance(&d2), 2);
    assert_eq!(s.token.balance(&d3), 2);
    assert_eq!(s.token.balance(&d4), 1);
    assert_eq!(s.token.balance(&d5), 1);
    assert_eq!(s.token.balance(&p1), 212);
    assert_eq!(s.token.balance(&p2), 141);
    assert_eq!(s.token.balance(&p3), 70);
    assert_eq!(s.token.balance(&sponsor_a), 999_986);
    assert_eq!(s.token.balance(&sponsor_b), 999_977);
    assert_eq!(s.token.balance(&s.beneficiary), 300);
    assert_eq!(s.token.balance(&s.client.address), 7);
}
