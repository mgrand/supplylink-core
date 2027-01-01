# supply-link-core
This repository contains the core functionality library for supply-link nodes.

## Overview of Supply-Link
Supply-link is software under construction. It is intended to support a decentralized
supply chain for small businesses. Each business that participates in supply-link will
be a node in a network of many merchants, manufacturers, logistics suppliers and others.

The initial release of supply-link will support the tracking of tangible goods from their
origin through OEMs, middlemen, retailers and the ultimate customer. Later releases will
provide mechanisms for reputation management, security, discovering new suppliers and 
customers and the exchange and management of business documents related to transactions 
and goods.

The hardware requirements for running a supply-link business node are intended to be small.
The minimum requirement will be a smartphone and a printer that the smartphone can
connect to.

In addition to business nodes, supply-link will include some server nodes. Server nodes
will facilitate the on-boarding of new nodes to supply-link. They will provide additional
services such as:
* Indexes that allow things to be found quickly.
* Merkle trees to ensure the authenticity of shared configuration information for the
  supply-link network.
* Access to a history chain of notaries' signed receipts, which shows when documents were
  received and that they have not been altered.

In the future, hashes from the history chain, or the root of the Merkle tree for shared
configuration, may also be stored on a public blockchain for additional security.

## How the History Chain Works
Notaries are trusted principals that confirm when they received a document. For each one, a
notary signs a receipt and adds it to the end of the history chain. All notaries share one
chain. A receipt contains:
* The hash of the document. If the document is changed in any way, its hash no longer matches.
* The time when the notary received the document.
* Whether the notary checked the document as a registration, or only confirms the time.
* The hash of the previous receipt in the chain. Only the first receipt has none.

```text
 Receipt 1            Receipt 2            Receipt 3
 document A   <----   document B   <----   document C
 no previous          hash of              hash of
                      receipt 1            receipt 2
```

This has several uses:
* **Detecting changes:** each receipt depends on all those before it. Changing, removing or
  inserting an old receipt would break the link from the next one, so anyone who has a later
  receipt can detect it.
* **Settling conflicts:** if two people try to register the same ID, the one whose
  registration comes first in the chain gets it.
* **Agreeing on who is registered:** each node reads the chain from the beginning and applies
  the same rules, so all nodes reach the same result without having to trust each other.
* **Limiting the damage from a stolen key:** the chain shows which documents existed before
  the key was stolen, so those can still be trusted.

The chain contains hashes and not the documents themselves. It is not a blockchain in the usual
sense, because it has no mining or cryptocurrency, and only registered notaries can add to it.

The chain alone cannot stop the notaries from working together to replace recent receipts that
nobody else has seen yet. Storing its hashes on a public blockchain would make that harder.

## The Core Library
The core library will be used by supply-link business nodes, server nodes and any 
additional kinds of nodes that may exist in the future to supply common functionality. The
features of the core library will include:
* Storing JSON or BSON documents in a distributed hash map.
* Managing reputation ratings for nodes that participate in the distributed hash map.
* Managing schemas for JSON and BSON documents securely.
* Registering businesses and other principals.
* Advertising the public signature verification keys for principals.
* Managing trust scores for principals and products.

## Current Status
The core library is at an early stage and is not ready for production use. Its document
format and interfaces may still change.

These parts work today:
* Signed JSON and BSON documents, using quantum-resistant ML-DSA-65 signatures and SHA-384
  hashes.
* Registering organizations and other principals, including replacing and invalidating their keys.
  Suborganizations are supported only for notaries, and for IDs such as `janesbakery.uk.com`.
* A single notary, which gives evidence of when documents were received and settles
  competing registrations.
* Record types defined by schemas, which anyone can publish and every node checks. JSON
  and BSON data must conform to its schema.

These parts have not been started: the distributed hash map, reputation ratings, trust
scores and Merkle trees.

To learn more, see:
* [`docs/architecture-decisions.md`](docs/architecture-decisions.md) for the design and the
  reasons for it.
* [`docs/storage-architecture.md`](docs/storage-architecture.md) for the planned way to store and
  find documents, which will replace the single history chain.
* [`docs/use-cases.md`](docs/use-cases.md) for the situations that supply-link should support, and
  the problems that they show.
* [`docs/registration-records.md`](docs/registration-records.md) for the registration
  records.
* [`docs/consumer-guidance.md`](docs/consumer-guidance.md) for advice to authors of software
  that uses the library.

To run the tests, install Rust and a C compiler, then run `cargo test`.

## License
Supply-link is licensed under the [Apache License 2.0](LICENSE). The core library also contains
the Public Suffix List, which is licensed under the Mozilla Public License 2.0. See
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
