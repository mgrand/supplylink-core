# Storage Architecture

* **Date:** 2026-12-27
* **Status:** Proposal. The direction is agreed (decision 59 in
  [`architecture-decisions.md`](architecture-decisions.md)), but none of it is implemented, and
  the open issues at the end are not settled.

This describes how supply-link will store documents and find them again. It replaces the single
history chain that all notaries share today with many separate histories.

## Why the Single Chain Must Go
Today every node reads every receipt that any notary ever issued. In a measurement, 1 million
receipts needed about 5 GB of downloads and 105 MB of memory. That is too much for a phone, and
it grows forever.

With this design, a node reads only the histories that matter for its question. To check one
organization's key, it needs that organization's history and the registration of its notary. We
estimate this at well under 1 MB for a typical organization. This must be measured once it is
built.

## Overview
There are two maps:

| | Document map | Index |
|---|---|---|
| **Trait** | `HashDocumentMap` | `DocumentIndex` |
| **Key** | The hash of a document | A type and other parts, such as `("organization", "janesbakery")` |
| **Value** | The document | The hash of the newest index entry for the key |
| **Changes** | Documents are only added | The value changes when there is a newer entry |
| **First version** | A local key-value store | A local key-value store |
| **Later version** | A distributed hash table based on Kademlia | CouchDB |

Neither map is trusted. A node checks the hash, signature, schema and rules of everything that it
gets from them.

The index holds only keys and hashes. That is roughly 200 bytes for each key, compared with
about 5 KB for a signed entry, so it stays small even with many kinds of key.

## The Document Map
* The key of a document is its hash, so a document cannot be changed or replaced. Adding the
  same document twice has no effect.
* Index entries are documents too, and are stored in this map.
* **Not every document is in the map.** Some may be left out on purpose, and a distributed map
  may fail to find one that exists. A node must report such a document as *not available*, and
  must not treat it as invalid.
* All documents in the map are public. A party that wants to limit who can read something must
  keep it out of supply-link or encrypt it.

## Index Entries
An index entry is a signed document with these fields:

| Field | Value |
|---|---|
| `key` | The key in the index |
| `document` | The hash of the document that the key leads to |
| `previous` | The hash of the entry that this one replaces. Only the first entry for a key has none |

The previous entries stay in the document map, so there is a record of every change to the
index.

### Histories Are Trees
A document refers only to older documents. The newest entry for a key is therefore the root of a
tree, which contains the history of that key:

```text
index: ("organization", "janesbakery")
   |
entry 3 --previous--> entry 2 --previous--> entry 1
   |                     |                     |
receipt               receipt               receipt
   |                     |                     |
key change            another change        registration
```

Trees can share documents. Every document also refers to its schema, for example, and most trees
share schemas.

### Entries Carry the Order
The order of a history comes only from its entries. Receipts no longer refer to a previous
receipt. A receipt only says that a notary received a document at a certain time.

The records of an organization still refer to its previous record. The organization signs them,
so a notary cannot change their order.

## Kinds of Index Entry

| Key | Leads to | Who may replace an entry |
|---|---|---|
| `("notary", identity)` | The notary's newest receipt | The same notary |
| `("organization", name)` | The newest receipt for one of its records | Any notary that the organization lists |
| `("account", identity, "keys")` | The newest receipt for one of its key records | Any notary that the organization lists |
| `("account", identity, "contact")` | The newest contact information | The same identity |
| `("schema", publisher, name, version)` | The schema | The same publisher |
| `("receipt", document hash, notary)` | The notary's receipt for that document | The same notary |
| `("item", UUID, kind)` | The newest statement of that kind about an object | Depends on the kind |

The `receipt` key makes it possible to find evidence of when a document existed.

### What Belongs in One Tree
Larger trees take longer to read, and more trees make the index larger. Because the index holds
only hashes, a larger index costs little. These rules decide:

| Situation | Trees |
|---|---|
| The order of two things matters | The same tree |
| Different parties may change them | Separate trees |
| Only the newest version matters | Separate trees |
| They are nearly always read together | The same tree |

For example, checking a signature needs every change to an account's keys, but none of its old
contact information. These are therefore separate. Accounts are also separate from each other,
so that checking one account does not mean reading those of the whole company.

The order between two trees can matter too. A record in an account's tree must be signed with an
administrator key that was valid at the time. The record therefore refers to the newest entry of
the organization's tree when it was signed. The notary checks that this is really the newest one
before it issues a receipt.

## Trust Rules
Each kind of entry has a rule about who may replace it:

* **The same identity.** The key itself names who must sign. This applies to notaries, schemas
  and contact information. The signature must be made with a key that was valid at the time.
* **A listed notary.** The organization's own records list its notaries.
* **Physical possession.** This applies to goods. See below.

### Notaries of an Organization
* An organization's registration lists one or more notaries. Any of them can issue receipts for
  the organization.
* An administrator key is enough to change the list. If a thief changes it, the recovery key can
  undo that.
* If none of the old notaries is available, a notary that is newly listed can issue the receipt
  for that change. An organization can therefore always move to another notary.
* Two listed notaries can act at the same moment. This leads to a conflict only if the
  organization itself signed two records that follow the same previous record.

### Times
* The times in a notary's history may never go backward. A backdated receipt then stands out.
* The times in receipts are used to compare events in the histories of different notaries, such
  as whether a document existed before its key was compromised.
* **Known limit:** a dishonest notary can still give false times that are later than its previous
  receipt.

### Schemas
A publisher can replace the entry for a version of a schema. This is bad practice, but
supply-link does not dictate how organizations manage their version numbers. Existing documents
are not affected, because they refer to their schema by hash.

## Goods
An object that is tracked has a UUID, which is part of its keys in the index. The UUID is
exchanged outside supply-link, for example as a QR code on a packing list or on a box.

### UUIDs Are Large Enough
Only random UUIDs (version 4) are accepted. They have 122 random bits. With 100 trillion objects,
the chance that any two have the same UUID by accident is about 1 in a billion. Other versions
can contain the time or be predictable.

A UUID is an identifier and not a secret, because anyone can read it in the index. Knowing it is
not evidence of possession.

### Custody and Ownership
* **Ownership** is a legal concept that gives some kinds of authority over an object.
* **Custody** means physical possession, which gives other kinds of authority.

Each kind of statement about an object has one of these rules for who may make it: the owner, the
custodian, either of them, or anyone. The party that creates an object in supply-link starts as
its owner and custodian.

A transfer of custody or ownership has two steps. One party offers it. Then either the other
party accepts it, or the first party aborts it. For example, a seller sends an object to a buyer
with a carrier:

| Step | Owner | Custodian |
|---|---|---|
| The seller creates the object | Seller | Seller |
| The seller offers custody to the carrier, which accepts at pickup | Seller | Carrier |
| The seller offers ownership to the buyer | Seller | Carrier |
| The carrier offers custody to the buyer, who accepts at delivery | Seller | Buyer |
| The buyer accepts ownership | Buyer | Buyer |

Accepting custody and ownership separately is the norm. A buyer can then accept custody, inspect
the goods, and accept ownership afterward.

Custody, ownership and open offers share one key in the index. An acceptance and an abort of the
same offer then replace the same entry, so only one of them can take effect.

### Evidence of Possession
An offer can require evidence that the other party has the goods:

1. The offer names who may accept it, and contains the hash of a random 256-bit secret.
2. The secret is only in the box, for example as a QR code on the packing slip.
3. The acceptance must reveal the secret.

The offer itself is public, so everyone can see that it is open, and an owner cannot secretly
offer the same object to two buyers. A complete offer is also too large for one QR code, because
its signature alone has more than 3 KB. Revealing the secret does no harm, because only the
named party can accept.

**Known limit:** this proves that someone saw the slip. It does not prove that the right goods
were in the box. The party that has the goods must check them (decision 30).

## Conflicts and Certainty
The index is eventually consistent. Two entries can replace the same entry before either is known
everywhere. Two notaries can also create the first entry for the same organization name.

* All of the competing entries are kept, and the result is *provisional*.
* When the result is certain, it is *settled*. One entry wins, and a change that lost must be
  made again.
* The decision about when a result is settled is behind its own abstraction, like the
  registration authority (decision 21). How to make it is an open issue.
* With one local index, there are no competing entries, so every result is settled immediately.

## Effects on Earlier Decisions

| Decision | Effect |
|---|---|
| 20 (notaries) | Unchanged, except that organizations list their notaries |
| 22, 47 and 49 (suborganizations) | A suborganization has its own tree, and the approval is in its parent's tree. The rules must be stated for two trees |
| 23 (one chain decides conflicts) | Replaced |
| 37 (order when times are equal) | Still works within one history, but not between notaries |
| 46 (records signed with a compromised key) | The order between trees comes from receipt times |
| 51 (a new Public Suffix List takes effect at a point in the chain) | Needs a new rule, such as a time |

## Order of Work
1. The `HashDocumentMap` and `DocumentIndex` traits, with local versions.
2. Index entries and the rule for the same identity, starting with schemas.
3. Organizations, accounts and notaries. This removes the single chain, and changes the receipt
   and registration records and the README.
4. Custody and ownership, after the documents for goods have been designed.

## Open Issues
* When is a result certain enough to be settled?
* How will creating an organization cost money, to limit what bad actors can do?
* Which documents describe goods, which kinds of statement are there, and what is the rule for
  each?
* Which kinds of document do not need a receipt? An acceptance contains the hash of what came
  before it, so the next party confirms that the earlier statements existed. The newest statement
  has no such witness yet.
* Are there cases where custody and ownership must be accepted together?
* What happens when goods are lost or stolen, or a custodian disappears? Nobody is then there to
  offer a transfer.
* Where anyone may make a statement about an object, how can people find the useful statements
  among many false ones?
* An old index entry is still correctly signed. How does a node that has seen nothing newer find
  out that an index server hides newer entries, such as one that invalidates a key?
* What decides the order of two events in the histories of different notaries when the times are
  equal or nearly equal?
* Can a history be summarized, so that nodes do not have to read a very long one from the start?
