//! Simulations of how businesses and customers use supply-link.

mod common;

use std::collections::HashMap;

use common::*;
use serde_json::{Value, json};
use supply_link_core::records::{Confirmation, InvalidationReason, KeyChange, Receipt, Record};
use supply_link_core::{
    ContentHash, Document, Error, Outcome, PrincipalId, Registry, SchemaReference, SigningKey,
};

const STEP_SCHEMA: &str = r#"{"name":"production_step","version":1,"schema":{
    "type":"object","required":["product","sources"],"additionalProperties":false,
    "properties":{"product":{"type":"string"},
                  "sources":{"type":"array","items":{"type":"string"}}}}}"#;

/// Stands for the distributed hash map. Nothing in it can be trusted.
#[derive(Default)]
struct Storage(HashMap<ContentHash, Vec<u8>>);

impl Storage {
    fn store(&mut self, document: &Document) -> ContentHash {
        let hash = document.hash();
        self.0.insert(hash.clone(), document.as_bytes().to_vec());
        hash
    }
}

#[derive(Debug, PartialEq)]
enum Problem {
    Missing,
    /// The stored bytes do not have the hash that was asked for.
    Altered,
    Invalid(Error),
}

/// What a customer's software does with the hash on a label: fetch the document, check it,
/// and do the same with everything that it was made from. The result lists each product and
/// who signed for it.
fn trace(
    label: &ContentHash,
    storage: &Storage,
    registry: &Registry,
) -> Result<Vec<(String, PrincipalId)>, Problem> {
    let mut history = Vec::new();
    let mut waiting = vec![label.clone()];
    while let Some(hash) = waiting.pop() {
        let bytes = storage.0.get(&hash).ok_or(Problem::Missing)?;
        if !hash.matches(bytes) {
            return Err(Problem::Altered);
        }
        let document = Document::from_bytes(bytes).map_err(Problem::Invalid)?;
        let _ = registry
            .check_document(&document)
            .map_err(Problem::Invalid)?;
        let data: Value = serde_json::from_slice(document.data()).unwrap();
        for source in data["sources"].as_array().unwrap() {
            waiting.push(source.as_str().unwrap().parse().map_err(Problem::Invalid)?);
        }
        let product = data["product"].as_str().unwrap().to_owned();
        history.push((product, document.signer().clone()));
    }
    Ok(history)
}

/// A farm, a mill, a bakery and a shop, and the cake that they made.
struct CakeSupplyChain {
    network: Network,
    /// What a customer's phone knows.
    registry: Registry,
    schema: SchemaReference,
    storage: Storage,
    bakery: Owner,
    /// The hashes of the documents for the wheat, flour, cake and sale.
    steps: Vec<ContentHash>,
}

impl CakeSupplyChain {
    fn new() -> Self {
        let mut network = Network::new();
        let validation = network.start_validation();
        let farm = network.join("greenfarm", 1);
        let mill = network.join("bobsflour", 1);
        let bakery = network.join("janesbakery", 1);
        let shop = network.join("cornershop", 1);
        let mut registry = network.registry().clone();
        let schema = schema_document("admin@greenfarm", &farm.admin, STEP_SCHEMA);
        let schema = validation
            .publish(&schema, &mut network, &mut registry)
            .unwrap();

        let mut storage = Storage::default();
        let mut steps: Vec<ContentHash> = Vec::new();
        for (owner, product) in [
            (&farm, "wheat"),
            (&mill, "flour"),
            (&bakery, "cake"),
            (&shop, "sale of a cake"),
        ] {
            let sources = steps.last().into_iter().cloned().collect();
            let signer = format!("admin@{}", owner.name);
            let step = production_step(&signer, &owner.admin, &schema, product, sources);
            steps.push(storage.store(&step));
        }
        Self {
            network,
            registry,
            schema,
            storage,
            bakery,
            steps,
        }
    }

    fn trace(&self, label: &ContentHash) -> Result<Vec<(String, PrincipalId)>, Problem> {
        trace(label, &self.storage, &self.registry)
    }
}

fn production_step(
    signer: &str,
    key: &SigningKey,
    schema: &SchemaReference,
    product: &str,
    sources: Vec<ContentHash>,
) -> Document {
    let sources: Vec<String> = sources.iter().map(ContentHash::to_string).collect();
    let data = json!({"product": product, "sources": sources}).to_string();
    document(signer, key, "production_step", schema, &data)
}

#[test]
fn customer_traces_a_cake_back_to_the_farm() {
    let chain = CakeSupplyChain::new();
    // The label contains the hash as text.
    let label = chain.steps.last().unwrap().to_string();
    let history = chain.trace(&label.parse().unwrap()).unwrap();
    let expected = [
        ("sale of a cake", "admin@cornershop"),
        ("cake", "admin@janesbakery"),
        ("flour", "admin@bobsflour"),
        ("wheat", "admin@greenfarm"),
    ];
    assert_eq!(history, expected.map(|(p, s)| (p.to_owned(), id(s))));
}

#[test]
fn problem_anywhere_in_the_history_is_detected() {
    let label = 3;
    for step in 0..=label {
        let mut chain = CakeSupplyChain::new();
        let hash = chain.steps[step].clone();
        let stored = chain.storage.0.get_mut(&hash).unwrap();
        let position = stored.windows(9).position(|w| w == b"\"product\"").unwrap();
        stored[position + 11] ^= 1;
        assert_eq!(chain.trace(&chain.steps[label]), Err(Problem::Altered));
        chain.storage.0.remove(&hash);
        assert_eq!(chain.trace(&chain.steps[label]), Err(Problem::Missing));
    }
}

#[test]
fn counterfeit_goods_are_detected() {
    let mut chain = CakeSupplyChain::new();
    let flour = chain.steps[1].clone();
    let counterfeiter = chain.network.join("cheapcakes", 2);
    chain.registry = {
        let mut registry = chain.registry.clone();
        let (document, receipt) = chain.network.chain.last().unwrap();
        assert_eq!(registry.apply(document, receipt), Ok(Outcome::Applied));
        registry
    };
    let make = |signer: &str, key: &SigningKey| {
        production_step(signer, key, &chain.schema, "cake", vec![flour.clone()])
    };

    // The counterfeiter claims to be the bakery, but does not have its key.
    let forged = make("admin@janesbakery", &counterfeiter.admin);
    // The counterfeiter invents an account at the bakery.
    let invented = make("cakes@janesbakery", &counterfeiter.admin);
    // The counterfeiter changes the bakery's genuine document.
    let genuine = &chain.storage.0[&chain.steps[2]];
    let changed = String::from_utf8(genuine.clone())
        .unwrap()
        .replace(r#""cake""#, r#""gold cake""#);
    let changed = Document::from_bytes(changed.as_bytes()).unwrap();
    for (fake, error) in [
        (forged, Error::UnknownSigner),
        (invented, Error::UnknownSigner),
        (changed, Error::InvalidSignature),
    ] {
        let label = chain.storage.store(&fake);
        assert_eq!(chain.trace(&label), Err(Problem::Invalid(error)));
    }

    // Signed honestly, it shows who really made it.
    let honest = production_step(
        "admin@cheapcakes",
        &counterfeiter.admin,
        &chain.schema,
        "cake",
        vec![flour],
    );
    let label = chain.storage.store(&honest);
    assert_eq!(chain.trace(&label).unwrap()[0].1, id("admin@cheapcakes"));
}

/// This documents a limitation. The core library cannot tell that a genuine label was
/// copied onto other goods. See `docs/consumer-guidance.md`.
#[test]
fn copied_label_is_not_detected() {
    let chain = CakeSupplyChain::new();
    let genuine_label = chain.steps[2].to_string();
    let copied_label = genuine_label.clone();
    let history = chain.trace(&copied_label.parse().unwrap()).unwrap();
    assert_eq!(history[0].1, chain.bakery.admin_id());
}

/// A network with several kinds of records in its history chain.
fn busy_network() -> (Network, Vec<PrincipalId>) {
    let mut network = Network::new();
    let jane = network.join("janesbakery", 1);
    let bob = network.join("bobsflour", 2);
    let orders = jane.account("orders", &new_key(), network.last(&jane));
    network.register(&orders, 3).unwrap();
    network
        .change_keys(&bob, &bob.recovery, 4, |c: &mut KeyChange| {
            c.add = vec![record(&new_key())];
            c.invalidate = vec![invalidation(&bob.admin, InvalidationReason::Retired, None)];
        })
        .unwrap();
    network.record_time(&note("admin@janesbakery", &jane.admin), 5);
    network.join("cornershop", 6);
    let ids = [
        "admin@janesbakery",
        "orders@janesbakery",
        "admin@bobsflour",
        "admin@cornershop",
    ];
    (network, ids.map(id).to_vec())
}

#[test]
fn late_joiner_agrees_with_everyone_else() {
    let (network, ids) = busy_network();
    let mut late = network.start.clone();
    for (document, receipt) in &network.chain {
        // Everything arrives as bytes.
        let document = Document::from_bytes(document.as_bytes()).unwrap();
        let receipt = Document::from_bytes(receipt.as_bytes()).unwrap();
        let outcome = late.apply(&document, &receipt).unwrap();
        assert!(!matches!(outcome, Outcome::NoEffect(_)));
    }
    assert_eq!(late.last_receipt(), network.registry().last_receipt());
    for id in ids {
        assert!(late.keys(&id).is_some());
        assert_eq!(late.keys(&id), network.registry().keys(&id), "{id}");
        let name = id.organization();
        assert_eq!(late.last_record(name), network.registry().last_record(name));
    }
}

#[test]
fn late_joiner_rejects_a_damaged_history_chain() {
    let (network, _) = busy_network();
    let replay = |chain: &[(Document, Document)]| {
        let mut late = network.start.clone();
        chain
            .iter()
            .position(|(document, receipt)| late.apply(document, receipt).is_err())
    };
    assert_eq!(replay(&network.chain), None);
    let last = network.chain.len() - 1;
    for i in 0..last {
        // A receipt is missing.
        let mut chain = network.chain.clone();
        chain.remove(i);
        assert_eq!(replay(&chain), Some(i), "missing {i}");

        // Two receipts are in the wrong order.
        let mut chain = network.chain.clone();
        chain.swap(i, i + 1);
        assert_eq!(replay(&chain), Some(i), "swapped {i}");

        // A receipt is matched with a different document.
        let mut chain = network.chain.clone();
        chain[i].0 = chain[i + 1].0.clone();
        assert_eq!(replay(&chain), Some(i), "wrong document {i}");
    }
    for i in 0..=last {
        // A receipt has an altered time.
        let mut chain = network.chain.clone();
        let old = format!("T0{}", receipt_hour(&chain[i].1));
        let altered = String::from_utf8(chain[i].1.as_bytes().to_vec())
            .unwrap()
            .replace(&old, "T09");
        chain[i].1 = Document::from_bytes(altered.as_bytes()).unwrap();
        assert_eq!(replay(&chain), Some(i), "altered {i}");

        // A receipt was replaced by one from someone who is not a notary.
        let mut chain = network.chain.clone();
        let genuine = Receipt::read(&chain[i].1).unwrap();
        assert!(matches!(
            genuine.confirms,
            Confirmation::Registration | Confirmation::Time
        ));
        let forged = genuine.sign(&id("first@notary"), &at(1), &new_key());
        chain[i].1 = forged.unwrap();
        assert_eq!(replay(&chain), Some(i), "forged {i}");
    }
}

fn receipt_hour(receipt: &Document) -> char {
    let received = Receipt::read(receipt).unwrap().received.to_string();
    received.chars().nth(12).unwrap()
}
