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
Whoever has a copy of a private key can sign as its owner. The core library does not yet
store private keys. Consumers need to keep them safe, using the secure hardware of the
device where possible.

## Recovery Keys Must Be Kept Offline
A recovery key overrides all of an organization's other keys. If it is lost, the
organization cannot recover from the loss of its other keys. If it is stolen, the thief
can take over the organization. Consumers should help people to store it offline, to make
a backup, and to understand why both matter.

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

## IDs Are Not Email Addresses
IDs look like email addresses, but mail cannot be expected to reach them. Consumers should
not turn them into email links.
