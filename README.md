# supply-link-core
This repository contains the core functionality library for supply-link nodes.

## Overview of Supply-Link
Supply-link is software under construction. It is intended to support a decentralized
supply chain for small businesses. Each business that participates in supply-link will
be a node in a network of many merchants, manufacturer, logistics suppliers and others. 

The initial release of supply-link will support the tracking of tangible goods from their
origin through OEMs, middlemen, retailers and the ultimate customer. Later releases will
provide mechanisms for reputation management, security, discovering new suppliers and 
customers and the exchange and management of business documents related to transactions 
and goods.

The hardware requirement running a supply-link business node is intended to be small.
The minimum requirement will be a smartphone and a printer that the smartphone can
connect to.

In addition to business nodes, supply-link will include some server nodes. Server nodes
will facilitate the on-boarding of new nodes to supply-link. They will provide additional
services such as
* storing indexes to allow things to be found quickly.
* Merkle trees to ensure the authenticity of shared configuration information for the
  supply-link network.
* Access to a blockchain that ensures high value information has not been altered.

## The Core Library
The core library will be used by supply-link business nodes, server nodes and any 
additional kinds of nodes that may exist in the future to supply common functionality. The
features of the core library will include:
* Storing JSON or BSON documents in a distributed hash map.
* Manage reputation ratings for nodes that participate in the distributed hash map.
* Managing schemas for JSON and BSON documents securely.
* Registering Businesses and other principals.
* Advertising the public signature verification keys for principals.
* Managing trust scores for principals and products.

## Current Status
The core library is at an early stage and is not ready for production use. Its document
format and interfaces may still change.

These parts work today:
* Signed JSON and BSON documents, using quantum-resistant ML-DSA-65 signatures and SHA-384
  hashes.
* Registering organizations, suborganizations and other principals, including replacing and
  invalidating their keys.
* A single notary, which gives evidence of when documents were received and settles
  competing registrations.
* Record types defined by schemas, and the validation of those schemas. BSON data is not
  checked against its schema yet.

These parts have not been started: the distributed hash map, reputation ratings, trust
scores and Merkle trees.

To learn more, see:
* [`docs/architecture-decisions.md`](docs/architecture-decisions.md) for the design and the
  reasons for it.
* [`docs/registration-records.md`](docs/registration-records.md) for the registration
  records.
* [`docs/consumer-guidance.md`](docs/consumer-guidance.md) for advice to authors of software
  that uses the library.

To run the tests, install Rust and a C compiler, then run `cargo test`.
