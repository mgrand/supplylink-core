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

## Declaring Keys Compromised
A recovery key can declare all the keys of an identity compromised in one step. This
includes keys that were retired long ago, because a thief may have retired a stolen key to
protect false documents. It also casts doubt on every document that was signed honestly
with those keys.

Consumers should explain this before a person does it. A person who knows which keys were
stolen, and when, can keep more documents valid by listing those keys individually with the
time that the compromise may have begun.

## Unverified Organizations
Anyone can register an unused organization name. Consumers must clearly show when an
organization has presented no evidence of legitimacy, especially when its name resembles
a well-known business or DNS domain.

## Pending Registrations
A registration or key change does not take effect until it lands in the history chain, and
it has no effect if a conflicting record lands first. Consumers should show it as pending
until then, and offer to make a change again if it lost a race.

## Timestamps Are Claims
The timestamp in a document is chosen by its signer. Only a notary's receipt gives
independent evidence of when a document existed. Consumers should not present a
document's own timestamp as proven.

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
