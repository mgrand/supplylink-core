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

Decision 42 adds rules for names above public suffixes and for private suffixes. Decision 51
says how a new version of the list takes effect.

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

Decision 24 adds two required envelope fields, decision 48 limits the digits in a timestamp,
and decision 52 limits the length of the envelope.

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

## 18. Recovery keys and multiple administrator key pairs

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
* A recovery key is required when an organization is registered.
* An organization or suborganization has only one administrator identity, `admin`.
* An `admin` identity may have multiple active key pairs, so that multiple people can
  perform administrator actions. No other identity may have more than one active key
  pair.
* There must be a way to invalidate a key pair.

### Reason
The recovery key allows an organization to recover from the loss of its other keys,
even if it has only one person. Multiple key pairs let several people act as the
administrator without sharing a private key.

### Consequences
* The `key` field of a document (decision 17) shows which administrator key pair signed
  it, although the `signer` is the same for all of them.
* A node must be able to find out which of a principal's key pairs are active, and which
  have been invalidated.

## 19. Control and status of key pairs

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
* Any active administrator key pair may add or invalidate administrator key pairs, and
  may manage the key pairs of the organization's other identities.
* The recovery key overrides administrator key pairs. It may invalidate all of them and
  add a new one, and they cannot prevent this.
* Only the recovery key may replace the recovery key.
* Decision 38 limits what a recovery key may sign. Decision 45 limits how an administrator
  may retire the last administrator key pair.
* Every key pair has one of these statuses:

| Status | Documents signed while it was active | New documents |
|---|---|---|
| Active | Valid | Valid |
| Retired, such as when a phone is replaced or a person leaves | Valid | Rejected |
| Compromised, meaning stolen or copied | Valid only if shown to predate the compromise | Rejected |

### Reason
If administrator key pairs could not be overridden, a thief with one of them could lock
the owner out of the organization permanently.

### Consequences
* Because signers choose their own timestamps, evidence from someone other than the
  signer is needed to show when a document was signed. Notaries provide it (decision 20).

## 20. Notaries provide evidence of registration and time

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
* A notary is a role, not a kind of node. The core library contains the notary logic, so
  that a notary can run in a test, a command-line program or a server node.
* A notary checks a document and issues a receipt, which is a signed document that
  contains the hash of the original and the time that the notary received it.
* An organization's registration is signed with its recovery key and lists its first
  administrator key pair. The registration is pending until a notary issues a receipt
  for it.
* Later changes to an organization's key pairs also need a receipt. Other documents need
  one only when proof of time matters.
* Notaries are identities that end with `@notary` or `.notary`, such as `first@notary`
  or `first@east.notary`.
* `admin@notary` is used only to sign the registrations of other notaries.
* The administrator of a suborganization of `notary`, such as `admin@east.notary`, may
  also register notaries, within its own suborganization.
* There will be a single notary at first, and no suborganizations of `notary`.

### Reason
An organization's signature shows who made a registration, but not that the name was
free or when the registration was made. Making the notary a role allows the core library
to be developed and used before there are server nodes, without changing the format of
documents or receipts later.

Suborganizations of `notary` may be needed in the future to comply with different laws
in different jurisdictions.

### Consequences
* The organization name `notary` is reserved and cannot be registered by others.
* A receipt is accepted only if its signer's registration can be traced to
  `admin@notary`, either directly or through the administrators of suborganizations of
  `notary`. An ID that ends in `notary` is not enough by itself.
* The code that checks receipts must support suborganizations from the start, so that
  adding the first one does not require a software upgrade.
* A receipt does not mean that an organization is legitimate. That is the purpose of
  evidence (decision 6).
* A notary can refuse a registration, favor someone or lie about the time, but it cannot
  create or change an organization's registration.

## 21. A registration authority abstraction decides where trust starts

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
* The core library has a registration authority abstraction, which decides whether the
  registration of the `notary` organization is trusted. All code that needs this answer
  gets it through the abstraction.
* The first implementation uses a built-in starting point: the hash of the `notary`
  organization's registration document is part of the core library. Only this
  registration, and the registration of the first notary that directly follows it, are
  accepted without a receipt.

### Reason
No notary exists before the `notary` organization, so its own registration cannot have
a receipt. The abstraction allows a more flexible mechanism to be built in the future.

### Consequences
* Tests can use an implementation that trusts a temporary `notary` organization.
* Lost or compromised `admin@notary` key pairs can be replaced using the recovery key
  of the `notary` organization, without a software upgrade.
* While the starting point is built in, losing control of that recovery key requires a
  software upgrade, so the recovery key must be protected especially well.

## 22. Suborganizations require parent approval

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
The registration of a suborganization must be approved by its parent organization, in a
document signed by the parent's administrator. The parent may withdraw its approval.

### Reason
Without required approval, a stranger could register `sales.janesbakery` and appear to
be part of `janesbakery`.

### Consequences
* A suborganization's registration is not valid without its parent's approval.
* `admin@notary` can shut down a suborganization of `notary` by withdrawing approval.

Decision 47 adds that a parent can restore a suborganization, and decision 49 that a new
approval replaces an earlier one. Decision 64 limits suborganizations in the first release.

## 23. The history chain decides between conflicting records

* **Date:** 2026-12-25
* **Status:** Accepted. Decision 59 will replace it once that is implemented

### Decision
* All of an organization's records form one history. Each record after the first refers
  to the organization's previous record by hash. As an exception, a record that is signed
  with the recovery key may refer to any earlier record in the organization's history.
* Notary receipts are linked: each refers to the notary function's previous receipt.
  The linked receipts are the history chain.
* When records conflict, the first valid one to land in the history chain takes effect,
  and the later ones have no effect. This applies to organization names and to changes
  that refer to the same previous record.

### Reason
A single notary can easily enforce first come, first served. Later, the notary function
is expected to be a cluster of servers, for capacity and availability, and having the
notaries themselves resolve races deterministically will not be practical.

### Consequences
* A receipt does not guarantee that a record took effect. That is known from its place
  in the history chain.
* A change that lost a race must be made again, referring to the newer record.
* Because of the exception, a thief who has an administrator key cannot prevent recovery
  by constantly making changes.
* No record can take effect twice. Otherwise, anyone could send an old recovery record
  again.

## 24. Record types are defined by schemas, not by code

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
* The envelope (decision 17) has two more required fields. `record_type` is the name of
  the document's record type. `schema` is the hash of the document that contains the
  schema for its data.
* A record type name has at most 64 characters, which are lowercase letters, digits and
  `_`, and starts with a letter.
* A schema is a document whose own record type is `json_schema` or `bson_schema`,
  matching the `data_format` of the documents that use it.
* A schema contains its name, which must equal the `record_type` of the documents that
  use it.
* For now, a schema cannot refer to another schema.

Decision 50 describes how nodes check schemas.

### Consequences
* Anyone can add a record type by publishing a schema, without changing the core library.
* A schema gives the form of a record, but not its meaning. Code that acts on a record
  type must still know what it means, and must accept only schemas it trusts for it.
* Schemas may be written by strangers, so they are limited in size, may use only certain
  keywords, and never cause network or file access.

## 25. Trusted schemas are built in and identified by hash

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
* The schema for schemas is the only document whose `schema` value is `root`. Its hash is
  part of the code, and any other document with that value is invalid.
* The core library includes the schema documents that it depends on and trusts them by
  hash. Each trusted hash is stored with the `schema` value that its document must have
  and the name of the record type it describes, so that it cannot be reused for a
  different purpose. Decision 50 simplifies this.
* The organization name `supply-link` is reserved. Built-in schemas are signed by
  `schemas@supply-link`.
* During development, they are signed with throwaway keys. They will be signed again
  with the real key before the first release.

### Reason
A document cannot contain its own hash, so the schema for schemas cannot refer to
itself. Checking signatures needs registration records, which themselves need schemas, so
the first schemas must be trusted without checking their signatures.

### Consequences
* The registration authority (decision 21) also decides whether a registration of
  `supply-link` is trusted.

## 26. Schema versions

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
* Every schema has a `version` number, which documents intent. Old documents continue to
  use the schema they refer to when there is a newer version.
* A new version refers to the previous version by hash. It must have the same name and a
  higher version number, and must be signed by the same identity.
* Software that finds a newer version of a built-in schema reports that the version is
  not supported, rather than that the document is invalid.

### Reason
Requiring the same identity prevents a stranger from publishing a false new version of
someone else's schema.

Decision 55 says that a new version may be for the other data format.

## 27. Key labels are public

* **Date:** 2026-12-25
* **Status:** Accepted

### Decision
A public key in a registration record may have a label, such as `Front office`. Labels are
public for now.

### Reason
Larger organizations need labels to manage their key pairs, and keeping them on a single
device is not practical.

### Consequences
* Making people aware that labels are public is a responsibility of the consumers of the
  core library. See `consumer-guidance.md`.

## 28. Schemas must be validated before they are used

* **Date:** 2026-12-25
* **Status:** Replaced by decision 50
* **Changes:** What the `schema` field contains in decisions 24 and 25

### Decision
* Just as registrations must be confirmed by a notary, schemas must be checked by a schema
  validator. This is a role, like that of a notary.
* A schema validator checks a schema document. If it is valid and safe to use, the schema
  validator produces a `validated_schema` document, signed by `schemas@supply-link`, that
  contains the hash of the schema document and the schema's name and version.
* The `schema` field of a document contains the hash of a `validated_schema` document, not
  of a schema document.
* There are two exceptions. Documents whose record type is `json_schema` or
  `validated_schema` refer directly to schema documents that are built into the library
  and trusted by hash.
* A schema validator rejects schemas that could make checking data take an unreasonable
  amount of time or memory. It checks that a new version of a schema follows the rules in
  decision 26. Decisions 40 and 44 add further checks.
* Decision 43 adds that the approval must have a receipt and can be repeated.

### Reason
Schemas from strangers can cause harm in many ways, so forbidding particular features is
the wrong approach. Checking each schema once, before it is used, allows useful features
such as recursive definitions.

The exceptions are necessary because no document can contain its own hash, even
indirectly. The schema for `validated_schema` documents would otherwise need a
`validated_schema` document that refers to itself, and that schema is itself a
`json_schema` document. Nothing in the mechanism depends on `bson_schema`, so it is not an
exception.

### Consequences
* To use a schema, a node must have both the `validated_schema` document and the schema
  document.
* Nodes rely on schema validators, and do not repeat all of their checks.
* Nobody but a schema validator can make a new version of a built-in schema available, and
  it accepts one only from `schemas@supply-link`.

## 29. Schema validators have separate key pairs

* **Date:** 2026-12-26
* **Status:** Replaced by decision 50
* **Changes:** The rule in decision 18 that only `admin` may have several active key pairs

### Decision
`schemas@supply-link` may have multiple active key pairs.

### Reason
Several schema validators can then share the identity without sharing a private key.

### Consequences
* The `key` field of a `validated_schema` document shows which key pair signed it.
* The administrator of `supply-link` can invalidate one validator's key pair without
  affecting the others.

## 30. Physical goods are checked by whoever has possession of them

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
When a transaction transfers or transports tangible goods, each participant in the supply
chain checks that it matches reality while it has physical possession of the goods.

### Reason
This is how supply chains for tangible goods have always worked.

### Consequences
* The core library shows who signed which statements about goods. It does not show that
  the goods match them. For example, it cannot detect that a genuine label was copied onto
  other goods.

## 31. Only document format version 1.0 is supported

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
* A document whose envelope has any `version` other than `"1.0"` is rejected as having an
  unsupported version. This is checked before the fields that are specific to version 1.0.
* Nothing is assumed about which versions will exist in the future or what they will be
  called. If another version is supported later, its envelope will be processed by logic
  that is specific to that version.

### Reason
A document that is valid in another version should not be reported as damaged.

## 32. Key stores and signers are supplied to the library

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
* The core library finds the keys it signs with by using a `KeyStore` trait, which its
  consumers implement. A key store finds a key by the hash of its public key, and creates
  new keys.
* A key store does not give private keys to the library. It gives an implementation of a
  `Signer` trait, which can only provide its public key and sign.
* To sign on behalf of a principal, the library uses a key that is registered to it,
  active and in the key store.
* The library checks every new signature on a document before returning the document.
* The library can convert its own software keys to and from the PKCS#8 format. The result
  is not encrypted. Protecting it is the responsibility of the key store.
* The library includes a key store that keeps keys only in memory, for tests and
  development.

### Reason
Secure hardware can sign with a private key but does not reveal it, so a trait that
returned private keys could not support it. How keys are best stored differs between
phones, personal computers and servers.

### Consequences
* Notaries use a new key as soon as its registration takes effect,
  if the key is in their key store.
* The library never finds a recovery key by itself, because recovery keys are meant to be
  kept offline.

## 33. The hash of a public key covers its algorithm name

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
The hash that refers to a public key is calculated over the name of the key's algorithm, a
`:` and the raw bytes of the key, as in `ml-dsa-65:<key bytes>`.

### Reason
Two future algorithms could have keys of the same length. The hash then still identifies a
key for one algorithm, without relying on other checks.

## 34. JSON data and envelopes are objects without repeated field names

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
* JSON data in a document must be a JSON object. Other JSON values, such as `42` or
  `[1, 2]`, are rejected.
* No object in the data, at any depth, may contain the same field name twice.
* The same applies to the envelope of a document in format version 1.0, including fields
  that the core library does not know. Such fields are otherwise accepted.

### Reason
BSON data is always a set of named fields, so both formats now follow the same rule. Named
fields explain themselves and allow a record type to gain fields later.

Programs disagree about which value counts when a field name is repeated, so two people
could read different values from the same signed document.

### Consequences
* A list must be given a name, as in `{"items": [1, 2]}`.

Decision 53 limits the numbers in JSON data.

## 35. BSON data must be completely well formed

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
* All of the BSON data in a document is checked when the document is signed or read. The
  document is rejected if any value is malformed, at any depth.
* As with JSON (decision 34), no object may contain the same field name twice.
* BSON stores the position of each array item as its name. These positions must be
  correct.
* Objects and arrays may be nested at most 128 levels deep.
* The `bson` crate reads BSON values. It is used only through supply-link's own module,
  so that it can be replaced.

### Reason
Damaged or ambiguous data should be found before it is signed, not when another program
tries to read it.

### Consequences
* This does not check BSON data against its schema. Decision 58 does.

Decision 54 lists the types that are not supported.

## 36. Letters in IDs must be lowercase ASCII for now

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
* All letters in an ID must be lowercase ASCII, which means `a` to `z`. An ID with any
  other letter is rejected, not converted.
* This is expected to be relaxed in the future, in ways that are not known yet.
* An account name (the part before the `@`) has at most 63 characters. It is one or more
  parts separated by `.`. Each part has letters, digits, `_` and `-`, and starts and ends
  with a letter or digit.
* An organization name (the part after the `@`) has at most 253 characters. It is one or
  more parts separated by `.`. Each part has at most 63 letters, digits and `-`, starts and
  ends with a letter or digit, and does not start with `xn--`, which stands for non-ASCII
  characters in DNS names.

### Reason
It is easier to allow more later than to allow less. With only one form of each letter,
IDs can be compared exactly, and two IDs cannot differ only in letter case or in the way
that an accented letter is stored.

### Consequences
* Consumers must not assume that IDs will always have this form. See
  `consumer-guidance.md`.

## 37. The history chain decides what came first when times are equal

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
* Consecutive receipts may have the same time. Their order in the history chain then
  decides whether a document was received before its signer's key was retired, or before
  the approval of its signer's organization was withdrawn.
* The start of a compromise is a time, not a place in the chain. A document that was
  received at exactly that time is not accepted.

### Reason
Clocks may be coarse, and requiring every receipt to have a later time would force
notaries to delay or to invent times.

## 38. What a recovery key may sign

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
A recovery key may sign only these records:

* `organization_registration`, for its own organization
* `key_change`
* `recovery_key_change`
* `suborganization_withdrawal`

It may not sign `account_registration` or `suborganization_approval`.

### Reason
A recovery key is for emergencies and should be kept offline. Allowing it for routine work
would encourage people to keep it at hand. The exception to the order of an organization's
records (decision 23) should also apply to as few records as possible.

### Consequences
* An owner who has only the recovery key first uses it to add an administrator key, and
  then uses that key for everything else.

## 39. Invalidating a key cannot protect documents that it signed

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
* When the recovery key declares all of an identity's key pairs compromised, this applies
  to every earlier key pair, including those that are already retired or compromised.
* If the same record gives a start of the compromise for one key pair, that start is used
  for it.
* A retired key pair can later be marked compromised, and the start of a compromise can be
  made earlier. Neither can be reversed, and the start cannot be made later.

### Reason
Documents that were received before a key was invalidated stay valid. A thief could
therefore sign false documents, and then protect them by retiring the stolen key or by
declaring that it was compromised only recently.

### Consequences
* Declaring all key pairs compromised also casts doubt on documents that were signed
  honestly with key pairs that were retired long ago. See `consumer-guidance.md`.

## 40. Limits on patterns in schemas

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
These limits apply to the regular expressions (`pattern`) in schemas for both JSON and
BSON.

* A schema may have at most 100 patterns. A pattern in a definition counts once, however
  many times `$ref` refers to it.
* A pattern may have a size of at most 128 KB. The size is an estimate of the memory that
  the pattern needs. It is calculated from the text of the pattern by fixed rules, in
  `src/pattern_size.rs`, and not measured, so that nodes with different versions of the
  pattern engine agree.
* At most 10 of the patterns may be larger than 16 KB.
* Look-ahead, look-behind, back-references and flags such as `(?i)` are not supported.

Decision 57 limits the use of groups of Unicode characters.

### Reason
A short pattern can need a lot of memory, and every node that uses a schema must load its
patterns. With these limits, a schema's patterns needed about 8 MB in a test.

Most patterns, such as those for product codes and dates, need 16 KB or less. Patterns that
accept letters from any language, such as those for names, often need 128 KB.

## 41. A key can be registered only once in an organization

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
Within an organization, a key can be registered only once and for one purpose: as a
recovery key, or as a key of one identity. It can never be registered again, even after it
is replaced or invalidated.

### Reason
A key is often replaced because it was lost or stolen. Registering it again would give
control back to whoever has the old copy.

### Consequences
* The library does not check whether different organizations have registered the same key.
  Every document names its signer as well as its key, so this does not affect signatures.

## 42. Names above public suffixes are blocked, and private suffixes are ignored

* **Date:** 2026-12-26
* **Status:** Accepted
* **Adds to:** Decision 7

### Decision
* A name cannot be registered if any public suffix is under it. For example, the Public
  Suffix List has the rule `*.ck` but none for `ck` itself, and `ck` cannot be registered.
* The section of the Public Suffix List for private domains is ignored. `github.io` can
  therefore be registered, and `jane.github.io` is one of its suborganizations.

### Reason
Otherwise, a stranger could register the suffix of a whole country. The private section
describes how companies divide up their own domains. Using it would keep a company from
controlling the names under its own domain.

### Consequences
* Some companies sell names under their own domains, such as `uk.com`. A business that has
  such a name needs that company's approval to register it, or can register a single word.

Decision 64 uses the private section to decide which suborganizations the first release supports.

## 43. Approvals of schemas need receipts and can be repeated

* **Date:** 2026-12-26
* **Status:** Replaced by decision 50
* **Adds to:** Decision 28

### Decision
* A `validated_schema` document is accepted only if there is a notary's receipt for it in
  the history chain. The schemas that are built into the library do not need one.
* Each time that a document is checked, its schema must have an approval that is still
  valid. An approval stays valid if its key is retired, and becomes invalid if the key is
  found to have been compromised before the approval was received.
* If an approval becomes invalid, a schema validator can approve the same schema document
  again. Documents that refer to the first approval are then valid again.

### Reason
Without a receipt, nothing shows whether a schema was approved before its validator's key
was invalidated. Nodes that had already loaded the schema would disagree with new ones.

If an approval could not be repeated, the theft of one validator's key could permanently
invalidate the documents of honest businesses.

### Consequences
* Publishing a schema includes getting a receipt for its approval.
* A node that is given a schema whose first approval is invalid must load a valid approval
  before the invalid one.

## 44. Every definition in a schema, its name and every pair of limits are checked

* **Date:** 2026-12-26
* **Status:** Accepted

### Decision
These rules apply to schemas for both JSON and BSON.

* The safety rules apply to every definition in `$defs`, whether or not anything uses it.
* A schema is rejected if a minimum is larger than the maximum beside it, for the length of
  text, the length of an array or the value of a number.
* The name of a definition follows the same rule as the name of a record type (decision 24):
  at most 64 lowercase letters, digits and `_`, starting with a letter.

### Reason
A published schema cannot be changed, so mistakes should be found before it is published.
Once schemas can include other schemas, a definition that nothing uses now may be used.

### Consequences
* Only limits in the same part of a schema are compared. A schema that nothing can conform
  to is still accepted if the conflict is between different parts.

## 45. An administrator cannot retire the last administrator key pair

* **Date:** 2026-12-26
* **Status:** Accepted
* **Adds to:** Decision 19

### Decision
* A key change that is signed by an administrator is rejected if it retires an `admin` key
  pair and leaves no active one.
* An administrator may still leave no active `admin` key pair by declaring every remaining
  one compromised.
* The recovery key may do both.
* This does not apply to other identities. Retiring the only key pair of an identity is the
  normal way to close it.

### Reason
Retiring the old key before adding the new one is an easy mistake. It would lock the
organization out until its recovery key, which should be kept offline, is used.

If a key is stolen and the recovery key is not at hand, stopping the thief at once is worth
being locked out for a while.

## 46. Records signed with a compromised key stay in effect but are reported

* **Date:** 2026-12-26
* **Status:** Accepted
* **Adds to:** Decision 19

### Decision
* A registration record that took effect stays in effect if the key that signed it is later
  declared compromised.
* If the record was received after the compromise began, checking its signer reports that
  the key was compromised.
* The core library can list these records for an organization, so that its owner can review
  them.

### Reason
Honest records may depend on earlier ones, and other nodes may have relied on them, so
undoing them automatically could cause more harm than the thief did. The owner can reverse
what a thief did with new records, but must be able to find it.

### Consequences
* An account that a thief registered works until its key is invalidated. See
  `consumer-guidance.md`.
* Recovery keys can be replaced but not declared compromised, so records that were signed
  with a stolen recovery key are not listed.

## 47. A parent can restore a suborganization after withdrawing its approval

* **Date:** 2026-12-26
* **Status:** Accepted
* **Adds to:** Decision 22

### Decision
* An approval for a suborganization that is registered and approved is rejected.
* If the approval of a registered suborganization was withdrawn, a new approval restores the
  suborganization with its existing keys and history. The approval must name the
  suborganization's current recovery key.
* Documents that the suborganization signed while its approval was withdrawn become valid
  when it is restored.

### Reason
Without this, a single mistake, or a thief with a key of the parent's administrator, could
shut down a suborganization permanently. Naming the recovery key confirms exactly who is
being restored.

Keeping the documents from that period invalid would mean that honest work has to be signed
again.

### Consequences
* A parent that does not trust what a suborganization signed in that period should not
  restore it.

## 48. Timestamps have at most 9 digits after the decimal point

* **Date:** 2026-12-26
* **Status:** Accepted
* **Adds to:** Decision 17

### Decision
A timestamp with more than 9 digits after the decimal point is rejected, wherever it is
used.

### Reason
Without a limit, a timestamp could be enormous. Times are compared in nanoseconds, which
have 9 digits, so timestamps that differ only in later digits would be treated as equal.

## 49. A new approval of a suborganization replaces the earlier one

* **Date:** 2026-12-26
* **Status:** Accepted
* **Adds to:** Decision 22

### Decision
Only the latest approval for a suborganization can be used. If a parent approves the same
name again before it is registered, the earlier approval has no further effect.

### Reason
An approval names the recovery key of whoever may register. If a parent names the wrong key
and corrects it with a new approval, whoever has the wrong key must not be able to register
first. Requiring a separate withdrawal would leave the wrong key usable in the meantime.

## 50. Every node checks schemas itself

* **Date:** 2026-12-26
* **Status:** Accepted
* **Replaces:** Decisions 28, 29 and 43

### Decision
* There are no schema validators and no `validated_schema` documents. The `schema` field of
  a document is the hash of the document that contains its schema.
* Anyone who has registered can publish a schema.
* Before a node uses a schema, it checks that the schema is safe (decisions 40 and 44), that
  its author's signature is genuine, and that a new version follows the rules in decision 26.
* A schema stays usable if its author's key is later retired or compromised.
* Every built-in schema except the schema for schemas refers to the schema for schemas. The
  built-in schemas are still trusted by hash (decision 25).
* `schemas@supply-link` may have only one active key pair, like other identities. It signs
  only the built-in schemas and new versions of them.

### Reason
Checking a schema takes milliseconds, so nodes do not need someone else to do it. Relying
on validators made `supply-link` a gatekeeper, and the theft of one validator's key could
have made harmful schemas acceptable or valid documents invalid.

The hash in the `schema` field already fixes exactly which schema a document uses, so the
later status of its author's key does not matter.

### Consequences
* All nodes must reach the same result for every schema. The rules therefore belong to the
  version of the schema for schemas that a schema refers to. Once it has been released, new
  rules need a new version, and schemas that refer to an old version keep its rules.
* A check must not depend on the version of a library, such as the pattern engine.
* To use a new version of a schema, a node must also have the previous versions.
* Nobody can refuse or revoke a schema that follows the rules.
* A thief can publish a new version of a schema in its author's name. Checking the signer of
  the schema document shows whether its key was good. See `consumer-guidance.md`.

## 51. A new Public Suffix List takes effect at a point in the history chain

* **Date:** 2026-12-26
* **Status:** Accepted, but not implemented. Decision 59 means that it needs a new rule
* **Adds to:** Decisions 7 and 8

### Decision
* The history chain will record when each version of the Public Suffix List takes effect.
  Every node uses the version that was in effect when a record landed in the chain.
* An organization that was registered before its name became a public suffix keeps its name.
  It is still the parent of the names under it, so they need its approval.
* Until this is implemented, the embedded list must not change after the first release.

### Reason
A node that joins later applies all the records from the beginning. If it used a newer list
than the other nodes, it could reject a registration that they accepted, and let a stranger
register a name under it.

### Consequences
* Until this is implemented, new top-level domains are not recognized as public suffixes.
* A test fails if the embedded list changes.

## 52. An envelope has at most 16 KB

* **Date:** 2026-12-26
* **Status:** Accepted
* **Adds to:** Decision 17

### Decision
A document whose envelope has more than 16,384 bytes is rejected. This is checked before
anything else, including the format version.

### Reason
The envelope is read before the signature is checked, so anyone could keep a node busy with
enormous envelopes. An ordinary envelope has less than 1 KB, so this leaves room for more
fields.

## 53. Numbers in JSON have at most 15 digits

* **Date:** 2026-12-26
* **Status:** Accepted
* **Adds to:** Decision 34

### Decision
These rules apply to every number in the JSON data and the envelope of a document,
including schemas.

* A number may have at most 15 digits. Zeros at the start and the exponent do not count, but
  zeros at the end do.
* Apart from zero, a number must be in the normal range of a 64-bit floating-point number,
  which is about 2.3e-308 to 1.7e308, ignoring its sign.
* An exponent may have at most 3 digits, and a whole number at most 40 characters. Only
  numbers with extra zeros, and zeros with an enormous exponent, exceed these limits.
* A field name may not start with `$serde_json::private::`, which a package that the library
  uses reserves for itself.

| Number | Accepted |
|---|---|
| `999999999999999` (15 digits) | Yes |
| `1000000000000000` (16 digits) | No, but `1e15` is |
| `0.000123456789012345` | Yes, because the zeros at the start do not count |
| `0.30000000000000001` (17 digits) | No |
| `0e99999` | No, but `0` is |
| `"12345678901234567890"` | Yes, because it is text |

### Reason
Most programs read a JSON number as a 64-bit floating-point number, which can tell apart all
numbers of up to 15 digits, but not all longer ones. Others read numbers exactly. Without a
limit, nodes could disagree about whether a document conforms to its schema.

This can happen between two programs that contain the same version of the core library.
Another package in the program can enable features of the shared JSON packages that change how
they read numbers.

### Consequences
* Longer numbers, such as serial numbers of 20 digits, must be written as text.
* BSON data is not affected, because it states the type of every number.
* Support for `multipleOf` in schemas would need its own rules. Even with this limit, its
  results depend on the features that are enabled.
* CI also runs the tests with those features enabled.

## 54. Seven BSON types are not supported

* **Date:** 2026-12-26
* **Status:** Accepted
* **Adds to:** Decision 35

### Decision
A document is rejected if its BSON data contains a value of one of these types, at any depth:

| Types | Why they are not supported |
|---|---|
| Undefined, DBPointer, Symbol | The BSON standard deprecates them |
| JavaScript, JavaScript with scope | They are program code, which a careless program might run |
| MinKey, MaxKey | They are only meant for use inside a database |

### Reason
Supply chain data does not need these types, and schemas cannot describe them. Accepting a
type later is easy, but rejecting it later could make existing documents invalid.

## 55. A new version of a schema can change the data format

* **Date:** 2026-12-27
* **Status:** Accepted
* **Adds to:** Decision 26

### Decision
A new version of a schema for JSON data may be a schema for BSON data, and the reverse.

### Reason
A company may have a good reason to change, such as the exact decimal numbers of BSON.
Otherwise it would need a new record type name, and the link between the versions would be
lost.

Existing documents are not affected, because each refers to one version of its schema.

### Consequences
* Documents of the same record type can have different data formats.

## 56. The library states the oldest Rust version that can build it

* **Date:** 2026-12-27
* **Status:** Accepted

### Decision
* The oldest supported version of Rust is 1.89. `Cargo.toml` states it, and CI builds the
  library with exactly that version.
* It may be raised when there is a good reason. The release notes must mention this.
* CI also builds the library for iPhones and for 64-bit Android phones.

### Reason
People with an older version get a clear message instead of confusing errors. The library is
meant for phone apps, and `aws-lc-rs` contains C code, which often makes building for phones
difficult, so problems should be found early.

### Consequences
* The `uuid` package, which `bson` uses, determines the version. An update of a package can
  make a newer version necessary.
* CI does not run the tests on phones; see the to-do list.

## 57. Patterns can use only Unicode's general categories

* **Date:** 2026-12-27
* **Status:** Accepted
* **Adds to:** Decisions 40 and 50

### Decision
A pattern in a schema can refer to a group of Unicode characters only by the short name of a
general category: `L` (letters), `M` (marks), `N` (numbers), `P` (punctuation), `S` (symbols),
`Z` (separators) and their subcategories, such as `Lu` in `\p{Lu}`. All other groups are
rejected, including those for one alphabet, such as `\p{Greek}`.

### Reason
New versions of Unicode add new groups, such as new alphabets. A node with an older version
would reject a schema that a newer node accepts. The names of the general categories do not
change.

### Consequences
* Schemas can use a range, such as `[α-ω]`, for the letters of one alphabet. A fixed list of
  alphabets could be supported later.
* **Known limit:** new versions of Unicode add characters to the categories. A node with an
  older version can reject data with a new letter that a newer node accepts. This also affects
  `\b`, which depends on what counts as a letter. It is rare, because it needs characters that
  were added very recently.
* A test fails when the pattern engine has a different version of Unicode. The library now
  has version 16. An app can still have a newer pattern engine, because another package in it
  may require one.

## 58. Rules for checking BSON data against schemas

* **Date:** 2026-12-27
* **Status:** Accepted
* **Adds to:** Decisions 24, 50, 53 and 54

### Decision
JSON Schema describes only the types of JSON, so these rules apply to schemas for BSON data.
Everything else works as it does for JSON.

1. **Types match exactly.** `long` does not accept an `int`. A schema can list both.
2. **Numbers are compared by value, whatever their type.** An `int` of 5 and a `decimal` of
   5.00 are equal.
   * Values of the types `int`, `long` and `decimal` are never rounded.
   * For a `double`, the number in the schema is rounded to a `double` too. A `double` of 0.1
     therefore conforms to a maximum of 0.1.
   * NaN does not conform to any `minimum`, `maximum`, `const` or `enum`. Infinity is beyond
     every limit.
   * A `decimal` with more digits than the format allows is zero, as its standard says.
3. **`const` and `enum` contain plain JSON values.** Field names that start with `$` are not
   allowed in these values.
4. **The order of items in an array matters, but the order of fields does not.**
5. **`minLength`, `maxLength` and `pattern` apply only to the type `string`.** Lengths count
   Unicode characters.
6. **A rule that can never apply makes a schema invalid.** This is so if `bsonType`, in the same
   subschema, allows no type that a keyword applies to, such as `minimum` with `date`. It is
   also so if it does not allow the type of a value in `const` or `enum`.
7. **A failed check gives the same kind of error as for JSON,** with the place and the reason.

### Reason
* Exact comparison is the reason to use the types `long` and `decimal`.
* MongoDB can write values such as dates in JSON, as in `{"$date": ...}`. Reserving `$` lets us
  support that later without changing the meaning of an existing schema.
* The author of a rule that has no effect probably believes that it works.

### Consequences
* The library reads BSON data directly. Converting it to JSON would lose the types and the exact
  values of numbers. A test compares the results with those for JSON.
* The checker does not use recursion, so deeply nested data cannot overflow the small stacks that
  threads on phones can have.
* A document either conforms to its schema or is rejected. There is no longer a result that
  says it was not checked.
* Schemas cannot require a particular date, or limit dates or the size of binary data. A limit
  cannot have more than 15 digits (decision 53). A new version of `bson_schema` could add these.
* Rule 6 does not apply to schemas for JSON.

## 59. Documents are stored by hash and found through an index

* **Date:** 2026-12-27
* **Status:** Accepted as a direction, but not implemented
* **Will replace:** Decision 23

### Decision
* Documents are stored in a map with their hash as the key. Not every document has to be in it.
* An index leads from a key, such as the name of an organization, to its newest signed entry.
  Each entry refers to the one that it replaces.
* There is no longer one history chain for everything. Each key has its own history, which is a
  tree of documents.
* Each kind of key has its own rule about who may replace an entry. For goods, the rule depends
  on custody and ownership.
* Every entry is kept. If two entries compete, each node chooses the same winner from their signed
  contents. The library does not claim that a result is final. A notary can confirm one.
* How a node stores entries is separate from how nodes exchange them. We write the sync protocol
  ourselves, but no clustering. The first store uses `redb`.
* Phones and most businesses store only what is of interest to them. The public servers together
  hold the complete index, divided into partitions.

[`storage-architecture.md`](storage-architecture.md) describes the design, its effects on other
decisions and the open issues.

### Reason
Every node must read the whole chain today, which is too much for a phone. With separate
histories, a node reads only what it needs. The index also gives goods a history that does not
depend on notaries.

We first planned to use CouchDB for the index. It does not run on phones, which was the main reason
to choose it, and it could not check our rules. Because entries never change, our own sync is simple
enough to write and test.

## 60. Several machines can work as one notary

* **Date:** 2026-12-30
* **Status:** Accepted as a direction, but not implemented
* **Will change:** Decisions 18 and 20

### Decision
* Several machines can share the identity of a notary, but each has its own key. A notary with only
  one machine is also allowed.
* An entry in a notary's history covers a batch of receipts.
* A batch is valid only if more than two thirds of the notary's machines approve it. The notary
  publishes the number of its machines and of the approvals that it needs.
* We will try FoundationDB for agreeing on the order. We do not write a consensus algorithm.
* Notaries record each other's batches. A few others are enough for each notary.
* Checking receipts is always free, and payment never delays the invalidation of a stolen key.

[`storage-architecture.md`](storage-architecture.md) describes the design.

### Reason
A notary must be available and fast enough, but its history must never split. FoundationDB protects
against machines that fail. The approvals protect against compromised machines that work together,
as long as they are fewer than a third.

## 61. How goods are identified, grouped and changed

* **Date:** 2027-01-01
* **Status:** Accepted as a direction, but not implemented

### Decision
* Goods are found by the identifiers that they already have, together with the context that makes
  them unique, such as the manufacturer, model and serial number. Supply-link can assign a UUID, but
  this is only one possibility.
* Inside supply-link, an item, portion or logistic unit is identified by the hash of the document
  that created it.
* The library does not enforce where an identifier comes from. It records who made each document
  that mentions it, and shows all of them.
* A physical collection of goods is called a *logistic unit*, a term of GS1. Logistic units can be
  nested. Ownership can be transferred at any level. Custody can be transferred only for a logistic
  unit or item that is not inside another logistic unit.
* A custodian may pack, unpack, and report loss, damage or theft without the owner. Splitting, using
  up goods and replacing parts need the owner's permission, which can be given in advance.
* The library accepts the reason that is given for a loss. Others decide whether they trust it.
* Except for its identity, no business has to share any information.
* Stock levels can be given exactly, or as more than a number. "In stock" means more than 0.

[`storage-architecture.md`](storage-architecture.md) and [`use-cases.md`](use-cases.md) have the
details.

### Reason
Most businesses will not put a new identifier on their goods, so an internal one cannot be used for
tracking. The library cannot check the real world. Whoever has an object can compare it with its
documents, so trust comes from physical possession.

## 62. Leaving supply-link is permanent

* **Date:** 2027-01-01
* **Status:** Accepted as a direction, but not implemented

### Decision
* An organization can leave supply-link with a separation record that its recovery key signs. The
  record marks the registration, and retires all keys of the organization, including the recovery
  key.
* The organization cannot come back with the same identity.
* Unfinished business does not prevent an organization from leaving. The library provides a way to
  list it, which does not have to be fast.
* A parent organization can leave only after each of its suborganizations has left, or the parent
  has withdrawn its approval.

### Reason
Supply-link tracks information on behalf of businesses. What a business leaves unfinished is its own
concern. The keys are retired and not declared compromised, so that its old signatures stay valid.

**Known limit:** a thief who has the recovery key can separate the organization for good. This is
accepted, because the fewest people have access to this key.

## 63. Terms for names and identifiers

* **Date:** 2027-01-01
* **Status:** Accepted

### Decision

| Term | Meaning | Must be unique |
|---|---|---|
| **Business name** | What people call a business outside of supply-link | No |
| **Display name** | The name that supply-link shows to users | No |
| **ID**, or **supply-link ID** | Identifies a business inside supply-link, such as `janesbakery` | Yes |
| **Account ID** | Identifies one account of a business, such as `orders@janesbakery`. It contains the ID of the business | Yes |

### Reason
Several businesses can have the same name. Nodes use IDs to find keys, so each ID must belong to
only one business.

### Consequences
* Earlier decisions call the ID of a business its *organization name*, and use *ID* for what is now
  called an account ID. Their meaning does not change.

## 64. The first release supports suborganizations only for two purposes

* **Date:** 2027-01-01
* **Status:** Accepted
* **Limits for the first release:** Decisions 5 and 22

### Decision
The first release supports these suborganizations, and no others:

| Purpose | Example | Parent that approves it |
|---|---|---|
| Notaries | `east.notary` | `notary` |
| IDs under a domain whose owner sells or gives away names, as listed in the private section of the Public Suffix List | `janesbakery.uk.com` | `uk.com` |

Others, such as `east.janesbakery`, are not supported yet.

### Reason
Decision 20 uses suborganizations for notaries, and decision 42 for names such as
`janesbakery.uk.com`. Other uses can wait.

### Consequences
* The library rejects approvals and registrations of other suborganizations, and says why.
* The library now reads the private section of the list, which decision 42 ignored. It uses it only
  to recognize suborganizations that are allowed. `uk.com` is still not a public suffix.
* The owner of a domain such as `uk.com` must register it and approve each ID under it. Until then,
  nobody can register `janesbakery.uk.com`. This is safer than letting anyone do it, and can be
  relaxed later.
* A suffix can itself be a suborganization, such as `s3.amazonaws.com`. This is allowed too, because
  its owner must be able to approve the IDs under it.
* Nodes with the first release will reject other suborganizations, so they must be upgraded before
  these can be used. Notaries are not affected.

## 65. Identifiers of goods are a type and a plain string

* **Date:** 2027-01-01
* **Status:** Accepted as a direction, but not implemented
* **Adds to:** Decision 61

### Decision
* An identifier of goods is stored as a type, such as `serial`, and a string without any structure.
  The string is kept exactly as it was written.
* The manufacturer and the model are separate fields of the document that describes the goods. They
  are plain text and optional.
* The type, and possibly the context of the document, determine what an identifier refers to: a
  single thing, a lot or a kind of product.
* The library accepts every type, and does not check the string. Applications that read identifiers
  can check them with patterns.
* If goods have no code, a description and a category are enough.

### Reason
The structure of identifiers is hard to get right, and can change at any time without notice. We
expect to make mistakes and to adapt. A structure would help to tell equal serial numbers of
different manufacturers apart and to collect names of businesses, but separate fields do this too.

### Consequences
* A search ignores the case of letters, spaces and punctuation, and finds identifiers of all types.
  The type, manufacturer and model narrow the results. A person may have to choose.
* Servers build the index for this search themselves, so the rules for searching can change later
  without changing any document.
* Applications need a published list of common types that says what each one refers to. They cannot
  know this for a type that is not in the list.
* The patterns could be published as documents, so that they can change without a software update.

## 66. Businesses can claim names that appear in documents

* **Date:** 2027-01-01
* **Status:** Accepted as a direction, but not implemented

### Decision
* The library collects the names of businesses that it sees in documents, such as those of
  manufacturers. Applications use this list to help people enter data.
* A business that registers can claim names in the list that are similar to its own. If its name is
  not in the list, it is added.
* A claim is not exclusive. Several businesses can claim the same name, and a business can claim
  several names, such as its brands.
* A claim proves nothing. Applications show it as unconfirmed. Reputation management may later say
  more about it.

### Reason
Most businesses will not be registered at first, but their names are already needed to describe
goods.

### Consequences
* A claim does not change the meaning of older documents. They still contain only the name as text.
* Typing errors can spread through suggestions. Names that many different businesses use should be
  suggested first.
* Some names are those of people, such as sole traders. This is part of the study of privacy laws.

## 67. Facts, assertions, and statements made at the same time

* **Date:** 2027-01-01
* **Status:** Accepted as a direction, but not implemented

### Decision
* A **fact** is something that supply-link knows to be true, because it happened within supply-link.
  Examples are a split, and a transfer that the other party has accepted.
* An **assertion** is something that a business records and supply-link cannot verify. Examples are
  the first quantity of a portion, goods that were used up, and a loss.
* Documents record history. If two statements are made at the same time, both are recorded. The only
  question is their order.
* A notary decides the order of the receipts that it issues, and the receipts record this order.
* If several transfers exclude each other, the one with the earliest receipt comes first. The others
  then transfer something that their signer no longer had.
* The library does not make numbers add up. It can find discrepancies and flag them, such as more
  flour used than there was, and it shows who signed each statement.
* The library has no opinion about what a discrepancy means. Applications and people draw the
  conclusions.
* Nothing is erased. A business can correct only its own assertions, with a new document that refers
  to the old one. Others can add assertions that disagree.

### Reason
If two people record something at the same time, both things may really have happened. Ignoring one
of them would make the records wrong. Supply-link cannot check the real world, so it cannot know
which statement is wrong. Different applications may also need to judge the same discrepancy
differently.

### Consequences
* That a business made an assertion is itself a fact, and a receipt shows by when. Whether it is
  true is not.
* A fact cannot be corrected, because it happened. It can be followed by another, such as a transfer
  back.
* The history of goods can branch and come together again. Other histories cannot.
* The library does not refuse a quantity that increases without an explanation.
* The library keeps no running total of a quantity. It records what each statement says, and
  applications interpret the history. A loss that a custodian reports is therefore recorded like any
  other statement, and does not wait for the owner.

## 68. Gaps in the history of goods, and optional receipts

* **Date:** 2027-01-01
* **Status:** Accepted as a direction, but not implemented

### Decision
* A business can record that goods **left supply-link**, because it gave them to someone who does
  not take part. It can say who that was, but does not have to.
* A business can record that goods **came from outside**. This starts a new history. It can refer to
  an older history that the business believes to be that of the same goods.
* Both are assertions. Applications show such a reference as a gap, and not as a proven connection.
* Receipts are always optional for documents about goods.
* A transfer with a receipt comes before one without. If none of the transfers that exclude each
  other has a receipt, the library flags this and does not choose one.

### Reason
At first, most businesses will not use supply-link, so gaps are normal. Receipts will cost money,
and only the business can judge whether the evidence is worth it.

### Consequences
* Applications should explain what a business gives up without a receipt. After a key is stolen,
  nobody can show that a statement without a receipt is older than the theft.
* If goods were reported stolen, a reference from a new history leads to that report.

## 69. Declining a transfer, comments and evidence

* **Date:** 2027-01-01
* **Status:** Accepted as a direction, but not implemented

### Decision
* The party that is offered a transfer can **accept** or **decline** it. The party that made the
  offer can still abort it.
* Offering, accepting and declining can all include a comment, and supporting evidence such as a
  photograph.
* Photographs are stored in the distributed hash table. A document refers to a photograph by its
  hash.
* There is no separate statement that goods were delivered. The carrier offers the custody to the
  recipient when it delivers, which serves the same purpose.

### Reason
Without a way to decline, a refusal looks the same as silence. An offer of custody already says that
the carrier wants to hand over the goods, so a second statement would only repeat it. If the
recipient does not respond, the offer is the only record of the delivery, so it must be able to
include evidence.

### Consequences
* Accepting, declining and aborting the same offer exclude each other. Only the first takes effect.
* After an offer was declined, a transfer needs a new offer.
* The hash shows that a photograph was not changed. It does not show when or where it was taken.
* Photographs are public and permanent, like documents. Applications should warn people not to
  photograph other people or private places. The study of privacy laws must include photographs.
* While the recipient does not respond, the carrier is still recorded as the custodian, next to an
  open offer.

## 70. Auditing the history of goods

* **Date:** 2027-01-01
* **Status:** Accepted as a direction, but not implemented

### Decision
* The library can audit the recorded history of goods. It reports discrepancies and gaps, and the
  documents that show them.
* Customers can use this to help them decide whether they trust goods, and the businesses that were
  involved in getting the goods to them.
* Businesses can use it to check themselves, and find out where they have not recorded their supply
  chain history correctly.
* The library records statements even if they do not fit the history, such as bread that was baked
  with flour whose transfer was never accepted. An audit finds them.
* The parameters of an audit determine its scope, such as certain goods or a whole business.
* An audit reports what it found and what it could not check. It gives no grade, and does not say
  who can be trusted.

### Reason
The purpose of recording transfers is to track and trace goods. A merchant accepts transfers because
a clear record of where goods came from makes customers trust what the merchant sells. The record is
only useful for this if people can check it easily.

### Consequences
* An audit may have to add up quantities. It does this only when someone asks, and the result is not
  stored or treated as the true quantity.
* All applications find the same discrepancies, but can judge them differently.
* Reputation management will probably use some of the audit features later.

## 71. The library enables, and applications act and interpret

* **Date:** 2027-01-01
* **Status:** Accepted as a direction, but not implemented

### Decision
* The library records history, and provides what applications need to search, trace and audit it,
  and to send notices. Applications decide when to do this, including any schedule, and they
  interpret the results.
* **Recalls:** anyone can publish one. Applications decide whether it is credible.
* Businesses can search for recalls. The issuer of a recall can send notices to the businesses that
  the goods can be traced to.
* **Inventory counts:** the library can store their results. Applications interpret them, for
  example to conclude that nothing of a certain lot is left in a silo.

### Reason
Different applications have different needs, and the library cannot check the real world. This
extends the rule of decision 67 from discrepancies to everything that the library does with goods.

### Consequences
* The library has no background tasks for recalls or audits, and no rules about which statements to
  believe.
* It must give applications the facts that they need to judge, such as how the signer of a recall is
  related to the goods.

## Open Questions
These have not been decided. Each will become a numbered entry when it is.

* How does an application help people to tell businesses with the same display name apart? The place
  can help, such as Joan's Bakery in New York City and in Sydney, or the type of business, such as
  Acme Exterminating and Acme Plumbing Supply.
* What happens when the ID of an organization is already registered and someone else
  presents evidence, such as ownership of the matching DNS domain?
* Who checks evidence, how is the result recorded, and does it expire?
* Should a suborganization whose parent leaves be able to become a top-level organization or move to
  another parent? Both change its ID, because the ID contains that of the parent. For now, neither
  is possible (decision 62).
* What may an administrator do, and what control does an organization keep over its
  suborganizations?
* Which other account names are reserved?
* What happens to receipts that a notary issued after its key was compromised?
* What happens to a suborganization's existing documents when approval is withdrawn? For
  now, only documents with a receipt from before the withdrawal remain valid, unless the
  suborganization is restored (decision 47).
* How should people store their recovery keys?
* How large may the data of a document be? The answer depends on how documents are stored and
  sent.
* How can nodes with different versions of Unicode agree about data that contains recently added
  characters (decision 57)? This must be settled before the first release.
* How does a node find newer documents that refer to a document it already has?
* Should there be one operation for tracing goods, with a parameter for the direction, or one for
  tracing forward and another for tracing backward? This depends on how many parameters apply to
  only one direction. We do not know this until the documents for goods have been designed.
* How is support for a new signature algorithm delivered to nodes without a complete
  software upgrade, and how is the new code trusted (decision 15)?

## Future Decision Gates
These decisions are deliberately postponed until the stated point is reached.

* **When Merkle trees are first used (decision 8):** choose the hash algorithm for
  Merkle trees. It may be stronger than the one used for document hashes
  (decision 16).
* **When a second notary is introduced (decisions 20 and 23):** choose how notaries agree
  on the order of the history chain.
* **When the first suborganization of `notary` is created (decision 20):** choose whether
  its notaries are limited to certain organizations or jurisdictions, and whether their
  receipts are accepted everywhere.
* **When schemas may include other schemas (decision 24):** choose the exact syntax of a
  special URL that contains both the name and the hash of the included schema. The name
  is required because it is too easy to give the wrong hash by mistake. The included
  schema must come from a supply-link document, have the given name, and pass the same
  security checks and limits as any other schema.

## Before the First Release
All of these must be done before the core library is released for the first time.

* Have a lawyer check the licenses and `THIRD_PARTY_NOTICES.md`.
* Create the `notary` organization with its real keys, and put the hash of its
  registration in `NOTARY_REGISTRATION` in `src/authority.rs` (decision 21).
* Create the `supply-link` organization and its `schemas` identity with their real keys,
  and put the hash of its registration in `SUPPLY_LINK_REGISTRATION` in
  `src/authority.rs` (decision 25). Until then, new versions of the built-in schemas cannot
  be used.
* Sign the built-in schemas again with the real key of `schemas@supply-link`
  (decision 25), and put the hash of its public key in `SCHEMAS_KEY` in the tests of
  `src/authority.rs`.
* Update the embedded Public Suffix List for the last time, and the hash in its test. It must
  not change after the release until the history chain records which version applies
  (decision 51).
* Settle how nodes with different versions of Unicode agree about data (decision 57).
* Run the release check, `cargo test -- --ignored`. It fails until all three hashes are
  filled in and the built-in schemas are signed with the real key.

## To Do
These tasks have no planned date, except where a place in the order is given.

* The next task: work through the use cases in [`use-cases.md`](use-cases.md) in detail, and solve
  the problems that they show. This comes before implementing decisions 59 and 60.
* Find out how privacy laws such as the GDPR affect the design, before the documents for goods are
  designed. Documents are public, copied to many servers, and never deleted. This may conflict with
  a right to have personal data erased, and the name of a sole trader and a photograph can be
  personal data.
* Then replace the single history chain with the design in
  [`storage-architecture.md`](storage-architecture.md) (decision 59), in the order of work given
  there. Update "How the History Chain Works" in `README.md` too.
* Remove the built-in registration of the `notary` organization (decision 21) once the
  necessary registrations have been signed and the registration authority can get its
  starting point from elsewhere.
* Move the Public Suffix List from the library, where it is embedded for now, to the
  shared configuration that is protected by a Merkle tree, once that mechanism exists.
* Record new versions of the Public Suffix List in the history chain, and use the version that
  was in effect for each record (decision 51). The embedded list cannot be updated after the
  first release until this is done.
* Run the tests in CI on an emulator for Android phones.
* Run the tests in CI on a simulator for iPhones.
* Consider storing hashes from the history chain, or the root of the Merkle tree for shared
  configuration, on a public blockchain for additional security. Even all the notaries
  together could then not rewrite older history without being detected.
* Create our own list of public DNS suffixes by querying the root DNS database and IANA
  documents and databases, to replace the Public Suffix List, which is licensed under the
  Mozilla Public License 2.0. The root and IANA list only top-level domains such as `uk`,
  so another source is needed for suffixes such as `co.uk`. Then remove the MPL from
  `Cargo.toml`, `README.md`, `THIRD_PARTY_NOTICES.md` and `consumer-guidance.md`.
