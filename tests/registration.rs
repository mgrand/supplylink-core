//! Tests of registration, key changes and notaries that use only the public interface.

mod common;

use std::sync::Arc;

use common::*;
use supply_link_core::records::{
    AccountRegistration, Confirmation, Invalidation, InvalidationReason, KeyChange, KeyRecord,
    OrganizationRegistration, Receipt, Record, RecoveryKeyChange, SuborganizationWithdrawal,
};
use supply_link_core::{
    Document, Error, KeyStatus, KeyStore, KnownRegistrations, MemoryKeyStore, Notary, Outcome,
    PrincipalId, PublicSuffixes, Registry, SchemaCheck, SchemaValidator, SignatureAlgorithm,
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
        ("sales.janesbakery", Error::NotApproved),
        ("sales.example.com", Error::NotApproved),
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
        recovery_key: record(&jane.recovery),
        admin_key: record(&jane.admin),
        parent_approval: None,
    };
    let document = jane.sign(&registration, &jane.admin);
    assert_eq!(network.register(&document, 1), Err(Error::WrongKey));

    let same_key = OrganizationRegistration {
        admin_key: record(&jane.recovery),
        ..registration.clone()
    };
    let document = jane.sign(&same_key, &jane.recovery);
    assert!(matches!(
        network.register(&document, 1),
        Err(Error::InvalidRecord(_))
    ));

    let labeled = OrganizationRegistration {
        recovery_key: record(&jane.recovery).with_public_label("Safe"),
        ..registration
    };
    let document = jane.sign(&labeled, &jane.recovery);
    assert!(matches!(
        network.register(&document, 1),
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
        recovery_key: record(&new_key()),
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
fn recovery_key_can_be_replaced() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let new_recovery = new_key();
    let change = RecoveryKeyChange {
        recovery_key: record(&new_recovery),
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
fn suborganization_needs_approval_that_can_be_withdrawn() {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let bob = network.join("bobsflour", 1);
    let (east, imposter) = (
        Owner::new("east.janesbakery"),
        Owner::new("east.janesbakery"),
    );

    let wrong_parent = bob.approval(&east, network.last(&bob));
    assert_eq!(
        network.register(&wrong_parent, 2),
        Err(Error::NotAuthorized)
    );
    let approval = jane.approval(&east, network.last(&jane));
    let approved = Some(approval.hash());
    assert_eq!(
        network.register(&east.registration(approved.clone()), 2),
        Err(Error::NotApproved)
    );
    network.register(&approval, 2).unwrap();
    assert_eq!(
        network.register(&imposter.registration(approved.clone()), 2),
        Err(Error::NotApproved)
    );
    network.register(&east.registration(approved), 2).unwrap();

    // Withdrawal works even if the suborganization has replaced its recovery key.
    let new_recovery = new_key();
    let change = RecoveryKeyChange {
        recovery_key: record(&new_recovery),
        previous: network.last(&east),
    };
    network
        .register(&east.sign(&change, &east.recovery), 3)
        .unwrap();
    let early = note("admin@east.janesbakery", &east.admin);
    network.record_time(&early, 3);

    let withdrawal = SuborganizationWithdrawal {
        approval: approval.hash(),
        previous: network.last(&jane),
    };
    network
        .register(&jane.sign(&withdrawal, &jane.admin), 4)
        .unwrap();
    let registry = network.registry();
    assert_eq!(registry.check_signer(&early), Ok(()));
    let late = note("admin@east.janesbakery", &east.admin);
    assert_eq!(registry.check_signer(&late), Err(Error::ApprovalWithdrawn));
    let add = |c: &mut KeyChange| c.add = vec![record(&new_key())];
    for key in [&east.admin, &new_recovery] {
        let result = network.change_keys(&east, key, 5, add);
        assert_eq!(result, Err(Error::ApprovalWithdrawn));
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
    );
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
fn schemas_must_be_validated() {
    let mut network = Network::new();
    let validation = network.start_validation();
    let jane = network.join("janesbakery", 1);
    let mut node = network.registry().clone();

    let forged = schema_document("admin@janesbakery", &new_key(), CAKE_SCHEMA);
    assert_eq!(
        validation.publish(&forged, &mut node),
        Err(Error::UnknownSigner)
    );

    // Only the registered schema validator can vouch for a schema.
    let schema = schema_document("admin@janesbakery", &jane.admin, CAKE_SCHEMA);
    let imposter = Validation {
        validator: SchemaValidator::new(store([new_key()])),
    };
    assert_eq!(
        imposter.publish(&schema, &mut node),
        Err(Error::NoSigningKey(id("schemas@supply-link")))
    );

    let reference = validation.publish(&schema, &mut node).unwrap();
    let cake = |data| document("admin@janesbakery", &jane.admin, "cake", &reference, data);
    let good = node.check_document(&cake(r#"{"flavor":"lemon"}"#));
    assert_eq!(good, Ok(SchemaCheck::Conforms));
    let bad = node.check_document(&cake("{}"));
    assert!(matches!(bad, Err(Error::SchemaViolation(_))));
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
fn schema_validators_can_have_separate_keys() {
    let mut network = Network::new();
    let first = network.start_validation();
    let jane = network.join("janesbakery", 1);
    let second_key = new_key();
    let change = KeyChange {
        id: id("schemas@supply-link"),
        add: vec![record(&second_key)],
        invalidate: vec![],
        invalidate_all: None,
        previous: network.last(&network.supply_link),
    };
    let change = network
        .supply_link
        .sign(&change, &network.supply_link.admin);
    network.register(&change, 2).unwrap();

    let second = Validation {
        validator: SchemaValidator::new(store([second_key])),
    };
    for (validation, name) in [(&first, "cake"), (&second, "bread")] {
        let data = format!(r#"{{"name":"{name}","version":1,"schema":{{}}}}"#);
        let schema = schema_document("admin@janesbakery", &jane.admin, &data);
        let mut node = network.registry().clone();
        assert!(validation.publish(&schema, &mut node).is_ok());
    }
}

#[test]
fn schema_validator_refuses_unsafe_schemas() {
    let mut network = Network::new();
    let validation = network.start_validation();
    let jane = network.join("janesbakery", 1);
    let schema = schema_document(
        "admin@janesbakery",
        &jane.admin,
        r##"{"name":"cake","version":1,"schema":{"$ref":"#/$defs/a","$defs":{"a":{"$ref":"#/$defs/a"}}}}"##,
    );
    let result = validation.publish(&schema, &mut network.registry().clone());
    assert!(matches!(result, Err(Error::InvalidSchema(_))));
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
