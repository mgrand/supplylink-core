# Registration Records

These are the records that the core library uses to register organizations, identities
and key pairs. The exact form of each is given by its schema in `schemas/source`.

Each record is the JSON data of a signed document (decision 17). The document's
envelope already gives the record type, the signer, the signing key and the time, so
records do not repeat them.

## Common Rules

* A **hash** is text such as `sha-384:cb00…`. It refers to a document or a public key. The
  hash of a public key covers the name of its algorithm, a `:` and the raw bytes of the
  key.
* A **public key** is an object with `algorithm`, such as `ml-dsa-65`, and
  `public_key`, the raw key in unpadded base64url. Except for recovery keys, it may also
  have a `label` of 1 to 64 characters.
* `previous` is the hash of the organization's previous record. An organization's
  records therefore form a single history that starts with its registration. If two
  administrators make changes at the same time, the first to land in the history chain
  takes effect, and the other must be made again. A record that is signed with the
  recovery key may instead refer to any earlier record of the organization.
* A record with an unknown field is rejected, so that a notary never confirms something
  it does not understand.
* Records, including labels, are public and permanent.

## `organization_registration`

Registers an organization or suborganization. The signer is its `admin` identity, and
the document is signed with the recovery key.

| Field | Required | Value |
|---|---|---|
| `organization` | Yes | The ID of the organization, such as `janesbakery` |
| `recovery_key` | Yes | The recovery public key, which must be the one that signed this document |
| `admin_key` | Yes | The first administrator public key |
| `parent_approval` | For suborganizations only | Hash of the parent's `suborganization_approval` |

## `suborganization_approval`

Made before the suborganization's registration, which refers to it. Signed by the
parent's administrator.

Only two kinds of suborganization are supported for now (decision 64): those of `notary`, and IDs
directly under a domain whose owner gives out names, such as `janesbakery.uk.com`.

A new approval replaces any earlier one for the same ID, so only the latest can be used.

If the suborganization is already registered, an approval is accepted only after an earlier
one was withdrawn. It then restores the suborganization, with its keys and history.

| Field | Required | Value |
|---|---|---|
| `organization` | Yes | The ID of the suborganization, such as `janesbakery.uk.com` |
| `recovery_key` | Yes | Hash of the recovery key that the suborganization will use, or of its current one if it is already registered |
| `previous` | Yes | The parent organization's previous record |

## `suborganization_withdrawal`

Withdraws an approval. Signed by the parent's administrator or recovery key. A new
`suborganization_approval` can restore the suborganization.

| Field | Required | Value |
|---|---|---|
| `approval` | Yes | Hash of the approval that is withdrawn |
| `previous` | Yes | The parent organization's previous record |

## `account_registration`

Adds an identity to an organization. Signed by the organization's administrator. A
notary is registered with this record, as an account of `notary` or one of its
suborganizations.

| Field | Required | Value |
|---|---|---|
| `id` | Yes | The new ID, such as `orders@janesbakery` |
| `key` | Yes | The identity's public key |
| `previous` | Yes | The organization's previous record |

## `key_change`

Adds and invalidates key pairs of one identity in a single step. Signed by the
organization's administrator or recovery key. Afterward, an identity other than an `admin`
must not have more than one active key pair.

A change is rejected if it has no effect, if `invalidate` lists the same key pair twice, or if
`invalidate` lists a key pair as retired while `invalidate_all` is `compromised`.

A key pair that is already compromised can be given an earlier `since`, but not a later one.
The same `since` is allowed only when `invalidate_all` is `compromised`. It then keeps the key
pair from being declared compromised from the beginning.

A change to the `admin` identity that is signed by an administrator is also rejected if it
retires a key pair and leaves no active one. An administrator can leave no active key pair only
by declaring every remaining one compromised. The recovery key does not have this limit.

| Field | Required | Value |
|---|---|---|
| `id` | Yes | The identity whose key pairs change |
| `add` | No | List of new public keys |
| `invalidate` | No | List of objects with `key` (hash), `status` (`retired` or `compromised`) and, for a compromised key, `since` (when the compromise may have begun) |
| `invalidate_all` | No | `retired` or `compromised`. Allowed only with the recovery key. `retired` applies to the identity's active key pairs. `compromised` applies to all its earlier key pairs, including those that are already invalidated, except any that `invalidate` lists as compromised in the same record. |
| `previous` | Yes | The organization's previous record |

A retired key pair can later be marked compromised, and the start of a compromise can be
made earlier. Neither can be reversed, and the start cannot be made later.

Records that took effect stay in effect if the key that signed them is later marked
compromised.

## `recovery_key_change`

Replaces the recovery key. Signed with the current recovery key.

| Field | Required | Value |
|---|---|---|
| `recovery_key` | Yes | The new recovery public key |
| `previous` | Yes | The organization's previous record |

## `receipt`

Issued by a notary.

| Field | Required | Value |
|---|---|---|
| `document` | Yes | Hash of the document that was received |
| `received` | Yes | When the notary received it |
| `confirms` | Yes | `registration` if the notary checked the document against all the registration rules, or `time` if it confirms only when the document was received |
| `previous_receipt` | Except in the first receipt of the history chain | Hash of the previous receipt in the history chain, whichever notary issued it, so that a notary cannot insert a backdated receipt later without being detected |

## The First Notary

No notary exists to issue a receipt for the first notary's own registration. The record
that directly follows the registration of the `notary` organization is therefore accepted
without a receipt. It must be an `account_registration`.
