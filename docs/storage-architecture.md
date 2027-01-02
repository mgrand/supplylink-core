# Storage Architecture

* **Date:** 2026-12-27, last updated 2027-01-01
* **Status:** Proposal. The direction is agreed (decisions 59 to 71 in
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
| **Value** | The document | The hashes of the index entries for the key |
| **Changes** | Documents are only added | Records are only added |
| **First version** | A local store that uses `redb` | A local store that uses `redb` |
| **Later version** | A distributed hash table based on Kademlia | Shared by many servers, as described below |

Neither map is trusted. A node checks the hash, signature, schema and rules of everything that it
gets from them.

The index has one small record for each entry. The record contains the key, a sequence number and
the entry's hash, so it needs roughly 200 bytes, compared with about 5 KB for a signed entry. The
newest entries for a key can be found without reading the older ones.

**To be reviewed:** keeping a record of every change makes the index larger than keeping only the
newest one for each key. This should be weighed again when there is data from real use.

### Finding a Document
Nobody has to know the hash of a document in advance. The two maps are used in different ways:

| | Index | Document map |
|---|---|---|
| **A node looks up** | A key, such as `("organization", "janesbakery")` | The hash of a document |
| **The place is decided by** | A hash of the main part of the key, such as the name | The hash of the document itself |
| **The node knows it because** | It has the name or the identifier, and calculates the hash | The index or another document contains it |

For example, this happens when a phone scans the type plate of a mixer:

1. The type plate shows the manufacturer, the model and the serial number.
2. The phone calculates the hash of the serial number, which gives the number of a partition.
3. The phone has the lists of what each server holds (see "Public Index Servers"). It asks a server
   that holds this partition for items with this identifier.
4. The answer contains the hash of each document that created an item with this identifier. The
   phone uses the manufacturer and the model to choose the right one.
5. The phone uses this hash in the key `("item", hash, kind)`, and gets the hash of the newest entry
   from the index.
6. The phone gets this entry from the document map. The entry contains the hashes of the document
   that it leads to and of the previous entry. The phone follows them to whatever else it needs.

A lookup always starts from a name or an identifier, which leads to the index, or from a hash that
is in another document or was given directly, such as on a label.

## The Document Map
* The key of a document is its hash, so a document cannot be changed or replaced. Adding the
  same document twice has no effect.
* Index entries are documents too, and are stored in this map.
* Photographs are stored in it too. They are not signed themselves, but the signed document that
  refers to one contains its hash. A node gets a photograph only when someone wants to see it.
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
| `sequence` | 1 for the first entry for a key, and one more than that of the previous entry for the others |
| `document` | The hash of the document that the key leads to |
| `previous` | The hash of the entry that this one replaces. Only the first entry for a key has none |

An entry in a history of goods can follow several previous entries (see "Facts and Assertions"). Its
`sequence` is then one more than the highest of theirs.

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
| `("notary", identity)` | The notary's newest batch of receipts | The same notary |
| `("organization", name)` | The newest receipt for one of its records | Any notary that the organization lists |
| `("account", identity, "keys")` | The newest receipt for one of its key records | Any notary that the organization lists |
| `("account", identity, "contact")` | The newest contact information | The same identity |
| `("schema", publisher, name, version)` | The schema | The same publisher |
| `("receipt", document hash, notary)` | The notary's receipt for that document | The same notary |
| `("item", hash, kind)` | The newest statement of that kind about an item, a portion or a logistic unit. The hash is that of the document that created it | Depends on the kind |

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
Three things can be tracked. All of them are handled in the same way:

* An **item** is a single thing, such as a mixer.
* A **portion** is a quantity of fungible goods, such as 50 kg of flour. It can name its batch or
  lot, or several batches that it *may* come from.
* A **logistic unit** is a physical collection of goods that can be handled as one unit or broken
  apart. See below.

Inside supply-link, each is identified by the hash of the document that created it. People do not
have to see this hash. Nobody can make another document with the same hash, so nobody can publish a
false first entry for an existing history.

### Identifiers From Outside
Most businesses already have identifiers for their goods and will not ask supply-link for one. An
identifier is stored as a type and a plain string, exactly as it was written (decision 65):

| Goods | Type | String | Needed to tell it apart |
|---|---|---|---|
| An appliance | `serial` | Serial number | Manufacturer and model |
| A lot | `lot` | Lot number | Producer and product |
| A pallet load | `sscc` | The SSCC on its label | Nothing |
| Tomatoes | `plu` | The PLU code, which only gives the kind of product | The other documents of the delivery |
| Anything else | `uuid` | A random UUID, if a business wants supply-link to assign an identifier | Nothing |

* The names of types are examples. Any type is accepted.
* The manufacturer, model, producer and product are separate fields, and are optional.
* The type, and possibly the context of the document, determine whether an identifier refers to a
  single thing, a lot or a kind of product.
* A secondary index leads from an identifier to the documents that contain it. It ignores the case
  of letters, spaces and punctuation, so `KM 100` and `km-100` are the same. It also ignores the
  type, because applications may name types differently. The person or application chooses from the
  results.
* This lookup is common and must be fast, so the place of its records is decided by the hash of the
  string without these differences.
* The library cannot know where a serial number comes from, and does not enforce any rule about it.
  It records who made each document that mentions it.
* Several people can create an item with the same identifier. The library then returns all of them,
  and shows who made each. It does not choose between them.

### Proof by Physical Possession
Trust in statements about goods comes from physical possession. Whoever receives an object can
compare it with its documents in supply-link (decision 30). Reputation management will later build
on what people find.

### Facts and Assertions
Documents about goods contain two kinds of statement (decision 67):

| | Fact | Assertion |
|---|---|---|
| **Meaning** | It happened within supply-link, so supply-link knows that it is true | A business recorded it, and supply-link cannot verify it |
| **Examples** | A split, or a transfer that was accepted | The first quantity of a portion, goods that were used up, packing, or a loss |
| **If it is wrong** | It cannot be corrected, only followed by another, such as a transfer back | Its author can correct it. Others can disagree |

A fact can depend on an assertion. A split of 1,000 kg into 950 kg and 50 kg is a fact, but nobody
except the mill knows whether there were 1,000 kg.

Documents record history. Two statements can be made at the same time, such as on two phones of one
business. Both are then recorded, and the only question is their order:

| Situation | Order |
|---|---|
| One statement refers to the other | The one that it refers to came first |
| Both have receipts | The order of the receipts |
| Only one of two transfers that exclude each other has a receipt | The one with the receipt comes first |
| Anything else | Unknown. The library says so, and does not choose |

If the same portion is sold to two buyers, the first transfer therefore takes effect. The second one
transfers something that the seller no longer had.

The library does not make numbers add up, and keeps no running total of a quantity. It records
history, and applications interpret it. Applications also decide when to search, trace or audit
(decision 71).

The history of goods can therefore branch. The next entry refers to all the newest entries that its
author knows, which brings the branches together again.

Selling part of a portion is a split and then a transfer. The new portion exists as soon as it is
split, and belongs to the seller until the buyer accepts the transfer.

### Gaps
Many businesses will not use supply-link, so the history of goods can have gaps. Two assertions
describe them (decision 68):

* **Left supply-link:** the goods were given to someone who does not take part. The name can be
  given or left out.
* **Came from outside:** this starts a new history. It can refer to an older history of what seem to
  be the same goods, for example because the label is the same.

Nobody can verify such a reference, so applications show it as a gap. It is easier to believe if the
older history says that the goods left.

### Receipts for Goods
Receipts are always optional for goods. Applications should explain what a business gives up without
one:

* A transfer with a receipt comes before one without.
* After a key is stolen, nobody can show that a statement without a receipt is older than the theft.

### Audits
The reason to record transfers is to track and trace goods. The library can audit this history
(decision 70), for two kinds of user:

* **Customers** decide whether they trust goods, and the businesses that handled them.
* **Businesses** find out where they have not recorded their own history correctly.

These are examples of what an audit can find:

| Finding | Example |
|---|---|
| Someone used, split or offered goods that they did not own or hold, according to the records | Jane bakes with flour whose transfer she never accepted |
| More left a portion than was in it | 60 kg were used from a portion of 50 kg |
| A quantity increased without an explanation | A count found 20 kg more |
| Statements exclude each other | A box is on two pallets, or was sold twice |
| An offer has been open for a long time, or was declined | Nobody acknowledged a delivery |
| The history has a gap | The goods came from outside supply-link |
| The evidence is weak | A statement has no receipt, and its key was later stolen |
| Something could not be checked | A document could not be found |

* The parameters of an audit determine its scope, such as certain goods, a whole business, a period,
  or how many steps to follow.
* Each finding names the documents that show it, and who signed them.
* An audit gives no grade. Applications and people decide what a finding means.
* Quantities are added up only for the audit, and only if they have the same unit. The result is not
  stored.
* The last kind of finding is important. Otherwise an incomplete history could look like a clean
  one.

### Logistic Units
*Logistic unit* is a term of GS1: any composition of items for transport or storage that must be
managed through the supply chain. Logistic units can be nested, for example:

```text
train --> container --> pallet load --> case --> individual items
```

| | Whole logistic unit | Something inside a logistic unit |
|---|---|---|
| **Custody** | Can be transferred if it is not inside another one | Cannot be transferred until it has been unpacked |
| **Ownership** | Can be transferred at any time | Can be transferred at any time |

* A transfer of custody covers everything that is inside.
* A logistic unit can contain goods of several owners. An offer of ownership covers only what the
  seller owns in it when the offer is made.
* The custodian of something inside is the custodian of the outermost logistic unit.

### Custody and Ownership
* **Ownership** is a legal concept that gives some kinds of authority over an object.
* **Custody** means physical possession, which gives other kinds of authority.

Each kind of statement about an object has one of these rules for who may make it: the owner, the
custodian, either of them, or anyone. The party that creates an object in supply-link starts as
its owner and custodian.

| Action | May a custodian do it without the owner? |
|---|---|
| Pack and unpack | Yes |
| Report loss, damage or theft | Yes |
| Split a portion, use up goods, or replace a part | Only with the owner's permission, which can be given in advance |

A transfer of custody or ownership starts with an offer, which ends in one of three ways:

| | Who does it |
|---|---|
| **Accept** | The party that is offered the transfer |
| **Decline** | The party that is offered the transfer |
| **Abort** | The party that made the offer |

Offers, acceptances and declines can include a comment, and evidence such as a photograph.

Only accepting changes the owner or custodian. After the other two, a transfer needs a new offer.
For example, a seller sends an object to a buyer with a carrier:

| Step | Owner | Custodian |
|---|---|---|
| The seller creates the object | Seller | Seller |
| The seller offers custody to the carrier, which accepts at pickup | Seller | Carrier |
| The seller offers ownership to the buyer | Seller | Carrier |
| The carrier offers custody at delivery, and the buyer accepts | Seller | Buyer |
| The buyer accepts ownership | Buyer | Buyer |

Accepting custody and ownership separately is the norm. A buyer can then accept custody, inspect
the goods, and accept ownership afterward.

Custody, ownership, open offers and statements about the quantity share one key in the index,
because their order matters. Accepting, declining and aborting the same offer exclude each other, so
only one of them can take effect.

There is no separate statement that goods were delivered. The carrier's offer of custody serves this
purpose. If the recipient does not respond, the offer stays open and the carrier is still recorded
as the custodian.

### Evidence of Possession
An offer can require evidence that the other party has the goods:

1. The offer names who may accept it, and contains the hash of a random 256-bit secret.
2. The secret is only in the box, for example as a QR code on the packing slip.
3. The acceptance must reveal the secret.

An offer that is shared shows everyone that it is open, so an owner cannot secretly offer the same
object to two buyers. A complete offer is also too large for one QR code, because its signature
alone has more than 3 KB. Revealing the secret does no harm, because only the named party can
accept.

**Known limit:** this proves that someone saw the slip. It does not prove that the right goods
were in the box. The party that has the goods must check them (decision 30).

## Competing Entries
Servers do not all receive entries at the same moment. Two entries can therefore replace the same
entry before either is known everywhere. Two notaries can also create the first entry for the same
organization name.

All of the competing entries are kept. Most statements about goods do not compete, because each one
records something that may have happened (see "Facts and Assertions"). Only transfers that exclude
each other do, and different answers to the same offer. Each node chooses the winner
itself:

| Competing entries | Winner |
|---|---|
| The invalidation of a key, and another key change | The invalidation, because that is safer |
| Others with receipts, such as names and transfers | The one with the earliest receipt |
| A transfer with a receipt, and one without | The one with the receipt |
| Transfers without any receipts | None. The library flags the contradiction |
| Entries by the same identity without receipts, such as schemas | The one with the latest timestamp |
| Still equal | The one with the lowest hash |

The choice depends only on the signed contents, and never on the order in which entries arrived.
Nodes that have the same entries always choose the same winner, and it can change only when an
entry arrives that they had not seen. A change that lost must be made again.

If a notary's own history splits, the library also reports this as a warning, because the notary
may be showing different histories to different people.

**Known limit:** if someone accepts a delivery while offline, an abort can get its receipt first.
The abort then wins, although the other party has the goods. Both can see the conflict, and the
first party can make a new offer.

### Certainty
No server can tell when all the others have the same entries. The library therefore does not claim
that a result is final. It reports the winner, its age, and any competing entries that it knows.
The application decides how much certainty it needs. Showing a product needs little, and paying
for a shipment needs more.

### Confirmation by a Notary
A name that a company has used for months must not be lost to a claim that arrives late. A notary
can confirm a claim, which is based on the rule that times in a notary's history never go backward:

1. A claim has a receipt with a certain time. Until it is confirmed, it is *pending*.
2. A notary gets the complete history of every notary until some time after that. No honest
   notary can then still have an earlier claim that is unknown.
3. If the claim wins, the notary issues a second receipt that confirms it. A confirmed claim beats
   every claim that is not confirmed.

This replaces a fixed waiting period. It normally takes minutes, and it waits longer by itself when
a server cannot be reached. Transfers can be confirmed in the same way.

* Phones only check the confirmation. It does not matter how long they are offline.
* Notaries run only on servers that are nearly always connected.
* Confirmations are issued only when someone asks for one.
* Every notary signs something regularly, such as every hour, to show that it has nothing new.
* A notary that disappears would hold up all confirmations, so `admin@notary` can suspend it.
* **Known limit:** a dishonest notary can hide a receipt. Its history then contradicts itself,
  which others can detect.

## Notaries
A notary creates a history that must never split. This needs more than other nodes need.

### Several Machines
Several machines can work as one notary, so that it is available and fast enough. They share an
identity, but each has its own key. A notary can also have only one machine.

* Every machine can check documents at the same time as the others. The machines must agree only on
  the order of the results.
* A receipt is given out only after its place in the order has been saved.
* If a machine cannot reach most of the others, it stops issuing receipts. This is better than
  splitting the history.

### Batches
One entry in a notary's history covers a batch of receipts, such as all those from a tenth of a
second. Every entry contains the hash of the one before, so they can only be signed one after the
other. In a measurement, signing one document took about 0.76 ms, which would limit a notary without
batches to about 1,300 receipts per second.

Receipts for different organizations do not wait for each other, except that they go into the same
batches.

### Agreeing on the Order
The operation that needs agreement is: *add this entry if the previous one is still the newest*. It
has its own trait, because ordinary nodes do not need it.

* On one machine, `redb` can provide it.
* On several machines, we will try FoundationDB. It rejects a transaction if something that the
  transaction read has changed, so only one of two competing entries is added. It continues when
  machines fail, as long as most of its coordinators are available.

We do not write a consensus algorithm ourselves.

### Protection Against Compromised Machines
FoundationDB protects against machines that fail, but not against machines that lie. A batch is
therefore valid only if more than two thirds of the notary's machines approve it:

| Machines | Approvals needed | Compromised machines that cannot split the history, even together |
|---|---|---|
| 1 | 1 | 0 |
| 4 | 3 | 1 |
| 7 | 5 | 2 |

* Each machine keeps its own record of what it approved, outside the shared database. It never
  approves two different batches with the same number.
* Each approval is a separate signed document that contains the hash of the batch. The document
  format, which has one signature, does not have to change.
* A receipt counts only if it is in a batch that has enough approvals. Anyone can check this
  without trusting the notary's database.
* A notary publishes how many machines it has and how many approvals it needs, so that customers can
  choose.
* **Known limit:** compromised machines can stop a notary from working. They cannot falsify its
  history unless there are too many of them.

If the key of a machine is compromised, it is invalidated. A branch of the history that depends on
its approval loses, and the other machines issue the honest receipts again that it signed after the
compromise began.

### Recording Each Other's Batches
Each notary regularly records the hash of the newest batch of some other notaries in its own
history. It is enough if a few others record a notary's batches. They should belong to different
operators.

If a notary is compromised as a whole, `admin@notary` suspends it. What other notaries had recorded
before the compromise stays valid, and other notaries issue the rest again. Changing older history
without being noticed would require compromising several independent notaries.

### Comparison With a Blockchain
Batches are similar to blocks. They are linked by hashes, and known participants approve them. The
difference is that a blockchain has one order for everything, which all participants must process.
Here there are many separate histories.

All notaries could instead run one shared chain, which would settle competing claims without
confirmations. We decided against this. Every receipt would need agreement between companies, and
it would bring back the single chain.

### Payment
Notaries provide a service that has to be paid for. The economic model is not designed yet. Payment
is not part of receipts, so that the model can change. Two principles are decided:

* Checking receipts and confirmations is always free.
* Payment never delays the invalidation of a stolen key, because this protects everyone who relies
  on the key.

### Optional: Freshness Statements
A notary could sign that a certain entry was the newest one for a key at a certain time. A server
that hides newer entries could not show a recent statement, and people could check a key without a
connection. This would be useful, but it is not part of the essential design.

## Nodes That Create Entries
These rules apply to every node that signs entries, and not only to notaries:

1. It adds an entry only if the previous ones are still the newest that it knows, in one step that
   cannot be interrupted.
2. It saves an entry safely before giving it to anyone.
3. After restoring a backup, it first gets its own newest entries from several servers. Otherwise
   it would continue from an old entry and split its history.
4. It sends new entries to several public servers promptly.

## Storage and Replication Are Separate
Each operator chooses a database for its own machines, and nobody else needs to know which. How
nodes exchange entries is the same for all of them.

| | Inside one operator | Between operators, and with phones |
|---|---|---|
| **Need** | Storage that is large and reliable enough | Getting the entries that a node wants |
| **Trust** | The operator trusts its own machines | Nobody is trusted, and everything is checked |
| **Solution** | An existing database | Our own sync protocol |

Entries are signed and never change, and each node chooses the winners itself. Nodes can therefore
differ only in which entries they have. This makes our own protocol practical.

### Stores

| Node | Typical size | Store |
|---|---|---|
| Phone | Megabytes | `redb` |
| Business | Gigabytes | Two or three complete copies on separate machines, each with `redb` |
| Very large business or public server | Terabytes or more | FoundationDB is the first candidate |

* **Most businesses do not need a cluster.** If one machine fails, the other copies carry on. The
  copies use the same sync as all other nodes, so there is nothing more to administer.
* **We do not build our own clustering,** because it would be hard to test well enough. Data that
  does not fit on one machine belongs in an existing database that divides and repairs data itself
  and does not need a database administrator.
* FoundationDB is known for its testing with simulated failures, has the Apache License 2.0, and
  has nearly the same data model as `redb`. It has been tested with up to 100 TB. A larger operator
  can run several clusters. It needs a trial before we decide.
* Support for it will be a separate, optional package.

We considered other stores. CouchDB does not run on phones, and could not check our rules.
Couchbase needs its own servers for sync. Cassandra needs regular expert care. TiKV claims about the
same size as FoundationDB. ScyllaDB's license limits free use to 10 TB. YugabyteDB is a complete
SQL database, which is more than we need.

### Sync
* Each server numbers the entries in the order in which it receives them. A node asks for what is
  new since a certain number and matches its interests. This is cheap even after months offline.
* A node remembers a separate number for each server. It asks two or three servers, in case one of
  them hides something.
* After being offline, a node first gets the invalidations of keys, then transfers, and then
  everything else.
* Servers that hold the same part of the index compare their sets to repair gaps. The `negentropy`
  package is a candidate for this.
* The tests simulate lost messages, crashes and long disconnections. After any of these, nodes with
  the same interests must end up with the same entries.

## Public Index Servers
The complete index must be available from public servers, but not every one of them has to hold all
of it. Some will.

* The index is divided into a fixed number of partitions, such as 4,096. The number is hard to
  change later, because all nodes must agree on it.
* A hash of the main part of a key decides its partition, such as the hash that identifies an item
  or the name of an organization. Everything about one object is therefore in one place, and any
  node can work out where.
* The history of a busy notary can be too large for one partition. It is divided into blocks that
  are in different partitions.
* Each server publishes a signed list of the partitions that it holds, with its address. The lists
  are small, so every public server has all of them.
* An application starts with the addresses of a few servers, and gets the lists from them.
* Anyone can see from the lists which partitions have too few copies. The goal is at least three
  different operators for each. Other servers can test whether a server really has what it lists.

### Secondary Indexes
Servers also need other ways to search. They create these *secondary indexes* themselves from the
public documents. A server can leave something out, but cannot invent anything, because nodes check
every result.

| Search by | Used for | Must be fast |
|---|---|---|
| Identifier | Finding the documents about an object | Yes |
| Lot or other source | Recalls: where did it go? | No |
| Party and time | Recalls: what was in the same place? Also the unfinished business of an organization, and audits of itself | No |
| Name of a business | Suggestions when people enter data, and claiming names | Yes |
| Type of goods | Discovery | Not decided |

Searches that are rare can ask the servers of every partition.

## Selective Nodes
Phones and the servers of businesses store only what is of interest to their owners. There are
three levels:

| Level | Examples | Forgotten |
|---|---|---|
| **Pinned** | Own organization, goods that are owned or in custody, open offers | When the reason ends |
| **Active** | Trading partners, goods that were recently handed over, things that a person follows | After a time without use |
| **Predicted** | What is expected to be needed soon | First, when space is short |

* **Prefetching follows links** from what is already of interest, but only one or two steps. When
  someone offers a shipment, for example, a phone gets everything that is needed to check it: the
  goods and their parts, the keys of the signers, their notaries and the schemas. A delivery can
  then be checked without a connection.
* An **interest policy** decides what is of interest. It is a trait, so that it can be extended with
  experience. The library has a default version. Applications can replace it or give hints. Things
  such as location and past purchases are the concern of applications, at least for now.
* A selective node that does not have something says that it does not store it, and never that it
  does not exist.
* However a node learns of something, such as from a QR code, a notification, an advertisement or a
  secondary index, it adds the key to its interests and checks the entries as usual.

### What Must Not Be Forgotten
Public documents can be fetched again, except that a node must keep:
* Private keys, and its own documents until several public servers have them. A business with
  several machines should have such documents on at least two before it reports them as saved.
* Documents that something else still needs, such as a schema.
* The newest sequence number and hash that it has seen for each key. These need about 100 bytes.
  Without them, a server could later present an old entry as the newest.

### Phones of Employees
A phone has an ordered list of servers, and that of the company can be first. The phone also uses
public servers when that server cannot be reached or does not have something. It uses them now and
then as a check too, so that a faulty or compromised company server cannot hide entries unnoticed.

The interests of a business combine those of its sites and staff.

## Effects on Earlier Decisions

| Decision | Effect |
|---|---|
| 18 (one active key for each identity) | Notaries can have several active keys, one for each machine |
| 20 (notaries) | Organizations list their notaries, and a notary can have several machines |
| 22, 47 and 49 (suborganizations) | A suborganization has its own tree, and the approval is in its parent's tree. The rules must be stated for two trees |
| 23 (one chain decides conflicts) | Replaced |
| 37 (order when times are equal) | Still works within one history, but not between notaries |
| 46 (records signed with a compromised key) | The order between trees comes from receipt times |
| 51 (a new Public Suffix List takes effect at a point in the chain) | Needs a new rule, such as a time |

## Organizations That Leave
An organization leaves supply-link with a *separation* record, which its recovery key signs.

* It marks the registration, and retires all keys of the organization, including the recovery key.
  Old signatures stay valid.
* It is permanent. The organization cannot come back with the same identity, and would have to start
  anew.
* A parent organization can leave only after each of its suborganizations has left, or the parent
  has withdrawn its approval.
* Unfinished business does not prevent it, and is not the concern of supply-link. But the library
  can list the unfinished business of an organization, such as open offers and goods that it still
  owns or holds. This is a rare request and may be slow.

## Order of Work
The next step is to work through [`use-cases.md`](use-cases.md) in detail. This can change the
design and the steps below.

1. The `HashDocumentMap` and `DocumentIndex` traits, with versions that use `redb`. The traits
   allow for competing entries, selective storage and numbered changes from the start, because these
   are hard to add later. `redb` needs Rust 1.90, so the oldest supported version goes up from 1.89.
2. Index entries and the rule for the same identity, starting with schemas.
3. Organizations, accounts and notaries. This removes the single chain, and changes the receipt
   and registration records and the README.
4. Sync between nodes, and the interest policy.
5. Custody and ownership, after the effects of privacy laws have been studied and the documents for
   goods have been designed.
6. Public servers with partitions.
7. Notaries with several machines, and a trial of FoundationDB. Until then, there is one notary with
   one machine.

## Open Issues
* What is the economic model, and how are notaries paid?
* What should be optimized? We do not know yet, so these ideas wait until there is data from real
  use:
  * Index servers could also store the entries and documents for their partitions. One request could
    then return a whole history, but the servers would need far more space.
  * More secondary indexes could have partitions of their own, chosen by what people search for.
    Otherwise a search such as "which offers name me?" has to ask the servers of every partition.
* To confirm claims, a notary needs the histories of all the others, which grow with the whole
  network. Should each notary have one history for claims that can compete, and another for simple
  evidence of time? Only the first would then be needed.
* How many other notaries must record a notary's batches, who chooses them, and how often do they do
  it?
* How does a notary change its machines or the number of approvals without a gap or a split?
* Who makes sure that every partition is held by enough public servers? Gaps are visible, but nobody
  has to fill them.
* How do buyers and sellers advertise and find each other, how are types of goods described, and how
  is spam limited?
* How do nodes send notices to each other, including to phones that are offline? Recalls and
  inquiries to possible partners need this (F4 and B1 in [`use-cases.md`](use-cases.md)).
* Which types of identifier are common, what does each refer to, and who publishes the list?
* How are names of businesses collected and compared, and how do phones get the ones that they need?
* How will creating an organization cost money, to limit what bad actors can do?
* Which documents describe goods, which kinds of statement are there, and what is the rule for
  each?
* Which kinds of document need a receipt? Those about goods do not (decision 68).
* How large may a photograph be, and which formats are allowed? Who pays for storing it?
* What does an audit with a large scope cost on a phone?
* Are there cases where custody and ownership must be accepted together?
* What happens when goods are lost or stolen, or a custodian disappears? Nobody is then there to
  offer a transfer.
* Where anyone may make a statement about an object, how can people find the useful statements
  among many false ones?
* An old index entry is still correctly signed. Asking several servers helps a node to notice that
  one of them hides newer entries, such as one that invalidates a key. Is that enough for a node
  that has seen nothing newer itself?
* What decides the order of two events in the histories of different notaries when the times are
  equal or nearly equal?
* Can a history be summarized, so that nodes do not have to read a very long one from the start?
