# Guidance for Consumers of the Core Library

This file describes issues that the core library cannot solve by itself and that must be
dealt with by the software that uses it. Its purpose is to inform the design of that
software.

## Key Labels Are Public
A key pair can have a label, such as `Front office`, to help administrators recognize it.
Labels are part of registration records, which are public and permanent. They cannot be
deleted later.

Consumers of the core library are encouraged to be designed in a way that makes people
who provide key labels aware that the world will be able to see the labels. For example,
a user interface can say so next to the field where a label is entered, and can suggest
labels that do not contain personal information. Documentation should say it too.

## Private Keys Must Be Protected
Whoever has a copy of a private key can sign as its owner. The core library does not store
private keys. Consumers do that by implementing its `KeyStore` trait, and should use the
secure hardware of the device where possible.

The core library can convert a software key to bytes so that it can be saved. Those bytes
are not encrypted. Consumers must encrypt them or put them in the secure storage of the
device. The `MemoryKeyStore` in the core library loses its keys when the program ends, so
it is suitable only for tests and development.

## Recovery Keys Must Be Kept Offline
A recovery key overrides all of an organization's other keys. If it is lost, the
organization cannot recover from the loss of its other keys. If it is stolen, the thief
can take over the organization. Consumers should help people to store it offline, to make
a backup, and to understand why both matter.

## Replacing Administrator Keys
When an administrator replaces a key, such as for a new phone, consumers should add the new
key and retire the old one in the same change. The core library does not let an
administrator retire the last administrator key without adding another.

An administrator can still declare the last key compromised, to stop a thief at once. Until
the recovery key is used to add a new key, the organization then cannot register accounts,
change keys or approve suborganizations. Consumers should warn about this first, and should
do the same before the recovery key is used to invalidate the last administrator key.

## Declaring Keys Compromised
A recovery key can declare all the keys of an identity compromised in one step. This
includes keys that were retired long ago, because a thief may have retired a stolen key to
protect false documents. It also casts doubt on every document that was signed honestly
with those keys.

Consumers should explain this before a person does it. A person who knows which keys were
stolen, and when, can keep more documents valid by listing those keys individually with the
time that the compromise may have begun.

This also applies to keys that were declared compromised before. If they are not listed again
with the same time, every document that was signed with them is put in doubt. Consumers should
fill in the known times for the person.

## Reviewing What a Thief Did
Declaring a key compromised does not undo the registration records that were signed with it.
For example, an account that a thief registered keeps working until its key is invalidated.

The core library's `records_to_review` function lists the records that were signed with an
administrator key after it was compromised. After such a key is declared compromised,
consumers should show this list to the owner, explain what each record did, and offer to
reverse it, such as by invalidating the key of an account or withdrawing the approval of a
suborganization.

## Withdrawing and Restoring Suborganizations
Withdrawing the approval of a suborganization stops all its keys and those of the
suborganizations below it. A parent can restore it with a new approval that names its
current recovery key, which the core library's `recovery_key` function returns.

Restoring a suborganization also makes the documents valid that it signed while its approval
was withdrawn. Consumers should say so before an administrator restores one, and should
explain why the approval was withdrawn if that is known.

## Publishing and Choosing Schemas
Anyone can publish a schema, so two people can publish different schemas with the same name.
The core library checks that a schema is safe to use, but not that it is suitable or that
its author is who a person expects. Consumers should show who published a schema when a
person chooses one.

A published schema cannot be changed. Consumers that publish schemas should first check them
with the core library, whose messages say what an author must correct. They should also make
the earlier versions of a schema available, because a node needs them to use a new version.

A thief with the author's key can publish a new version. Before switching to one, consumers
should check the signer of the schema document. Documents that use an older version are not
affected.

A new version can change the data format from JSON to BSON, or the reverse. Consumers should
look at the format of each document, and not assume that all documents of one record type have
the same one.

## Names Under Another Company's Domain
Some companies sell names under their own domains, such as `uk.com`. The core library treats
such a name as a suborganization, which needs the company's approval. Consumers can suggest
registering a single word, such as `janesbakery`, instead.

## Display Names Are Not Unique
Several businesses can have the same display name, such as "Joan's Bakery". Only the ID, such as
`joansbakery`, is unique. Consumers should always show the ID with the display name. Otherwise,
anyone could pose as a well-known business.

## Unverified Organizations
Anyone can register an unused organization ID. Consumers must clearly show when an
organization has presented no evidence of legitimacy, especially when its ID resembles
a well-known business or DNS domain.

## Pending Registrations
A registration or key change does not take effect until it lands in the history chain, and
it has no effect if a conflicting record lands first. Consumers should show it as pending
until then, and offer to make a change again if it lost a race.

## Timestamps Are Claims
The timestamp in a document is chosen by its signer. Only a notary's receipt gives
independent evidence of when a document existed. Consumers should not present a
document's own timestamp as proven.

## Write Long Numbers as Text
The core library rejects JSON data that contains a number of more than 15 digits, not
counting zeros at the start or the exponent. Many programs, including web browsers, silently
change longer numbers.

* Identifiers such as serial numbers and product codes should always be text, even if they
  contain only digits. This also keeps zeros at the start.
* Tools for writing schemas should suggest text for such fields.
* Results of calculations, such as `0.30000000000000004`, must be rounded before they are put
  in a document.

## Limit the Size of Downloads
The core library limits the size of a document's envelope and of a schema, but not of other
data. Consumers should refuse to download or store documents that are larger than they
expect, before giving them to the core library.

## Labels Can Be Copied
A label on goods that contains the hash of a genuine document can be copied onto
counterfeit goods. The copied label leads to a genuine document, so every check of the
document succeeds. The core library cannot detect this.

Each participant in a supply chain is expected to check the goods while they have physical
possession of them. Consumers should support this by showing what the documents say about
the goods, so that a person can compare it with what is in front of them. They can also
help by giving each item its own document, by recording when an item is sold, and by
warning when the same label appears in unexpected places or after the item was sold.

## Unknown Values Need a Cautious Fallback
Later versions of the core library may add values to types such as `KeyStatus`,
`AlgorithmStatus`, `Outcome` and `Error`. Rust therefore requires a `match` on one of them
to have a fallback for values that it does not list, and does not point out when a new
value is added.

The fallback should take the cautious choice. For example, a key with an unknown status
should not be treated as active, and a document with an unknown check result should not be
shown as checked. Consumers should review their fallbacks when they upgrade the library.

## Entering and Showing IDs
All letters in an ID must currently be lowercase ASCII (`a` to `z`), and the core library
rejects other letters instead of converting them. Consumers should convert the letters `A`
to `Z` to lowercase when a person types an ID.

This restriction is expected to be relaxed in the future, in ways that are not known yet.
Consumers should let the core library decide whether an ID is valid, and should not write
their own rules or assume that stored or displayed IDs contain only ASCII.

Different IDs can still look alike, such as `janesbakery` and `janesbakerv`. Consumers can
help by using a font in which similar characters are easy to tell apart, and by warning
when a new ID resembles one that the person already deals with.

## IDs Are Not Email Addresses
IDs look like email addresses, but mail cannot be expected to reach them. Consumers should
not turn them into email links.

## Include License Notices
Software that contains the core library must include the notice for the Public Suffix List from
`THIRD_PARTY_NOTICES.md`, which says where to get the list and its license. It must also include
the notices of the other packages that are compiled into it. Tools such as `cargo-about` can
collect them.

## Threads With Small Stacks
Data and schemas can be deeply nested, and checking them needs more stack than some threads
have. In a measurement, checking the most deeply nested JSON data needed about 530 KB in a
release build. Debug builds need more, about 2 MB. A thread that runs out of stack crashes the
whole app, so someone could publish a harmful schema and document to cause this.

Consumers should call the core library from threads with a stack of at least 2 MB in release
builds, and 4 MB in debug builds. Threads that Rust creates have 2 MB by default. Other threads
can have much less. On an iPhone, for example, threads other than the main one have 512 KB by
default, so apps for phones should set the size themselves.

## Servers See What a Node Is Interested In
This applies once nodes can fetch selected entries from servers (see
[`storage-architecture.md`](storage-architecture.md)). Documents in supply-link are public, but
what a node asks for is not. A server that sees these requests can learn who its users do business
with, or plan to.

Consumers should tell people about this, and let them choose their servers. The phones of a company
can sync mainly through its own server, so that public servers see only the interests of the whole
company.

Consumers should also show when a node last received new entries. A node that has been offline may
not know that a key was invalidated.
