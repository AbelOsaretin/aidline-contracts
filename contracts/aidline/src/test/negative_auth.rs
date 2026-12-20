use super::*;

// ─── Issue #273: negative auth matrix for privileged state mutations ─────────

#[test]
fn test_negative_authorization_matrix() {
    let s = Setup::new();
    let stranger = Address::generate(&s.env);
    let candidate = Address::generate(&s.env);
    let id = s.campaign();

    // set_admin: only the stored admin's signature is accepted.
    let auth_set_admin = MockAuth {
        address: &stranger,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "set_admin",
            args: (stranger.clone(),).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    let res = s
        .client
        .mock_auths(&[auth_set_admin])
        .try_set_admin(&stranger);
    assert!(res.is_err());
    assert_eq!(s.client.admin(), s.admin);

    // add_verifier: a stranger lacks admin / VerifierManager rights.
    assert_eq!(
        s.client.try_add_verifier(&stranger, &candidate),
        Err(Ok(Error::Unauthorized))
    );
    assert!(!s.client.is_verifier(&candidate));

    // remove_verifier: a stranger cannot deactivate the registered verifier.
    assert_eq!(
        s.client.try_remove_verifier(&stranger, &s.verifier),
        Err(Ok(Error::Unauthorized))
    );
    assert!(s.client.is_verifier(&s.verifier));

    // set_bond_requirement: admin signature required.
    let auth_bond = MockAuth {
        address: &stranger,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "set_bond_requirement",
            args: (500i128,).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    let res = s
        .client
        .mock_auths(&[auth_bond])
        .try_set_bond_requirement(&500);
    assert_eq!(res.unwrap_err(), Err(InvokeError::Abort));
    assert_eq!(s.client.bond_requirement(), 0);

    // set_bond_withdraw_delay: admin signature required.
    let auth_delay = MockAuth {
        address: &stranger,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "set_bond_withdraw_delay",
            args: (86_400u64,).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    let res = s
        .client
        .mock_auths(&[auth_delay])
        .try_set_bond_withdraw_delay(&86_400);
    assert_eq!(res.unwrap_err(), Err(InvokeError::Abort));
    assert_eq!(s.client.bond_withdraw_delay(), 0);

    // slash_verifier: a stranger holds neither the slasher nor Slasher role.
    let v = s.bonded_verifier(1_000, 400);
    assert_eq!(
        s.client.try_slash_verifier(&stranger, &v, &id, &100),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(s.client.get_verifier_bond(&v).unwrap().remaining, 400);

    // reassign_verifier: admin signature required.
    let new_v = Address::generate(&s.env);
    s.client.add_verifier(&s.admin, &new_v);
    let auth_reassign = MockAuth {
        address: &stranger,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "reassign_verifier",
            args: (id, new_v.clone()).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    let res = s
        .client
        .mock_auths(&[auth_reassign])
        .try_reassign_verifier(&id, &new_v);
    assert_eq!(res.unwrap_err(), Err(InvokeError::Abort));
    assert_eq!(s.client.get_campaign(&id).verifier, s.verifier);

    // Escrow so approve_milestone and emergency_fast_track would succeed if
    // the authorization checks were missing.
    let donor = s.donor(500);
    s.client.donate(&donor, &id, &300);

    // approve_milestone: only the campaign verifier's signature counts.
    let proof = s.proof();
    let auth_approve = MockAuth {
        address: &stranger,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "approve_milestone",
            args: (id, proof.clone()).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    let res = s
        .client
        .mock_auths(&[auth_approve])
        .try_approve_milestone(&id, &proof);
    assert_eq!(res.unwrap_err(), Err(InvokeError::Abort));
    assert_eq!(s.client.get_campaign(&id).milestones_released, 0);
    assert_eq!(s.client.get_campaign(&id).released, 0);

    // emergency_fast_track: only the campaign verifier's signature counts.
    let auth_fast_track = MockAuth {
        address: &stranger,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "emergency_fast_track",
            args: (id,).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    let res = s
        .client
        .mock_auths(&[auth_fast_track])
        .try_emergency_fast_track(&id);
    assert_eq!(res.unwrap_err(), Err(InvokeError::Abort));
    assert_eq!(s.client.get_campaign(&id).emergency_advance, 0);

    // refund: a non-donor cannot refund another donor's contribution. The
    // campaign is cancelled first so the refund would otherwise succeed.
    s.client.cancel_campaign(&s.creator, &id);
    let auth_refund = MockAuth {
        address: &stranger,
        invoke: &MockAuthInvoke {
            contract: &s.client.address,
            fn_name: "refund",
            args: (donor.clone(), id).into_val(&s.env),
            sub_invokes: &[],
        },
    };
    let res = s.client.mock_auths(&[auth_refund]).try_refund(&donor, &id);
    assert_eq!(res.unwrap_err(), Err(InvokeError::Abort));
    assert_eq!(s.token.balance(&donor), 200);
}
