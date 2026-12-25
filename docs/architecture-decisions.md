# Architecture Decisions

This file records the architectural decisions made for supply-link-core, in the
order they were made. If a decision is later changed, add a new entry and mark
the old one as superseded rather than rewriting it.

## 1. Principals are identified by an ID with email address syntax

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
Each principal (a business or other participant) is identified by an ID that is
separate from its public keys. The ID has the syntax of an email address, such as
`orders@example.com`, but it does not need to be a working email address.

### Reason
A principal must be able to replace its keys, for example after losing a phone,
without changing its identity.

Email address syntax was chosen because it has proved over time to work well in many
situations. IDs are not email addresses.

### Consequences
* The association between an ID and its public keys must be recorded and
  verifiable, because the ID does not prove who holds the keys.
* Software must not assume that mail can be delivered to an ID, or that a
  principal controls the domain that appears in its ID.

## 2. ID registration is first come, first served, with optional verification

* **Date:** 2026-12-25
* **Status:** Superseded by decisions 4 and 6

### Decision
Anyone may register an unused ID that is not reserved (see decision 3).
A principal that proves it controls the domain or email address in its ID is
marked as verified. Verification is optional.

### Reason
Joining must be easy for a small business that has only a smartphone and may not
own a domain. Verification gives others a way to detect impersonation.

### Consequences
* An unverified ID says nothing about who holds it. Software must clearly show
  when an ID is unverified.
* Verification status may be used as an input to trust scores.

## 3. Some account names are reserved within every domain

* **Date:** 2026-12-25
* **Status:** Superseded by decision 5

### Decision
The account name is the part of an ID before the `@`. These are reserved:

| Account name | Example | Meaning |
|---|---|---|
| `admin` | `admin@example.com` | An administrator |
| `info` | `info@example.com` | The entire organization, rather than an individual person |
| `info.<suborganization>` | `info.a@example.com` | Suborganization `a` of the organization |

### Consequences
* Registration must recognize reserved names and must not treat them as ordinary
  account names.
* Every account name that begins with `info.` is reserved.

## 4. Organization names are registered, not individual IDs

* **Date:** 2026-12-25
* **Status:** Accepted
* **Supersedes:** Decision 2

### Decision
The organization name is the part of an ID after the `@`. Organization names are
registered first come, first served. The principal that registers an organization
name controls every ID under it, including the reserved ones, and creates its other
accounts.

An organization name does not need to be a DNS domain name. For example,
`info@janesbakery` is a valid ID.

### Reason
Registering individual IDs would let a stranger take `admin` or `info` in someone
else's organization. Registering organization names prevents this, and gives
businesses that have no DNS domain full use of the reserved names.

### Consequences
* Someone can still register an organization name that matches another
  organization's name or DNS domain. Evidence of legitimacy (decision 6) addresses
  this.

## 5. Suborganizations are named after the `@`

* **Date:** 2026-12-25
* **Status:** Accepted
* **Supersedes:** Decision 3

### Decision
A suborganization is named by adding a qualifier to the front of the organization
name. Suborganization `a` of `example.com` is `a.example.com`. Suborganizations can
have suborganizations of their own.

These account names (the part of an ID before the `@`) are reserved in every
organization and suborganization:

| Account name | Examples | Meaning |
|---|---|---|
| `admin` | `admin@example.com`, `admin@a.example.com` | An administrator |
| `info` | `info@example.com`, `info@a.example.com` | The entire organization or suborganization, rather than an individual person |

### Reason
Each suborganization automatically gets its own reserved names and ordinary
accounts. The earlier form, `info.a@example.com`, had no obvious way to write the
ID of an ordinary person in suborganization `a`.

### Consequences
* A name such as `a.example.com` cannot be registered independently of
  `example.com` once `example.com` is registered.

## 6. Legitimacy is supported by extensible types of evidence

* **Date:** 2026-12-25
* **Status:** Accepted
* **Supersedes:** Decision 2

### Decision
A principal may present evidence that it legitimately represents an organization.
Ownership of a DNS domain is one type of evidence. Additional types are expected to
be supported in the future. Presenting evidence is optional.

### Consequences
* The design must allow new types of evidence to be added, and must not treat DNS
  domain ownership as the only form of verification.
* Software must clearly show when an organization has no evidence of legitimacy.
* Evidence may be used as an input to trust scores.

## 7. The Public Suffix List determines which names can be registered

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
* A name that ends in a public DNS suffix, as identified by the
  [Public Suffix List](https://publicsuffix.org), is registered exactly one level
  below the suffix, as in `example.com` or `example.co.uk`. Public suffixes
  themselves cannot be registered.
* Any other name is registered as a single word with no dots, such as
  `janesbakery`.
* Anything in front of a registered name is a suborganization, as in
  `east.janesbakery`.

### Reason
Without this rule, `example.com` would be a suborganization of `com`, and whoever
registered `com` could claim control of every name that ends in `.com`.

### Consequences
* All nodes must use the same version of the list, so it will be part of the
  network's shared configuration.
* If a new public suffix matches a name that is already registered, the existing
  registration is honored.

## 8. Shared configuration starts as a signed file

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
Shared configuration, such as the Public Suffix List, is initially distributed as a
signed file. A Merkle tree may be added later as an enhancement.

### Reason
A signed file is good enough for now, and avoids the complexity of a Merkle tree.

### Consequences
* Signing and verification must be implemented before shared configuration.
* Until a Merkle tree is added, nodes cannot efficiently prove that the history of
  the configuration has not been rewritten.

## 9. Every signature names its algorithm, which must be officially supported

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
The name of the signature algorithm is stored with every signature. The name must be
one of the officially supported algorithms. This applies whichever algorithms are
chosen.

### Consequences
* Supply-link must define the list of officially supported algorithms and their
  exact names.
* A signature whose algorithm name is missing or is not on the list must be rejected.

## 10. ML-DSA-65 is the first supported signature algorithm

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
ML-DSA-65 (FIPS 204) is the first officially supported signature algorithm, and is
used alone rather than paired with a second algorithm.

### Reason
Supply-link requires a quantum-resistant signature algorithm. ML-DSA-65 is a final
NIST standard, and Android and iOS have announced support for it.

### Consequences
* A public key is 1,952 bytes and a signature is 3,309 bytes. A signature does not
  fit in a QR code.
* Many older phones cannot keep an ML-DSA key in secure hardware.
* ML-DSA is newer and less proven than older algorithms, so it must be possible to
  add and retire algorithms (decisions 9 and 11).

## 11. Rules for signature algorithm names and status

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
These rules extend decision 9:

* Each public key is tied to one algorithm. A signature that names a different
  algorithm from its key is rejected.
* The algorithm name is included in the data that is signed.
* Each supported algorithm has a status. An `active` algorithm may be used to create
  and verify signatures. A `verify only` algorithm may only be used to verify them.
  An algorithm that is broken is removed from the list.

### Reason
The first two rules prevent an attacker from substituting a different algorithm. The
status allows an algorithm to be retired while old documents can still be checked.

## 12. Documents are identified by hash and incorporate others by reference

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
Each document stored in the distributed hash map is referred to by its hash. A
document incorporates other documents only by reference, never by including their
content.

### Reason
The number of signatures in a document does not depend on the length of the history
behind it, so large signatures do not compound.

### Consequences
* A stored document cannot be changed, because a changed document has a different
  hash. A correction or update is a new document.
* A document can only refer to documents that already existed when it was created.
* Checking a complete history requires fetching each document in it.

## 13. Rules for hashing and signing documents

* **Date:** 2026-12-25
* **Status:** Accepted, except that decision 16 replaces SHA-256 with SHA-384

### Decision
* SHA-256 is the first supported hash algorithm. The name of the hash algorithm is
  stored with every hash, and must be one of the officially supported algorithms.
* The exact bytes that are stored are what is signed and hashed. Nodes keep the
  original bytes and never rewrite them.
* The hash that identifies a document covers both its content and its signature.

### Reason
The same JSON can be written in many ways, with different spacing or field order.
Using the exact stored bytes avoids the need for a standard form of JSON or BSON.
Including the signature means that the hash identifies one specific signed document.

### Consequences
* A document must be verified using its original bytes, not bytes produced by
  parsing it and writing it out again.
* Signing the same content twice can produce different hashes, so software must not
  assume that different hashes mean different content.

## 14. The aws-lc-rs library implements cryptography

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
The `aws-lc-rs` crate provides ML-DSA-65. It is used only through supply-link's own
module, so that it can be replaced.

### Reason
Its ML-DSA support is part of its stable API, and it is very widely used.

### Consequences
* Building requires a C compiler. The `prebuilt-nasm` feature is enabled so that
  Windows builds do not need the NASM assembler to be installed.
* Android and iOS builds have not been confirmed yet.

## 15. New signature algorithms must not require a complete software upgrade

* **Date:** 2026-12-25
* **Status:** Accepted as a requirement; the design is not decided

### Decision
Supply-link will eventually need a way to roll out support for new signature
algorithms without requiring every node to get a complete software upgrade.

### Consequences
* Code that uses signatures must not assume a fixed set of algorithms, key sizes or
  signature sizes.
* Until this is available, adding an algorithm requires a software upgrade.

## 16. SHA-384 is the first supported algorithm for document hashes

* **Date:** 2026-12-25
* **Status:** Accepted
* **Supersedes:** The choice of SHA-256 in decision 13

### Decision
SHA-384 is the first supported hash algorithm for document hashes. The other rules in
decision 13 are unchanged. This decision does not apply to Merkle trees.

### Reason
SHA-384 is widely supported and well studied. Its collision resistance is not weaker
than the security level of ML-DSA-65, as that of SHA-256 nominally is. Hashes will be
hard to replace later because every reference between documents contains one.

### Consequences
* A document hash is 48 bytes, or 96 characters when written as hexadecimal.
* Fewer devices have hardware support for SHA-384 than for SHA-256, and it is slower
  on 32-bit devices.
* Distributed hash map software that assumes 32-byte keys may need to be adapted.

## 17. Document format

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
A document consists of these parts, in this order:

1. An envelope, which is a JSON object containing metadata.
2. A `.` character.
3. The data, which is JSON or BSON.
4. A `.` character.
5. The signature algorithm name and the signature.

The signature covers everything in the document that comes before the signature
itself, including the envelope and the algorithm name.

In format version 1.0, these envelope fields are required, and all are strings:

| Field | Value |
|---|---|
| `type` | `supply-link` |
| `version` | `1.0` |
| `timestamp` | An ISO 8601 timestamp, with at least second precision and a required timezone. Subsecond precision is allowed. |
| `signer` | The ID of the principal that signed the document |
| `key` | The hash of the public key that verifies the signature |
| `data_format` | `JSON` or `BSON` |

The algorithm name is followed by a `:` and the signature in unpadded base64url:

    <envelope>.<data>.ml-dsa-65:<signature>

Timestamps use the form `YYYY-MM-DDThh:mm:ss`, an optional `.` and digits, and then
`Z` or an offset such as `-05:00`. Other ISO 8601 forms are not accepted.

### Reason
The envelope makes a document self-descriptive, so a signature needs no separate label
to show that it was made for supply-link.

### Consequences
* The signer, key and timestamp are claims made by whoever signed the document. A valid
  signature does not prove that the key belongs to the signer or that the time is
  correct.
* The data may contain `.` characters. The envelope ends where its JSON object ends,
  and the data ends at the last `.` in the document, because neither an algorithm name
  nor base64url can contain a `.`.
* Base64url makes an ML-DSA-65 signature 4,412 characters rather than 3,309 bytes, but
  a document whose data is JSON is entirely text.

## Open Questions
These have not been decided. Each will become a numbered entry when it is.

* What happens when an organization name is already registered and someone else
  presents evidence, such as ownership of the matching DNS domain?
* Who checks evidence, how is the result recorded, and does it expire?
* What may an administrator do, and what control does an organization keep over its
  suborganizations?
* How does a node find a public key from its hash, and confirm which principal it
  belongs to?
* How are private keys stored?
* Which other account names are reserved?
* Which email address syntax is accepted, and how are IDs compared (letter case,
  international characters)?
* How is a key replacement authorized when the old key has been lost?
* How does a node find newer documents that refer to a document it already has?
* How is support for a new signature algorithm delivered to nodes without a complete
  software upgrade, and how is the new code trusted (decision 15)?

## Future Decision Gates
These decisions are deliberately postponed until the stated point is reached.

* **When Merkle trees are first used (decision 8):** choose the hash algorithm for
  Merkle trees. It may be stronger than the one used for document hashes
  (decision 16).
