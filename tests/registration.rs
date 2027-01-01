//! Tests of registration, key changes and notaries that use only the public interface.

mod common;

use std::sync::Arc;

use common::*;
use supply_link_core::records::{
    AccountRegistration, Confirmation, Invalidation, InvalidationReason, KeyChange, KeyRecord,
    OrganizationRegistration, Receipt, Record, RecoveryKeyChange, SuborganizationApproval,
    SuborganizationWithdrawal,
};
use supply_link_core::{
    Document, Error, KeyStatus, KeyStore, KnownRegistrations, MemoryKeyStore, Notary, Outcome,
    PrincipalId, PublicSuffixes, Registry, SchemaReference, SignatureAlgorithm, SigningKey,
};

use InvalidationReason::{Compromised, Retired};

#[test]
fn another_node_reaches_the_same_result() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let orders = new_key();
    let account = jane.account("orders", &orders, network.last(&jane));
    network.register(&account, 2).unwrap();

    let mut node = network.start.clone();
    let order = note("orders@janesbakery", &orders);
    assert_eq!(node.check_signer(&order), Err(Error::UnknownSigner));
    for (document, receipt) in &network.chain {
        // Both parts are sent as bytes.
        let document = Document::from_bytes(document.as_bytes()).unwrap();
        let receipt = Document::from_bytes(receipt.as_bytes()).unwrap();
        assert_eq!(node.apply(&document, &receipt), Ok(Outcome::Applied));
    }
    assert_eq!(node.check_signer(&order), Ok(()));
    let forged = note("orders@janesbakery", &new_key());
    assert_eq!(node.check_signer(&forged), Err(Error::UnknownSigner));
    assert_eq!(node.check_signer(&account), Ok(()));
}

#[test]
fn debug_output_is_a_short_summary() {
    let mut network = Network::new();
    let registry = |network: &Network| format!("{:?}", network.registry());
    assert_eq!(
        registry(&network),
        "Registry { organizations: 1, last_receipt: None, .. }"
    );
    network.join("janesbakery", 1);
    let receipt = network.registry().last_receipt().unwrap().clone();
    let expected = format!("Registry {{ organizations: 2, last_receipt: Some({receipt:?}), .. }}");
    assert_eq!(registry(&network), expected);
    assert_eq!(
        format!("{:?}", network.notary),
        format!(r#"Notary {{ id: "first@notary", registry: {expected}, .. }}"#)
    );
}

#[test]
fn record_that_does_not_fit_its_schema_is_not_signed() {
    let jane = Owner::new("janesbakery");
    let sign = |label: &str| {
        let registration = OrganizationRegistration {
            organization: jane.name.parse().unwrap(),
            recovery_key: recovery_record(&jane.recovery),
            admin_key: record(&jane.admin).with_public_label(label),
            parent_approval: None,
        };
        registration.sign(&jane.admin_id(), &at(0), &jane.recovery)
    };
    for label in ["A", "é".repeat(64).as_str()] {
        assert!(sign(label).is_ok());
    }
    for label in ["", "A".repeat(65).as_str()] {
        let message = sign(label).unwrap_err().to_string();
        assert!(message.contains("/admin_key/label"), "{message}");
    }
}

#[test]
fn administrator_cannot_retire_the_last_administrator_key() {
    for (by_recovery_key, status, is_allowed) in [
        (false, Retired, false),
        (false, Compromised, true),
        (true, Retired, true),
        (true, Compromised, true),
    ] {
        let mut network = Network::new();
        let jane = network.join("janesbakery", 1);
        let signer = if by_recovery_key {
            &jane.recovery
        } else {
            &jane.admin
        };
        let result = network.change_keys(&jane, signer, 2, |c| {
            c.invalidate = vec![invalidation(&jane.admin, status, None)];
        });
        if is_allowed {
            assert_eq!(result, Ok(()));
        } else {
            let message = result.unwrap_err().to_string();
            assert!(message.contains("Add a new key"), "{message}");
        }
        // The recovery key can always add a new key.
        let result = network.change_keys(&jane, &jane.recovery, 3, |c| {
            c.add = vec![record(&new_key())];
        });
        assert_eq!(result, Ok(()));
    }
}

#[test]
fn administrator_can_leave_no_active_key_only_if_all_are_compromised() {
    for (first, second, is_allowed) in [
        (Retired, Retired, false),
        (Retired, Compromised, false),
        (Compromised, Retired, false),
        (Compromised, Compromised, true),
    ] {
        let mut network = Network::new();
        let jane = network.join("janesbakery", 1);
        let other = new_key();
        network
            .change_keys(&jane, &jane.admin, 2, |c| c.add = vec![record(&other)])
            .unwrap();
        let mut invalidate = |hour, new_keys: &[&SigningKey]| {
            network.change_keys(&jane, &other, hour, |c| {
                c.add = new_keys.iter().map(|k| record(k)).collect();
                c.invalidate = vec![
                    invalidation(&jane.admin, first, None),
                    invalidation(&other, second, None),
                ];
            })
        };
        if is_allowed {
            assert_eq!(invalidate(3, &[]), Ok(()));
        } else {
            assert!(matches!(invalidate(3, &[]), Err(Error::InvalidRecord(_))));
            assert_eq!(invalidate(3, &[&new_key()]), Ok(()));
        }
    }
}

#[test]
fn administrator_can_retire_all_but_one_administrator_key() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let second = new_key();
    let result = network.change_keys(&jane, &jane.admin, 2, |c| c.add = vec![record(&second)]);
    assert_eq!(result, Ok(()));
    let result = network.change_keys(&jane, &second, 3, |c| {
        c.invalidate = vec![invalidation(&jane.admin, Retired, None)];
    });
    assert_eq!(result, Ok(()));

    // Declaring a key compromised that is already retired does not stop a thief who has the
    // last key, so it does not allow that key to be retired.
    let result = network.change_keys(&jane, &second, 4, |c| {
        c.invalidate = vec![
            invalidation(&jane.admin, Compromised, None),
            invalidation(&second, Retired, None),
        ];
    });
    assert!(matches!(result, Err(Error::InvalidRecord(_))));
}

#[test]
fn administrator_can_retire_the_only_key_of_an_account() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let orders = new_key();
    let account = jane.account("orders", &orders, network.last(&jane));
    network.register(&account, 2).unwrap();
    let result = network.change_keys(&jane, &jane.admin, 3, |c| {
        c.id = id("orders@janesbakery");
        c.invalidate = vec![invalidation(&orders, Retired, None)];
    });
    assert_eq!(result, Ok(()));
}

#[test]
fn records_signed_with_a_stolen_key_can_be_reviewed() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let bob = network.join("bobsflour", 1);
    let to_review = |network: &Network, owner: &Owner| {
        network
            .registry()
            .records_to_review(&owner.name.parse().unwrap())
    };
    let honest = jane.account("orders", &new_key(), network.last(&jane));
    network.register(&honest, 2).unwrap();

    // A thief uses the administrator's key from hour 3.
    let mut stolen = Vec::new();
    let thief_key = new_key();
    for (name, key) in [("sales", &thief_key), ("info2", &new_key())] {
        let account = jane.account(name, key, network.last(&jane));
        network.register(&account, 4).unwrap();
        stolen.push(account);
    }
    let bobs = bob.account("orders", &new_key(), network.last(&bob));
    network.register(&bobs, 4).unwrap();
    assert_eq!(to_review(&network, &jane), []);

    let new_admin = new_key();
    network
        .change_keys(&jane, &jane.recovery, 5, |c| {
            c.add = vec![record(&new_admin)];
            c.invalidate = vec![invalidation(&jane.admin, Compromised, Some(3))];
        })
        .unwrap();
    let recovery = network.chain.last().unwrap().0.clone();
    let hashes: Vec<_> = stolen.iter().map(Document::hash).collect();
    assert_eq!(to_review(&network, &jane), hashes);
    assert_eq!(to_review(&network, &bob), []);
    let registry = network.registry();
    for account in &stolen {
        let compromised = Err(Error::KeyInvalidated(Compromised));
        assert_eq!(registry.check_signer(account), compromised);
    }
    for good in [&honest, &recovery, &bobs] {
        assert_eq!(registry.check_signer(good), Ok(()));
    }

    // The thief's account works until the owner invalidates its key.
    let note = note("sales@janesbakery", &thief_key);
    assert_eq!(registry.check_signer(&note), Ok(()));
    network
        .change_keys(&jane, &new_admin, 6, |c| {
            c.id = id("sales@janesbakery");
            c.invalidate = vec![invalidation(&thief_key, Compromised, None)];
        })
        .unwrap();
    assert!(network.registry().check_signer(&note).is_err());

    // If the start of the theft is unknown, the honest record must be reviewed too.
    network
        .change_keys(&jane, &new_admin, 7, |c| {
            c.invalidate = vec![invalidation(&jane.admin, Compromised, None)];
        })
        .unwrap();
    let all = [vec![honest.hash()], hashes].concat();
    assert_eq!(to_review(&network, &jane), all);
}

#[test]
fn contradictory_key_change_is_rejected() {
    let since = |hour| (Compromised, Some(hour));
    for (first, second) in [
        ((Retired, None), (Retired, None)),
        ((Retired, None), (Compromised, None)),
        ((Compromised, None), (Retired, None)),
        (since(3), since(2)),
        (since(2), since(3)),
    ] {
        let mut network = Network::new();
        let jane = network.join("janesbakery", 1);
        let result = network.change_keys(&jane, &jane.recovery, 4, |c| {
            c.invalidate = vec![
                invalidation(&jane.admin, first.0, first.1),
                invalidation(&jane.admin, second.0, second.1),
            ];
        });
        let twice = Error::InvalidRecord("it invalidates the same key twice");
        assert_eq!(result, Err(twice));
    }

    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    for (all, listed, is_allowed) in [
        (Compromised, Retired, false),
        (Retired, Retired, true),
        (Retired, Compromised, true),
    ] {
        let result = network.change_keys(&jane, &jane.recovery, 4, |c| {
            c.invalidate = vec![invalidation(&jane.admin, listed, None)];
            c.invalidate_all = Some(all);
        });
        assert_eq!(result.is_ok(), is_allowed, "{result:?}");
    }
}

#[test]
fn compromised_key_can_keep_its_start_when_all_keys_are_compromised() {
    for since in [2, 3, 4] {
        for all in [None, Some(Compromised)] {
            let mut network = Network::new();
            let jane = network.join("janesbakery", 1);
            let old_note = note("admin@janesbakery", &jane.admin);
            network.record_time(&old_note, 2);
            let stolen_from = |since| vec![invalidation(&jane.admin, Compromised, Some(since))];
            network
                .change_keys(&jane, &jane.recovery, 5, |c| {
                    c.add = vec![record(&new_key())];
                    c.invalidate = stolen_from(3);
                })
                .unwrap();
            let result = network.change_keys(&jane, &jane.recovery, 6, |c| {
                c.add = vec![record(&new_key())];
                c.invalidate = stolen_from(since);
                c.invalidate_all = all;
            });
            let expected = match (since, all) {
                (4, _) => Err(Error::InvalidRecord(
                    "the key was already declared compromised from an earlier time",
                )),
                (3, None) => Err(Error::InvalidRecord("the key is already invalidated")),
                _ => Ok(()),
            };
            assert_eq!(result, expected, "{since} {all:?}");
            // Only an earlier start puts the old note in doubt.
            let is_good = network.registry().check_signer(&old_note).is_ok();
            assert_eq!(is_good, since > 2, "{since} {all:?}");
        }
    }
}

#[test]
fn notary_must_have_a_possible_id() {
    let network = Network::new();
    let create =
        |name| Notary::new(id(name), store([new_key()]), network.registry().clone()).map(drop);
    for name in ["first@notary", "unregistered@notary", "a@east.notary"] {
        assert_eq!(create(name), Ok(()), "{name}");
    }
    for name in [
        "admin@notary",
        "info@east.notary",
        "admin@janesbakery",
        "a@notnotary",
    ] {
        assert_eq!(create(name), Err(Error::NotANotaryId(id(name))), "{name}");
    }
}

#[test]
fn new_approval_replaces_the_earlier_one() {
    let mut network = Network::new();
    let domain = network.join("uk.com", 1);
    let (wrong, right) = (
        Owner::new("janesbakery.uk.com"),
        Owner::new("janesbakery.uk.com"),
    );
    let mistake = domain.approval(&wrong, network.last(&domain));
    network.register(&mistake, 2).unwrap();
    let correction = domain.approval(&right, network.last(&domain));
    network.register(&correction, 3).unwrap();

    let result = network.register(&wrong.registration(Some(mistake.hash())), 4);
    let message = result.unwrap_err().to_string();
    assert!(message.contains("replaced this approval"), "{message}");
    let withdraw = |approval: &Document, network: &Network| {
        let record = SuborganizationWithdrawal {
            approval: approval.hash(),
            previous: network.last(&domain),
        };
        domain.sign(&record, &domain.admin)
    };
    let useless = withdraw(&mistake, &network);
    assert!(network.register(&useless, 4).is_err());

    // Approvals for other names are not affected.
    let florist = Owner::new("florist.uk.com");
    let approval = domain.approval(&florist, network.last(&domain));
    network.register(&approval, 4).unwrap();
    let registration = right.registration(Some(correction.hash()));
    assert_eq!(network.register(&registration, 5), Ok(()));
    let registration = florist.registration(Some(approval.hash()));
    assert_eq!(network.register(&registration, 5), Ok(()));
    let withdrawal = withdraw(&correction, &network);
    assert_eq!(network.register(&withdrawal, 6), Ok(()));
}

#[test]
fn registration_of_the_first_notary_can_be_reviewed() {
    // The first notary is registered at hour 0.
    for (since, is_listed) in [
        (None, true),
        (Some("2020-01-01T00:00:00Z"), true),
        (Some("2026-12-25T00:00:00Z"), true),
        (Some("2026-12-25T00:00:01Z"), false),
    ] {
        let mut network = Network::new();
        let change = KeyChange {
            id: network.notary_owner.admin_id(),
            add: vec![record(&new_key())],
            invalidate: vec![Invalidation {
                key: key_hash(&network.notary_owner.admin),
                status: Compromised,
                since: since.map(|s| s.parse().unwrap()),
            }],
            invalidate_all: None,
            previous: network.last(&network.notary_owner),
        };
        let first_notary = change.previous.clone();
        let change = network
            .notary_owner
            .sign(&change, &network.notary_owner.recovery);
        network.register(&change, 2).unwrap();
        let expected = if is_listed {
            vec![first_notary]
        } else {
            vec![]
        };
        let name = "notary".parse().unwrap();
        assert_eq!(network.registry().records_to_review(&name), expected);
    }
}

#[test]
fn withdrawn_suborganization_can_be_restored() {
    let mut network = Network::new();
    let domain = network.join("uk.com", 1);
    let mut bakery = Owner::new("janesbakery.uk.com");
    let first = domain.approval(&bakery, network.last(&domain));
    network.register(&first, 2).unwrap();
    let registration = bakery.registration(Some(first.hash()));
    network.register(&registration, 2).unwrap();
    let is_invalid = |result| matches!(result, Err(Error::InvalidRecord(_)));

    // An approval that nobody could use is rejected.
    let useless = domain.approval(&bakery, network.last(&domain));
    assert!(is_invalid(network.register(&useless, 3)));

    // The approval that restores it must name the current recovery key.
    let original = std::mem::replace(&mut bakery.recovery, new_key());
    let change = RecoveryKeyChange {
        recovery_key: recovery_record(&bakery.recovery),
        previous: network.last(&bakery),
    };
    network
        .register(&bakery.sign(&change, &original), 3)
        .unwrap();
    let current = network
        .registry()
        .recovery_key(&"janesbakery.uk.com".parse().unwrap());
    assert_eq!(current, Some(&bakery.recovery.public_key()));

    let mut approval = first;
    for hour in [4, 7] {
        let withdraw = SuborganizationWithdrawal {
            approval: approval.hash(),
            previous: network.last(&domain),
        };
        network
            .register(&domain.sign(&withdraw, &domain.admin), hour)
            .unwrap();
        let during = note("admin@janesbakery.uk.com", &bakery.admin);
        network.record_time(&during, hour);
        assert_eq!(
            network.registry().check_signer(&during),
            Err(Error::ApprovalWithdrawn)
        );
        let outdated = SuborganizationApproval {
            organization: "janesbakery.uk.com".parse().unwrap(),
            recovery_key: key_hash(&original),
            previous: network.last(&domain),
        };
        let outdated = domain.sign(&outdated, &domain.admin);
        assert!(is_invalid(network.register(&outdated, hour + 1)));

        approval = domain.approval(&bakery, network.last(&domain));
        network.register(&approval, hour + 1).unwrap();
        // Its keys work again, and so do the documents from the time in between.
        assert_eq!(network.registry().check_signer(&during), Ok(()));
        let add = |c: &mut KeyChange| c.add = vec![record(&new_key())];
        assert_eq!(
            network.change_keys(&bakery, &bakery.admin, hour + 2, add),
            Ok(())
        );
    }
}

#[test]
fn key_change_without_effect_is_rejected() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let nothing = Err(Error::InvalidRecord("nothing changes"));
    assert_eq!(network.change_keys(&jane, &jane.admin, 2, |_| ()), nothing);

    let mut invalidate_all = |hour, reason| {
        network.change_keys(&jane, &jane.recovery, hour, |c| {
            c.invalidate_all = Some(reason);
        })
    };
    assert_eq!(invalidate_all(2, Retired), Ok(()));
    assert_eq!(invalidate_all(3, Retired), nothing);
    // This changes the status of the retired key.
    assert_eq!(invalidate_all(4, Compromised), Ok(()));
    assert_eq!(invalidate_all(5, Compromised), nothing);
    assert_eq!(invalidate_all(6, Retired), nothing);

    // Adding a key is a change, even if there is nothing to invalidate.
    let result = network.change_keys(&jane, &jane.recovery, 7, |c| {
        c.invalidate_all = Some(Compromised);
        c.add = vec![record(&new_key())];
    });
    assert_eq!(result, Ok(()));
}

#[test]
fn names_are_first_come_first_served() {
    let mut network = Network::new();
    network.join("janesbakery", 1);
    network.join("example.com", 1);
    for (name, error) in [
        ("janesbakery", Error::NameTaken),
        ("notary", Error::NameNotAllowed),
        ("supply-link", Error::NameNotAllowed),
        ("com", Error::NameNotAllowed),
        ("co.uk", Error::NameNotAllowed),
        ("janesbakery.uk.com", Error::NotApproved),
        (
            "sales.example.com",
            Error::UnsupportedSuborganization("sales.example.com".parse().unwrap()),
        ),
    ] {
        let owner = Owner::new(name);
        assert_eq!(
            network.register(&owner.registration(None), 2),
            Err(error),
            "{name}"
        );
    }
}

#[test]
fn registration_must_be_signed_with_the_recovery_key() {
    let mut network = Network::new();
    let jane = Owner::new("janesbakery");
    let registration = OrganizationRegistration {
        organization: "janesbakery".parse().unwrap(),
        recovery_key: recovery_record(&jane.recovery),
        admin_key: record(&jane.admin),
        parent_approval: None,
    };
    let signed = jane.sign(&registration, &jane.admin);
    assert_eq!(network.register(&signed, 1), Err(Error::WrongKey));

    let same_key = OrganizationRegistration {
        admin_key: record(&jane.recovery),
        ..registration.clone()
    };
    let signed = jane.sign(&same_key, &jane.recovery);
    assert!(matches!(
        network.register(&signed, 1),
        Err(Error::InvalidRecord(_))
    ));

    // Other software could make a record that this library would not sign.
    let good = jane.sign(&registration, &jane.recovery);
    let data = str::from_utf8(good.data()).unwrap();
    let start = r#""recovery_key":{"#;
    assert!(data.contains(start));
    let labeled = data.replace(start, r#""recovery_key":{"label":"Safe","#);
    let signed = document(
        "admin@janesbakery",
        &jane.recovery,
        "organization_registration",
        good.schema(),
        &labeled,
    );
    assert!(matches!(
        network.register(&signed, 1),
        Err(Error::SchemaViolation(_))
    ));
}

#[test]
fn only_one_of_two_simultaneous_changes_takes_effect() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let previous = network.last(&jane);
    let first = jane.account("orders", &new_key(), previous.clone());
    let second = jane.account("sales", &new_key(), previous);
    network.register(&first, 2).unwrap();
    assert_eq!(network.register(&second, 2), Err(Error::HistoryConflict));
}

#[test]
fn losing_record_in_the_chain_has_no_effect() {
    // A cluster of notaries may issue a receipt before a race is resolved.
    let notary_owner = Owner::new("notary");
    let registration = notary_owner.registration(None);
    let notary_key = new_key();
    let first = notary_owner.account("first", &notary_key, registration.hash());
    let authority: KnownRegistrations = [registration.hash()].into_iter().collect();
    let mut registry = Registry::new(
        Arc::new(authority),
        PublicSuffixes::default(),
        &registration,
        &first,
    )
    .unwrap();

    let (jane, thief) = (Owner::new("janesbakery"), Owner::new("janesbakery"));
    let mut apply = |document: &Document| {
        let receipt = Receipt {
            document: document.hash(),
            received: at(1),
            confirms: Confirmation::Registration,
            previous_receipt: registry.last_receipt().cloned(),
        };
        let receipt = receipt
            .sign(&id("first@notary"), &at(1), &notary_key)
            .unwrap();
        registry.apply(document, &receipt).unwrap()
    };
    assert_eq!(apply(&jane.registration(None)), Outcome::Applied);
    assert_eq!(
        apply(&thief.registration(None)),
        Outcome::NoEffect(Error::NameTaken)
    );
    // The chain continues after a record that had no effect.
    let bob = Owner::new("bobsflour").registration(None);
    assert_eq!(apply(&bob), Outcome::Applied);
    let keys = registry.keys(&id("admin@janesbakery")).unwrap();
    assert_eq!(*keys[0].key(), jane.admin.public_key());
}

#[test]
fn administrators_can_have_several_keys_but_others_cannot() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let (office, orders) = (new_key(), new_key());
    network
        .change_keys(&jane, &jane.admin, 2, |c| {
            c.add = vec![record(&office).with_public_label("Office")];
        })
        .unwrap();
    let keys = network.registry().keys(&jane.admin_id()).unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[1].label(), Some("Office"));

    // The new key can be used to administer the organization.
    let account = AccountRegistration {
        id: id("orders@janesbakery"),
        key: record(&orders),
        previous: network.last(&jane),
    };
    network.register(&jane.sign(&account, &office), 3).unwrap();

    let change = |c: &mut KeyChange| {
        c.id = id("orders@janesbakery");
        c.add = vec![record(&new_key())];
    };
    let result = network.change_keys(&jane, &office, 4, change);
    assert!(matches!(result, Err(Error::InvalidRecord(_))));
    network
        .change_keys(&jane, &office, 4, |c| {
            change(c);
            c.invalidate = vec![invalidation(&orders, Retired, None)];
        })
        .unwrap();
}

#[test]
fn strangers_and_ordinary_accounts_cannot_make_changes() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let bob = network.join("bobsflour", 1);
    let orders = new_key();
    let account = jane.account("orders", &orders, network.last(&jane));
    network.register(&account, 2).unwrap();
    let change = AccountRegistration {
        id: id("sales@janesbakery"),
        key: record(&new_key()),
        previous: network.last(&jane),
    };
    for (signer, key, error) in [
        ("admin@bobsflour", &bob.admin, Error::NotAuthorized),
        ("orders@janesbakery", &orders, Error::NotAuthorized),
        ("admin@janesbakery", &bob.admin, Error::UnknownSigner),
    ] {
        let document = change.sign(&id(signer), &at(0), key).unwrap();
        assert_eq!(network.register(&document, 3), Err(error), "{signer}");
    }
}

#[test]
fn retired_key_is_valid_only_for_documents_received_earlier() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let new = new_key();
    let (early, unproven) = (
        note("admin@janesbakery", &jane.admin),
        note("admin@janesbakery", &jane.admin),
    );
    network.record_time(&early, 2);
    network
        .change_keys(&jane, &jane.admin, 3, |c| {
            c.add = vec![record(&new)];
            c.invalidate = vec![invalidation(&jane.admin, Retired, None)];
        })
        .unwrap();
    network.record_time(&unproven, 4);

    let registry = network.registry();
    assert_eq!(registry.check_signer(&early), Ok(()));
    assert_eq!(
        registry.check_signer(&unproven),
        Err(Error::KeyInvalidated(Retired))
    );
    assert_eq!(
        registry.check_signer(&note("admin@janesbakery", &new)),
        Ok(())
    );
    let result = network.change_keys(&jane, &jane.admin, 5, |c| c.add = vec![record(&new_key())]);
    assert_eq!(result, Err(Error::KeyInvalidated(Retired)));
}

#[test]
fn compromised_key_is_valid_only_before_the_compromise() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let before = note("admin@janesbakery", &jane.admin);
    let during = note("admin@janesbakery", &jane.admin);
    network.record_time(&before, 2);
    network.record_time(&during, 4);
    let compromise = invalidation(&jane.admin, Compromised, Some(3));
    network
        .change_keys(&jane, &jane.recovery, 5, |c| {
            c.add = vec![record(&new_key())];
            c.invalidate = vec![compromise];
        })
        .unwrap();
    let registry = network.registry();
    assert_eq!(registry.check_signer(&before), Ok(()));
    assert_eq!(
        registry.check_signer(&during),
        Err(Error::KeyInvalidated(Compromised))
    );

    // A compromised key cannot later be described as merely retired.
    let retire = invalidation(&jane.admin, Retired, None);
    let result = network.change_keys(&jane, &jane.recovery, 6, |c| c.invalidate = vec![retire]);
    assert!(matches!(result, Err(Error::InvalidRecord(_))));
}

#[test]
fn order_in_the_chain_decides_when_times_are_equal() {
    // Everything after the registrations is received at the same time.
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let before = note("admin@janesbakery", &jane.admin);
    let after = note("admin@janesbakery", &jane.admin);
    network.record_time(&before, 2);
    let change = |status, since| {
        let old = invalidation(&jane.admin, status, since);
        move |c: &mut KeyChange| {
            c.add = vec![record(&new_key())];
            c.invalidate = vec![old];
        }
    };

    network
        .change_keys(&jane, &jane.admin, 2, change(Retired, None))
        .unwrap();
    network.record_time(&after, 2);
    assert_eq!(network.registry().check_signer(&before), Ok(()));
    assert_eq!(
        network.registry().check_signer(&after),
        Err(Error::KeyInvalidated(Retired))
    );

    // The start of a compromise is a time, not a place in the chain.
    network
        .change_keys(&jane, &jane.recovery, 2, change(Compromised, Some(2)))
        .unwrap();
    assert_eq!(
        network.registry().check_signer(&before),
        Err(Error::KeyInvalidated(Compromised))
    );
}

#[test]
fn recovery_key_takes_control_back_from_a_thief() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let (thief, replacement) = (new_key(), new_key());
    // The thief stole the admin key, adds a key and invalidates the original.
    network
        .change_keys(&jane, &jane.admin, 2, |c| {
            c.add = vec![record(&thief)];
            c.invalidate = vec![invalidation(&jane.admin, Compromised, None)];
        })
        .unwrap();
    let new_recovery = RecoveryKeyChange {
        recovery_key: recovery_record(&new_key()),
        previous: network.last(&jane),
    };
    let document = jane.sign(&new_recovery, &thief);
    assert_eq!(network.register(&document, 3), Err(Error::NotAuthorized));
    let result = network.change_keys(&jane, &thief, 3, |c| c.invalidate_all = Some(Retired));
    assert_eq!(result, Err(Error::NotAuthorized));

    network
        .change_keys(&jane, &jane.recovery, 4, |c| {
            c.invalidate_all = Some(Compromised);
            c.add = vec![record(&replacement)];
        })
        .unwrap();
    let keys = network.registry().keys(&jane.admin_id()).unwrap();
    let active: Vec<_> = keys
        .iter()
        .filter(|k| k.status() == KeyStatus::Active)
        .map(|k| k.key().clone())
        .collect();
    assert_eq!(active, [replacement.public_key()]);
}

#[test]
fn thief_cannot_protect_a_stolen_key_by_invalidating_it() {
    // The thief retires the key, or says that the compromise has only just started. The
    // owner corrects this either for all keys or for that one.
    for thief_says in [(Retired, None), (Compromised, Some(4))] {
        for owner_names_the_key in [false, true] {
            let mut network = Network::new();
            let jane = network.join("janesbakery", 1);
            let stolen = new_key();
            network
                .change_keys(&jane, &jane.admin, 2, |c| c.add = vec![record(&stolen)])
                .unwrap();
            let false_document = note("admin@janesbakery", &stolen);
            network.record_time(&false_document, 3);
            network
                .change_keys(&jane, &jane.admin, 4, |c| {
                    c.invalidate = vec![invalidation(&stolen, thief_says.0, thief_says.1)];
                })
                .unwrap();
            assert_eq!(network.registry().check_signer(&false_document), Ok(()));

            network
                .change_keys(&jane, &jane.recovery, 5, |c| {
                    if owner_names_the_key {
                        c.invalidate = vec![invalidation(&stolen, Compromised, Some(2))];
                    } else {
                        c.invalidate_all = Some(Compromised);
                    }
                })
                .unwrap();
            assert_eq!(
                network.registry().check_signer(&false_document),
                Err(Error::KeyInvalidated(Compromised))
            );
        }
    }
}

#[test]
fn start_of_a_compromise_can_only_become_earlier() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let (stolen, other) = (new_key(), new_key());
    network
        .change_keys(&jane, &jane.admin, 2, |c| {
            c.add = vec![record(&stolen), record(&other)];
        })
        .unwrap();
    let by_stolen = note("admin@janesbakery", &stolen);
    let by_other = note("admin@janesbakery", &other);
    network.record_time(&by_stolen, 3);
    network.record_time(&by_other, 3);

    // A start that is given for one key is kept when all keys are declared compromised.
    network
        .change_keys(&jane, &jane.recovery, 6, |c| {
            c.invalidate = vec![invalidation(&stolen, Compromised, Some(4))];
            c.invalidate_all = Some(Compromised);
        })
        .unwrap();
    let compromised = Err(Error::KeyInvalidated(Compromised));
    assert_eq!(network.registry().check_signer(&by_stolen), Ok(()));
    assert_eq!(network.registry().check_signer(&by_other), compromised);

    for (status, since) in [
        (Compromised, Some(4)),
        (Compromised, Some(5)),
        (Retired, None),
    ] {
        let result = network.change_keys(&jane, &jane.recovery, 6, |c| {
            c.invalidate = vec![invalidation(&stolen, status, since)];
        });
        assert!(matches!(result, Err(Error::InvalidRecord(_))));
    }
    network
        .change_keys(&jane, &jane.recovery, 6, |c| {
            c.invalidate = vec![invalidation(&stolen, Compromised, Some(3))];
        })
        .unwrap();
    assert_eq!(network.registry().check_signer(&by_stolen), compromised);
}

#[test]
fn recovery_key_can_sign_only_what_recovery_needs() {
    let mut network = Network::new();
    let domain = network.join("uk.com", 1);
    let bakery = Owner::new("janesbakery.uk.com");
    let approval = |previous| SuborganizationApproval {
        organization: bakery.name.parse().unwrap(),
        recovery_key: key_hash(&bakery.recovery),
        previous,
    };
    let account = |previous| AccountRegistration {
        id: id("orders@uk.com"),
        key: record(&new_key()),
        previous,
    };

    let last = network.last(&domain);
    let refused = Err(Error::NotAuthorized);
    let by_recovery_key = domain.sign(&approval(last.clone()), &domain.recovery);
    assert_eq!(network.register(&by_recovery_key, 2), refused);
    let by_recovery_key = domain.sign(&account(last.clone()), &domain.recovery);
    assert_eq!(network.register(&by_recovery_key, 2), refused);

    let approval = domain.sign(&approval(last), &domain.admin);
    network.register(&approval, 2).unwrap();
    let withdrawal = SuborganizationWithdrawal {
        approval: approval.hash(),
        previous: network.last(&domain),
    };
    network
        .register(&domain.sign(&withdrawal, &domain.recovery), 3)
        .unwrap();

    // The owner can use the recovery key to add an administrator key, and then use that.
    let new_admin = new_key();
    network
        .change_keys(&domain, &domain.recovery, 4, |c| {
            c.add = vec![record(&new_admin)]
        })
        .unwrap();
    let by_new_admin = domain.sign(&account(network.last(&domain)), &new_admin);
    assert_eq!(network.register(&by_new_admin, 5), Ok(()));
}

#[test]
fn recovery_key_can_be_replaced() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let new_recovery = new_key();
    let change = RecoveryKeyChange {
        recovery_key: recovery_record(&new_recovery),
        previous: network.last(&jane),
    };
    network
        .register(&jane.sign(&change, &jane.recovery), 2)
        .unwrap();
    let add = |c: &mut KeyChange| c.add = vec![record(&new_key())];
    let old = network.change_keys(&jane, &jane.recovery, 3, add);
    assert_eq!(old, Err(Error::UnknownSigner));
    assert_eq!(network.change_keys(&jane, &new_recovery, 3, add), Ok(()));
}

#[test]
fn old_recovery_key_cannot_be_used_again() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let (second, third) = (new_key(), new_key());
    let mut current = &jane.recovery;
    for next in [&second, &third] {
        let change = RecoveryKeyChange {
            recovery_key: recovery_record(next),
            previous: network.last(&jane),
        };
        network.register(&jane.sign(&change, current), 2).unwrap();
        current = next;
    }

    for old in [&jane.recovery, &second] {
        let previous = network.last(&jane);
        let as_recovery_key = RecoveryKeyChange {
            recovery_key: recovery_record(old),
            previous: previous.clone(),
        };
        let as_recovery_key = jane.sign(&as_recovery_key, &third);
        let as_account_key = jane.account("orders", old, previous);
        for document in [as_recovery_key, as_account_key] {
            let result = network.register(&document, 3);
            assert!(matches!(result, Err(Error::InvalidRecord(_))));
        }
        let as_admin_key = |c: &mut KeyChange| c.add = vec![record(old)];
        let result = network.change_keys(&jane, &jane.admin, 3, as_admin_key);
        assert!(matches!(result, Err(Error::InvalidRecord(_))));
    }
}

#[test]
fn suborganization_needs_approval_that_can_be_withdrawn() {
    let mut network = Network::new();
    let domain = network.join("uk.com", 1);
    let bob = network.join("bobsflour", 1);
    let (bakery, imposter) = (
        Owner::new("janesbakery.uk.com"),
        Owner::new("janesbakery.uk.com"),
    );

    let wrong_parent = bob.approval(&bakery, network.last(&bob));
    assert_eq!(
        network.register(&wrong_parent, 2),
        Err(Error::NotAuthorized)
    );
    let approval = domain.approval(&bakery, network.last(&domain));
    let approved = Some(approval.hash());
    assert_eq!(
        network.register(&bakery.registration(approved.clone()), 2),
        Err(Error::NotApproved)
    );
    network.register(&approval, 2).unwrap();
    assert_eq!(
        network.register(&imposter.registration(approved.clone()), 2),
        Err(Error::NotApproved)
    );
    network.register(&bakery.registration(approved), 2).unwrap();

    // Withdrawal works even if the suborganization has replaced its recovery key.
    let new_recovery = new_key();
    let change = RecoveryKeyChange {
        recovery_key: recovery_record(&new_recovery),
        previous: network.last(&bakery),
    };
    network
        .register(&bakery.sign(&change, &bakery.recovery), 3)
        .unwrap();
    let early = note("admin@janesbakery.uk.com", &bakery.admin);
    network.record_time(&early, 3);

    let withdrawal = SuborganizationWithdrawal {
        approval: approval.hash(),
        previous: network.last(&domain),
    };
    // All of these have the same time, so their order in the chain decides.
    network
        .register(&domain.sign(&withdrawal, &domain.admin), 3)
        .unwrap();
    let late = note("admin@janesbakery.uk.com", &bakery.admin);
    network.record_time(&late, 3);
    let registry = network.registry();
    assert_eq!(registry.check_signer(&early), Ok(()));
    assert_eq!(registry.check_signer(&late), Err(Error::ApprovalWithdrawn));
    let add = |c: &mut KeyChange| c.add = vec![record(&new_key())];
    for key in [&bakery.admin, &new_recovery] {
        let result = network.change_keys(&bakery, key, 5, add);
        assert_eq!(result, Err(Error::ApprovalWithdrawn));
    }
}

#[test]
fn other_suborganizations_are_not_supported_yet() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let domain = network.join("uk.com", 1);
    let bakery = Owner::new("janesbakery.uk.com");
    let approval = domain.approval(&bakery, network.last(&domain));
    network.register(&approval, 2).unwrap();
    let registration = bakery.registration(Some(approval.hash()));
    network.register(&registration, 2).unwrap();

    for (parent, name) in [
        (&jane, "east.janesbakery"),
        (&bakery, "east.janesbakery.uk.com"),
    ] {
        let unsupported = Error::UnsupportedSuborganization(name.parse().unwrap());
        let message = unsupported.to_string();
        assert!(message.contains("not supported yet"), "{message}");
        let unsupported = Err(unsupported);
        let child = Owner::new(name);
        let approval = parent.approval(&child, network.last(parent));
        assert_eq!(network.register(&approval, 3), unsupported, "{name}");
        for approval in [None, Some(approval.hash())] {
            let result = network.register(&child.registration(approval), 3);
            assert_eq!(result, unsupported, "{name}");
        }
    }
}

#[test]
fn suborganization_of_notary_can_register_notaries() {
    let mut network = Network::new();
    let east = Owner::new("east.notary");
    let notary_key = new_key();
    let previous = network.last(&network.notary_owner);
    let approval = network.notary_owner.approval(&east, previous);
    network.register(&approval, 1).unwrap();
    let registration = east.registration(Some(approval.hash()));
    network.register(&registration, 1).unwrap();
    let account = east.account("first", &notary_key, registration.hash());
    network.register(&account, 1).unwrap();

    let withdrawal = SuborganizationWithdrawal {
        approval: approval.hash(),
        previous: network.last(&network.notary_owner),
    };
    let withdrawal = network
        .notary_owner
        .sign(&withdrawal, &network.notary_owner.admin);

    // The new notary continues the chain.
    let mut second = Notary::new(
        id("first@east.notary"),
        store([notary_key]),
        network.registry().clone(),
    )
    .unwrap();
    let jane = Owner::new("janesbakery");
    second.register(&jane.registration(None), &at(2)).unwrap();
    // After approval is withdrawn, its receipts are no longer accepted.
    second.register(&withdrawal, &at(3)).unwrap();
    let result = second.register(&Owner::new("bobsflour").registration(None), &at(4));
    assert_eq!(result, Err(Error::ApprovalWithdrawn));
}

#[test]
fn receipts_must_come_from_a_notary_and_continue_the_chain() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 2);
    let document = note("admin@janesbakery", &jane.admin);
    let receipt = |network: &Network| Receipt {
        document: document.hash(),
        received: at(3),
        confirms: Confirmation::Time,
        previous_receipt: network.registry().last_receipt().cloned(),
    };
    let good = receipt(&network);
    let mut registry = network.registry().clone();
    for (signer, key, error) in [
        ("admin@janesbakery", &jane.admin, Error::NotAuthorized),
        (
            "admin@notary",
            &network.notary_owner.admin,
            Error::NotAuthorized,
        ),
        ("fake@notary", &jane.admin, Error::UnknownSigner),
        ("first@notary", &jane.admin, Error::UnknownSigner),
    ] {
        let signed = good.sign(&id(signer), &at(3), key).unwrap();
        assert_eq!(registry.apply(&document, &signed), Err(error), "{signer}");
    }

    // A receipt that was valid once cannot be used again, and time cannot go backward.
    let (old_document, old_receipt) = network.chain[0].clone();
    assert_eq!(
        registry.apply(&old_document, &old_receipt),
        Err(Error::HistoryConflict)
    );
    assert!(network.notary.record_time(&document, &at(1)).is_err());
    network.record_time(&document, 3);
    let (_, genuine) = network.chain[1].clone();
    assert!(registry.apply(&old_document, &genuine).is_err());
    assert_eq!(
        registry.apply(&document, &genuine),
        Ok(Outcome::TimeRecorded)
    );
}

#[test]
fn untrusted_notary_organization_is_rejected() {
    let owner = Owner::new("notary");
    let registration = owner.registration(None);
    let first = owner.account("first", &new_key(), registration.hash());
    let start = |authority: KnownRegistrations, first: &Document| {
        let suffixes = PublicSuffixes::default();
        Registry::new(Arc::new(authority), suffixes, &registration, first).map(drop)
    };
    assert_eq!(
        start(KnownRegistrations::built_in(), &first),
        Err(Error::NameNotAllowed)
    );
    let trusted: KnownRegistrations = [registration.hash()].into_iter().collect();
    assert_eq!(start(trusted.clone(), &first), Ok(()));
    let not_a_notary = owner.account("info", &new_key(), registration.hash());
    assert!(matches!(
        start(trusted, &not_a_notary),
        Err(Error::InvalidRecord(_))
    ));
}

const CAKE_SCHEMA: &str =
    r#"{"name":"cake","version":1,"schema":{"type":"object","required":["flavor"]}}"#;

#[test]
fn every_node_checks_schemas() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let mut node = network.registry().clone();
    let sign = |key: &SigningKey, data: &str| schema_document("admin@janesbakery", key, data);

    let forged = sign(&new_key(), CAKE_SCHEMA);
    assert_eq!(node.add_schema(&forged), Err(Error::UnknownSigner));
    let endless = r##"{"$ref":"#/$defs/a","$defs":{"a":{"$ref":"#/$defs/a"}}}"##;
    let many = (0..101).map(|i| format!(r#""f{i}":{{"pattern":"^a$"}}"#));
    let many = format!(
        r#"{{"properties":{{{}}}}}"#,
        many.collect::<Vec<_>>().join(",")
    );
    for harmful in [endless, &many, r#"{"allOf":[{}]}"#] {
        let data = format!(r#"{{"name":"cake","version":1,"schema":{harmful}}}"#);
        assert!(node.add_schema(&sign(&jane.admin, &data)).is_err());
    }

    let schema = sign(&jane.admin, CAKE_SCHEMA);
    let reference = SchemaReference::Hash(schema.hash());
    let cake = |data| document("admin@janesbakery", &jane.admin, "cake", &reference, data);
    let good = cake(r#"{"flavor":"lemon"}"#);
    let unknown = Err(Error::UnknownSchema(reference.clone()));
    assert_eq!(node.check_document(&good), unknown);
    assert_eq!(node.add_schema(&schema), Ok(()));
    assert_eq!(node.check_document(&good), Ok(()));
    let bad = node.check_document(&cake("{}"));
    assert!(matches!(bad, Err(Error::SchemaViolation(_))));
}

#[test]
fn schema_stays_usable_after_its_authors_key_is_invalidated() {
    for status in [Retired, Compromised] {
        let mut network = Network::new();
        let jane = network.join("janesbakery", 1);
        let bob = network.join("bobsflour", 1);
        let schema = schema_document("admin@janesbakery", &jane.admin, CAKE_SCHEMA);
        let reference = SchemaReference::Hash(schema.hash());
        let data = r#"{"flavor":"lemon"}"#;
        let cake = document("admin@bobsflour", &bob.admin, "cake", &reference, data);
        let mut running = network.registry().clone();
        running.add_schema(&schema).unwrap();

        let start = network.chain.len();
        network
            .change_keys(&jane, &jane.recovery, 2, |c| {
                c.add = vec![record(&new_key())];
                c.invalidate = vec![invalidation(&jane.admin, status, None)];
            })
            .unwrap();
        for (document, receipt) in &network.chain[start..] {
            let _ = running.apply(document, receipt).unwrap();
        }
        let mut new = network.registry().clone();
        new.add_schema(&schema).unwrap();
        for node in [&running, &new] {
            assert_eq!(node.check_document(&cake), Ok(()));
            // It is still possible to find out that the key is no longer good.
            let invalidated = Err(Error::KeyInvalidated(status));
            assert_eq!(node.check_signer(&schema), invalidated);
        }
    }
}

#[test]
fn library_finds_the_active_key_of_a_principal() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let keys = MemoryKeyStore::new();
    let (first, second) = (
        keys.generate(SignatureAlgorithm::MlDsa65).unwrap(),
        keys.generate(SignatureAlgorithm::MlDsa65).unwrap(),
    );
    let orders = id("orders@janesbakery");
    let find = |network: &Network, id: &PrincipalId| {
        let signer = network.registry().find_signer(&keys, id)?;
        Ok(signer.public_key())
    };
    assert_eq!(find(&network, &orders), Err(Error::UnknownSigner));

    let account = AccountRegistration {
        id: orders.clone(),
        key: KeyRecord::new(&first.public_key()),
        previous: network.last(&jane),
    };
    network
        .register(&jane.sign(&account, &jane.admin), 2)
        .unwrap();
    assert_eq!(find(&network, &orders), Ok(first.public_key()));

    // After the key is replaced, the library uses the new one.
    network
        .change_keys(&jane, &jane.admin, 3, |c| {
            c.id = orders.clone();
            c.add = vec![KeyRecord::new(&second.public_key())];
            c.invalidate = vec![Invalidation {
                key: first.public_key().fingerprint(),
                status: Retired,
                since: None,
            }];
        })
        .unwrap();
    assert_eq!(find(&network, &orders), Ok(second.public_key()));

    let admin = jane.admin_id();
    assert_eq!(find(&network, &admin), Err(Error::NoSigningKey(admin)));
}

#[test]
fn thief_cannot_keep_recovery_from_taking_effect() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let replacement = new_key();
    let recovery = KeyChange {
        id: jane.admin_id(),
        add: vec![record(&replacement)],
        invalidate: vec![],
        invalidate_all: Some(Compromised),
        previous: network.last(&jane),
    };
    let recovery = jane.sign(&recovery, &jane.recovery);
    // The thief's change lands first.
    let thief = jane.account("thief", &new_key(), network.last(&jane));
    network.register(&thief, 2).unwrap();
    network.register(&recovery, 2).unwrap();

    // The next ordinary change follows the recovery record.
    assert_eq!(network.last(&jane), recovery.hash());
    let result = network.change_keys(&jane, &replacement, 3, |c| c.add = vec![record(&new_key())]);
    assert_eq!(result, Ok(()));

    // Nobody can make the recovery take effect again.
    let again = network.register(&recovery, 4);
    assert!(matches!(again, Err(Error::InvalidRecord(_))));

    // A recovery record must still belong to this organization's history.
    let bob = network.join("bobsflour", 4);
    let foreign = KeyChange {
        id: jane.admin_id(),
        add: vec![record(&new_key())],
        invalidate: vec![],
        invalidate_all: None,
        previous: network.last(&bob),
    };
    let result = network.register(&jane.sign(&foreign, &jane.recovery), 5);
    assert_eq!(result, Err(Error::HistoryConflict));
}
