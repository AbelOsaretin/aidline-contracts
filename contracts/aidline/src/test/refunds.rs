use super::*;

// ─── refund_for tests ────────────────────────────────────────────────────────

#[test]
fn refund_for_pays_donor_never_caller() {
    let s = Setup::new();
    let id = s.campaign();
    let donor = s.donor(1000);
    let relayer = Address::generate(&s.env);

    s.client.donate(&donor, &id, &600);
    s.client.cancel_campaign(&s.creator, &id);

    // Initial relayer balance is 0
    assert_eq!(s.token.balance(&relayer), 0);
    assert_eq!(s.token.balance(&donor), 400);

    // Relayer triggers refund on behalf of donor without donor authorization
    let auth_relayer = MockAuth {
        address: &relayer,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "refund_for",
            args: (donor.clone(), id).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    let refunded = s.client.mock_auths(&[auth_relayer]).refund_for(&donor, &id);
    assert_eq!(refunded, 600);

    // Tokens were paid to donor, NOT relayer
    assert_eq!(s.token.balance(&donor), 1000);
    assert_eq!(s.token.balance(&relayer), 0);
}

#[test]
fn refund_for_prevents_double_refund() {
    let s = Setup::new();
    let id = s.campaign();
    let donor = s.donor(1000);

    s.client.donate(&donor, &id, &500);
    s.client.cancel_campaign(&s.creator, &id);

    // First refund succeeds
    let refunded = s.client.refund_for(&donor, &id);
    assert_eq!(refunded, 500);

    // Second refund via refund_for fails with NothingToRefund
    let second_res = s.client.try_refund_for(&donor, &id);
    assert_eq!(second_res, Err(Ok(Error::NothingToRefund)));

    // Second refund via refund fails with NothingToRefund
    let direct_refund_res = s.client.try_refund(&donor, &id);
    assert_eq!(direct_refund_res, Err(Ok(Error::NothingToRefund)));
}

#[test]
fn refund_for_matches_refund_errors_on_non_refundable_campaign() {
    let s = Setup::new();
    let id = s.campaign();
    let donor = s.donor(1000);

    s.client.donate(&donor, &id, &300);

    // Campaign is active and on schedule: RefundNotAvailable
    let res_active = s.client.try_refund_for(&donor, &id);
    assert_eq!(res_active, Err(Ok(Error::RefundNotAvailable)));

    // Unknown campaign: CampaignNotFound
    let res_not_found = s.client.try_refund_for(&donor, &999_999);
    assert_eq!(res_not_found, Err(Ok(Error::CampaignNotFound)));

    // Cancel campaign, but test non-contributor
    s.client.cancel_campaign(&s.creator, &id);
    let non_contributor = Address::generate(&s.env);
    let res_nothing = s.client.try_refund_for(&non_contributor, &id);
    assert_eq!(res_nothing, Err(Ok(Error::NothingToRefund)));
}

#[test]
fn refund_for_requires_no_donor_auth() {
    let s = Setup::new();
    let id = s.campaign();
    let donor = s.donor(1000);

    s.client.donate(&donor, &id, &400);
    s.client.cancel_campaign(&s.creator, &id);

    // Invocation with empty mock_auths (no auth whatsoever provided)
    let refunded = s.client.mock_auths(&[]).refund_for(&donor, &id);
    assert_eq!(refunded, 400);
    assert_eq!(s.token.balance(&donor), 1000);
}

#[test]
fn is_refundable_covers_all_statuses() {
    let s = Setup::new();
    let id = s.campaign();

    // 1. Active campaign within deadline is not refundable
    assert!(!s.client.is_refundable(&id));

    // 2. Cancelled campaign is refundable
    let cancel_id = s.campaign();
    s.client.cancel_campaign(&s.creator, &cancel_id);
    assert_eq!(
        s.client.get_campaign(&cancel_id).status,
        CampaignStatus::Cancelled
    );
    assert!(s.client.is_refundable(&cancel_id));

    // 3. Expired active campaign is refundable
    let expired_id = s.campaign();
    s.pass_deadline();
    assert_eq!(
        s.client.get_campaign(&expired_id).status,
        CampaignStatus::Active
    );
    assert!(s.client.is_refundable(&expired_id));

    // 4. Overdue milestone in active campaign is refundable
    let s2 = Setup::new();
    let now = s2.env.ledger().timestamp();
    let due_dates = vec![&s2.env, now + 10 * DAY, now + 20 * DAY];
    let milestones = vec![&s2.env, 300, 700];
    let overdue_id = s2.client.create_campaign_with_due_dates(
        &s2.creator,
        &s2.beneficiary,
        &s2.verifier,
        &s2.token.address,
        &CampaignKind::Climate,
        &String::from_str(&s2.env, "ipfs://overdue"),
        &(now + 30 * DAY),
        &milestones,
        &due_dates,
    );
    assert!(!s2.client.is_refundable(&overdue_id));
    // Advance past milestone 0 due date but before campaign deadline
    s2.env.ledger().set_timestamp(now + 11 * DAY);
    assert!(s2.client.is_refundable(&overdue_id));

    // 5. Completed campaign is not refundable
    let s3 = Setup::new();
    let completed_id = s3.campaign();
    let donor = s3.donor(1000);
    s3.client.donate(&donor, &completed_id, &1000);
    s3.client.approve_milestone(&completed_id, &s3.proof()); // 300
    s3.client.approve_milestone(&completed_id, &s3.proof()); // 300
    s3.client.approve_milestone(&completed_id, &s3.proof()); // 400
    assert_eq!(
        s3.client.get_campaign(&completed_id).status,
        CampaignStatus::Completed
    );
    assert!(!s3.client.is_refundable(&completed_id));

    // 6. Non-existent campaign is not refundable
    assert!(!s3.client.is_refundable(&999_999));
}

#[test]
fn only_creator_or_admin_can_cancel() {
    let s = Setup::new();
    let id = s.campaign();
    let stranger = Address::generate(&s.env);

    assert_eq!(
        s.client.try_cancel_campaign(&stranger, &id),
        Err(Ok(Error::Unauthorized))
    );
    s.client.cancel_campaign(&s.admin, &id);
    assert_eq!(s.client.get_campaign(&id).status, CampaignStatus::Cancelled);
}

#[test]
fn missing_campaign_errors() {
    let s = Setup::new();
    assert_eq!(
        s.client.try_get_campaign(&42),
        Err(Ok(Error::CampaignNotFound))
    );
}

#[test]
fn refund_removes_contribution_and_donor_keys_from_persistent_storage() {
    use crate::types::DataKey;

    let s = Setup::new();
    let id = s.campaign();
    let donor = s.donor(1_000);
    s.client.donate(&donor, &id, &600);
    s.client.vote_cancel(&donor, &id);

    let contrib_key = DataKey::Contribution(id, donor.clone());
    let unmatched_key = DataKey::UnmatchedDonation(id, donor.clone());
    let vote_key = DataKey::CancelVote(id, donor.clone());

    let (had_contrib, had_unmatched, had_vote) = s.env.as_contract(&s.client.address, || {
        let p = s.env.storage().persistent();
        (p.has(&contrib_key), p.has(&unmatched_key), p.has(&vote_key))
    });
    assert!(had_contrib);
    assert!(had_unmatched);
    assert!(had_vote);

    s.client.cancel_campaign(&s.creator, &id);
    assert_eq!(s.client.refund(&donor, &id), 600);
    assert_eq!(s.client.contribution_of(&id, &donor), 0);

    let (has_contrib, has_unmatched, has_vote) = s.env.as_contract(&s.client.address, || {
        let p = s.env.storage().persistent();
        (p.has(&contrib_key), p.has(&unmatched_key), p.has(&vote_key))
    });
    assert!(!has_contrib);
    assert!(!has_unmatched);
    assert!(!has_vote);

    // Querying contribution_of after removal stays 0 and does not recreate the key.
    assert_eq!(s.client.contribution_of(&id, &donor), 0);
    let recreated = s.env.as_contract(&s.client.address, || {
        s.env.storage().persistent().has(&contrib_key)
    });
    assert!(!recreated);
}

#[test]
fn refund_for_and_rollover_remove_source_contribution_storage_keys() {
    use crate::types::DataKey;

    let s = Setup::new();
    let id_a = s.campaign();
    let id_b = s.campaign();
    let donor_a = s.donor(500);
    let donor_b = s.donor(500);

    s.client.donate(&donor_a, &id_a, &400);
    s.client.donate(&donor_b, &id_a, &400);
    s.client.cancel_campaign(&s.creator, &id_a);

    assert_eq!(s.client.refund_for(&donor_a, &id_a), 400);
    assert_eq!(s.client.rollover_refund(&donor_b, &id_a, &id_b), 400);

    assert_eq!(s.client.contribution_of(&id_a, &donor_a), 0);
    assert_eq!(s.client.contribution_of(&id_a, &donor_b), 0);
    assert_eq!(s.client.contribution_of(&id_b, &donor_b), 400);

    let (has_a, has_b_src, has_b_dst) = s.env.as_contract(&s.client.address, || {
        let p = s.env.storage().persistent();
        (
            p.has(&DataKey::Contribution(id_a, donor_a.clone())),
            p.has(&DataKey::Contribution(id_a, donor_b.clone())),
            p.has(&DataKey::Contribution(id_b, donor_b.clone())),
        )
    });
    assert!(!has_a);
    assert!(!has_b_src);
    assert!(has_b_dst);
}

#[test]
fn zero_rounding_refund_skips_token_transfer_and_returns_zero() {
    let s = Setup::new();
    let id = s.client.create_campaign(
        &s.creator,
        &s.beneficiary,
        &s.verifier,
        &s.token.address,
        &CampaignKind::Emergency,
        &String::from_str(&s.env, "ipfs://zero-refund"),
        &(s.env.ledger().timestamp() + 30 * DAY),
        &vec![&s.env, 990, 10],
    );
    let donor_big = s.donor(990);
    let donor_tiny = s.donor(MIN_DONATION_AMOUNT);

    s.client.donate(&donor_big, &id, &990);
    s.client.donate(&donor_tiny, &id, &MIN_DONATION_AMOUNT);
    s.client.approve_milestone(&id, &s.proof());
    s.client.cancel_campaign(&s.creator, &id);

    // Pro-rata refund: 10 * (1000 - 990) / 1000 = 0.
    let refunded = s.client.refund(&donor_tiny, &id);
    assert_eq!(refunded, 0);
    assert_eq!(s.token.balance(&donor_tiny), 0);
    assert_eq!(s.token.balance(&s.client.address), 10);

    let events = s.env.events().all();
    assert_eq!(
        events.events().len(),
        1,
        "only Refunded event should be emitted without a token transfer"
    );
}
