# Use Cases

* **Date:** 2027-01-01
* **Status:** Draft. It applies the planned design in
  [`storage-architecture.md`](storage-architecture.md) to real situations, to find out what is
  missing. Nothing here is decided, and the documents for goods do not exist yet.

Five use cases are described in full, because most of the others build on them. The rest are short.
Problems have numbers such as P1, and are listed [at the end](#problems-found).

## How Goods Are Identified

| | Example | What can be tracked |
|---|---|---|
| **Unique item** | An oven that was made to order | The item |
| **Serial number** | A mixer, one of thousands of the same model | Each item, and its model |
| **Lot with an identifier** | Flour from lot 4711 | Each part of the lot, with its quantity |
| **No identifier** | Flour from a silo that is refilled | Quantities, and possible sources |

An item with a UUID has one owner and one custodian. This is not enough for a lot, which can have
many owners at the same time.

**Proposal:** what is tracked is a *portion*. It has a UUID, a product, a quantity, one owner and
one custodian. It names its lot if there is one. A unique item or an item with a serial number works
in the same way, but cannot be split.

## The List

| Group | Use cases |
|---|---|
| **A. Joining and leaving** | **A1**, A2, A3, A4 |
| **B. Finding partners** | B1, B2, B3 |
| **C. Selling and delivering** | C1, C2, **C3**, C4, C5, C6, C7 |
| **D. Splitting** | D1, D2, D3 |
| **E. Combining** | **E1**, **E2**, **E3**, E4 |
| **F. Track and trace** | F1, F2, F3, F4 |
| **G. Inventory** | G1, G2, G3, G4, G5, G6 |
| **H. Security** | H1, H2 |

Those in bold are described in full.

## A. Joining and Leaving

### A1. A new business registers
**People:** Jane, who owns a bakery and has a smartphone. A notary.

| Step | What happens | Documents |
|---|---|---|
| 1 | Jane installs an application. It already contains the first schemas and knows some public servers | |
| 2 | She chooses the name `janesbakery`. The application finds no entry for it in the index | |
| 3 | The application creates a recovery key and an administrator key. Jane stores the recovery key away from the phone | |
| 4 | She chooses a notary, and the application signs the registration with the recovery key | `organization_registration` |
| 5 | The notary checks the registration, and adds the name to the index | Receipt, index entry |
| 6 | The notary confirms the name after checking the histories of the other notaries | Second receipt, index entry |
| 7 | Jane adds an identity for daily work, `orders@janesbakery` | `account_registration`, receipt, index entry |
| 8 | She publishes an address and telephone number | Contact information, index entry |

**What works:** every step except the contact information has a record type already.

**Problems:**
* Nothing shows that Jane is entitled to the name. Someone else could register the name of a
  well-known bakery first. (P1)
* The name is pending between steps 5 and 6. Labels that are printed in that time could show a name
  that she then loses. The application should wait.
* Jane has to pay the notary before she has an identity in supply-link. (P2)
* Many people will leave the recovery key on the phone. One theft then takes everything. The
  application has to make the safe way easy.

### A2. A business leaves in an orderly way
Jane retires. She sells her remaining goods, and nobody should send her new offers.

* Her keys can be retired, one identity at a time, so her old signatures stay valid. Nothing says
  that the business is closed, or who can be asked about a recall. (P3)
* Her name should not be given to anyone else. Old documents would otherwise seem to come from the
  new owner.

### A3. A business disappears
A mill goes bankrupt and stops answering. Its keys are still active, and it is still the owner or
custodian of goods.

* Nobody can accept or offer a transfer in its name. An administrator of the bankruptcy may have a
  legal right to do so, but no key. (P4)
* If nobody closes the business, its index entries simply stop changing. Applications should show
  how long ago a business was last active.

### A4. A business is sold or merged
Another company buys the mill. It can keep the name and receive the recovery key, or move everything
to its own organization.

* If the recovery key is handed over, the seller may keep a copy. The buyer must replace it at once.
* If the goods move to another organization, each portion needs its own transfer. Nothing links the
  old organization to its successor. (P3)

## B. Finding Partners

### B1. Finding a supplier
Jane needs organic flour and looks for mills within 100 km.

* This needs a description of products that everyone uses in the same way. (P5)
* It needs a search by type of product and place. The index can only find a known key. (P6)
* Jane does not know these mills. What others say about them can help, but reputation is planned for
  a later release.

### B2. Finding customers
A mill advertises that it sells organic flour. This is the other side of B1, with the same problems.

* Advertisements cost nothing, so there can be too many, or false ones. (P6)

### B3. Finding other partners
Jane looks for a carrier with refrigerated vehicles. The search is for a service and not for a
product, so the description of products is not enough. (P5)

## C. Selling and Delivering

### C1. A unique item
A manufacturer sells an oven that was made to order. The transfers in "Custody and Ownership" in the
storage architecture describe this case completely. The oven is created as an item, and its custody
and ownership move separately.

* After a later resale, anyone who has seen the UUID could publish a false first entry for it. (P7)

### C2. Items with serial numbers
A dealer sells 20 mixers of the same model. The customer's invoice and the type plate show only the
serial number.

* A serial number is unique only for one manufacturer and product. Finding the item from it needs a
  key such as `("serial", manufacturer, product, number)`. (P8)
* Twenty mixers need twenty transfers, unless they are packed together (see E1).

### C3. Part of a lot
**People:** a mill, which has 1,000 kg of flour from lot 4711. Jane, who buys 50 kg. A carrier.

| Step | What happens | Documents |
|---|---|---|
| 1 | The mill describes the lot, and creates portion **M** with 1,000 kg | Lot, portion |
| 2 | The mill takes 50 kg for Jane. Portion **J** is new, and M has 950 kg left | Split |
| 3 | The mill offers the custody of J to the carrier, which accepts at pickup | Offer, acceptance |
| 4 | The mill offers the ownership of J to Jane | Offer |
| 5 | The carrier offers the custody to Jane, who accepts at delivery | Offer, acceptance |
| 6 | Jane checks the flour and accepts the ownership | Acceptance |

**What works:** transfers need no change, because J has one owner and one custodian. The split is in
the histories of both M and J, so it can be followed in both directions. Everyone can check that the
quantities of a split add up.

**Problems:**
* If a split ended M and created two new portions, the sack that stays at the mill would need a new
  label after every sale. It is better if M keeps its UUID and only its quantity changes.
* The order of a split and a transfer matters. Otherwise the mill could offer all of M, and sell a
  part of it at the same time. Both must be in the same history. (P9)
* A carrier may also have to split a portion, for example to use two vehicles. Does it need the
  owner's permission? (P10)
* Steps 2 to 6 create 7 documents and 8 index entries. With about 4.9 KB for each signed document,
  this is about 73 KB for a sack of flour, without any receipts. This is not a reason to change the
  design now, but it should be measured in real use.
* The lot number is unique only for one mill and product, as in C2. (P8)

### C4. Goods without an identifier
A farmer sells tomatoes without a lot number. The portion names no lot, and only the farmer and the
day are known. Everything else works as in C3.

* A recall can only name the farmer and a range of days.

### C5. Delivery without a signal
The carrier arrives at a cellar where neither phone has a connection.

* Jane's phone needs the offers in advance, and the carrier's phone needs its own.
* The phones must exchange signed documents directly. These are too large for one QR code. (P11)
* If the mill aborts an offer while Jane accepts it offline, the abort can win although Jane has the
  flour. This is a known limit of the design.

### C6. Damaged or missing goods, and returns
Jane receives 50 kg, but 10 kg are wet. She accepts the custody and not the ownership.

* She wants to accept 40 kg and return 10 kg. The portion must be split first, but the mill is still
  the owner. (P10)
* A return is a transfer in the other direction, and needs nothing new.
* If a box is missing from a delivery, the carrier and Jane may disagree. The library can show both
  statements, but cannot decide who is right.

### C7. A partner that does not use supply-link
The mill delivers to a shop that does not take part, which sells to a restaurant that does.

* The mill needs a statement such as "handed to someone outside supply-link". Nobody confirms it.
  (P12)
* The restaurant sees the original label. May it continue the history of this portion, although
  nobody offered it a transfer? (P12)

## D. Splitting

### D1. A lot with an identifier
This is step 2 of C3. All parts name the same lot.

### D2. Goods without an identifier
A shop sells a few kilograms from a box of apples. Each customer buys for private use, so the shop
only reduces the quantity of its portion. A portion for each customer would be of no use.

### D3. Mixing lots in a silo
A mill fills a silo with lot 4711 on Monday and with lot 4712 on Tuesday, and takes flour out all
the time.

* What comes out can contain either lot. The mixture is a portion with two sources, and a recall of
  one lot affects everything that was taken out since it went in.
* A silo that is never empty keeps old sources forever. The mill needs a way to say that a lot can
  no longer be in it. (P13)

## E. Combining
These are three different links between goods:

| Link | The parts keep their identity | Custody follows the whole | Ownership follows the whole | It can be undone |
|---|---|---|---|---|
| **Packed in** (E1) | Yes | Yes | No | Yes |
| **Used up in** (E2) | No | | | No |
| **Part of** (E3) | Yes | Yes | Yes | Often |

### E1. All parts keep their identity
**People:** a carrier, which collects 40 boxes from three sellers on one pallet. A warehouse, which
receives it. The pallet belongs to a rental company.

| Step | What happens | Documents |
|---|---|---|
| 1 | The carrier already has the custody of the boxes and the pallet, and packs the boxes | Packing statement with 40 UUIDs, and an entry for each box |
| 2 | The carrier offers the custody of the pallet, and the warehouse accepts | Offer, acceptance |
| 3 | The warehouse unpacks the boxes, and has the custody of each one | Unpacking statement, and an entry for each box |

**What works:** one transfer is enough for 40 boxes. Ownership does not change, and each box keeps
its own.

**Problems:**
* The custodian of a box is found in two steps: the box is on a pallet, and the warehouse has the
  pallet. With pallets in containers on ships, there are more steps. (P14)
* While a box is packed, nobody may transfer its custody by itself. This connects the histories of
  the box and the pallet. (P9)
* The warehouse accepts a pallet without looking into it. If a box is missing, it notices only in
  step 3.
* The history of a pallet that is used for years becomes very long, although nobody needs the old
  part.

### E2. No part keeps its identity
**People:** Jane, who bakes 60 loaves of bread from 30 kg of her flour, and yeast and water.

| Step | What happens | Documents |
|---|---|---|
| 1 | Jane uses 30 kg of portion J. It has 20 kg left | Production statement |
| 2 | She creates portion **B** with 60 loaves of her own lot `0101` | In the same statement |
| 3 | She sells loaves to people who do not use supply-link, and reduces the quantity of B in the evening | Quantity statement |

**What works:** the production statement is in the histories of J and B. It can be followed from the
bread to the flour, and from the flour to the bread.

**Problems:**
* One statement changes several histories: flour, yeast and bread. If another entry wins for the
  flour, such as a sale from Jane's second phone, only a part of the statement is valid. (P9)
* Nobody can check that 30 kg of flour make 60 loaves. Jane could hide a loss, or add flour from
  another source. (P15)
* The water, and perhaps the yeast, has no portion. The statement must be able to name something
  that is not tracked.
* A bakery that works for another company uses flour that it does not own. Who owns the bread? (P10)

### E3. Some parts keep their identity
**People:** a manufacturer, which builds an oven from a motor with a serial number, paint from a lot
with an identifier, and screws without one.

| Step | What happens | Documents |
|---|---|---|
| 1 | The manufacturer builds the oven | Production statement: the motor becomes a part, the paint is used up, and the screws are only described |
| 2 | The oven is sold as in C1. The motor moves with it | Offers, acceptances |

**What works:** this is a mixture of E2 and a new link, "part of". One kind of statement can cover
E2 and E3.

**Problems:**
* The motor has no transfer of its own, so its owner is found through the oven. Its history must not
  seem to end at the manufacturer. (P14)
* A recall of the motor must lead to the present owner of the oven, who may have bought it used.

### E4. Taking apart, or replacing a part
A repair shop replaces the motor. It has the custody of the oven, but does not own it.

* The old motor gets its own owner again: the one who owns the oven at that moment. This can be
  calculated from both histories, but only if their order is known. (P9)
* May the custodian remove a part, or is the owner's permission needed? (P10)

## F. Track and Trace

### F1. Where is my shipment?
Jane wants to know where her flour is. The index leads from the UUID to the present custodian.

* Supply-link knows *who* has it, and not *where* it is. The carrier could make statements about the
  place. These show everyone where valuable goods are. (P16)

### F2. Where did this come from?
A customer scans a loaf. The application follows the links from the bread to the flour, the lot and
the mill.

* Many products have hundreds of sources, and each has its own. An application has to stop
  somewhere, or show one level at a time.
* The answer ends wherever someone does not take part. (P12)

### F3. Who received any of this lot?
The mill finds out that lot 4711 is contaminated, and must reach everyone who has some of it.

* **Good news:** we expected this to be difficult, because documents refer only to older ones. But
  the newest entry of a portion leads to its splits and production statements, which name the new
  portions. The mill can therefore follow the links forward, one portion at a time.
* This needs a start: the first portion or portions of a lot must be found from the lot. (P8)
* It works only if everyone records splits and production. One person who does not ends the search.
  (P12)
* The mill must then reach the owners, who may not look at supply-link for days. Nodes that own an
  affected portion could look for statements about its lot regularly. Notifications are an open
  issue already.
* A false recall could ruin a competitor. Only the producer should be able to make an official one,
  but others need a way to warn people too. (P17)

### F4. Is this item genuine?
A customer scans the label on an expensive mixer before buying it. The index shows who made it, who
owns it and whether it was reported stolen.

* The seller should be the owner. If not, the customer should be careful.
* This proves that the *label* belongs to a genuine item. See H2.

## G. Inventory

### G1. Advertising stock levels
A mill shows what it has for sale. The key could be `("inventory", organization, product, place)`,
and only the organization may replace the entry.

* **Proposal:** a business can advertise an exact quantity, or a rough level such as "in stock" or
  "more than 100".
* Every change creates an entry that is kept. A business with many sales should publish at
  intervals.
* Competitors can see the levels, and old entries stay public. Someone can also add up the portions
  of a business without any advertisement. (P16)
* Two buyers can want the same last item. An advertisement is not a reservation. The sale starts
  with an offer.

### G2. A count finds less than expected
The mill should have 950 kg of portion M, but has only 930 kg. It makes a quantity statement with
the reason "unknown loss".

* Nobody can check the reason. The library can show that quantities changed without a sale, and how
  often. (P15)
* If a warehouse counts goods that belong to others, it finds the loss, but the owner has to agree.
  (P10)

### G3. Spoilage and expiry
Jane throws away 5 kg of flour. This is a quantity statement with another reason. The expiry date
belongs to the lot, so that every portion has it.

### G4. Theft of items with serial numbers
Ten mixers are stolen from the dealer, who reports each one as stolen.

* A later buyer sees the report when scanning the label. The thief cannot make a transfer, because
  the dealer is still the owner.
* If the carrier had the custody, both the owner and the custodian must be able to report it. (P10)
* If the dealer gets them back, the report must be withdrawn, but stay visible.

### G5. Normal loss
Fuel evaporates, and grain dries. The quantity becomes smaller although nothing is wrong. Scales are
not exact either.

* A buyer may measure 49.8 kg instead of 50 kg. Each product needs its own tolerance, or people will
  see warnings all the time. (P15)

### G6. A count finds more than expected
The mill finds 20 kg that nobody recorded.

* If a quantity may simply increase, goods of unknown origin can enter a lot. This is how
  counterfeits would be hidden. (P15)
* **Proposal:** the quantity of a portion can never increase. Found goods become a new portion
  without a known source, which the owner describes.

## H. Security

### H1. A stolen phone with a company's key
A thief takes Jane's phone. She uses her recovery key to declare its keys compromised since the
morning.

* The thief may have sold or given away goods in the meantime. Those statements are now doubtful,
  and so are Jane's own statements from the same day.
* A receipt is the only evidence that a document was signed before the theft. Older statements
  *without* receipts become doubtful too. This helps to decide which documents need one. (P18)

### H2. A copied label
Someone prints 1,000 copies of a genuine label and puts them on counterfeits. Each copy leads to the
same genuine item.

* The library cannot detect this. Hints are one item that is offered by several people, or a seller
  who is not the owner.
* A customer who becomes the recorded owner makes the other copies worthless. This only works for
  items with their own UUID, and not for 60 loaves with the same one.

## Problems Found
Each answer is only a first idea.

| | Problem | Use cases | Possible answer |
|---|---|---|---|
| P1 | Nothing shows that someone is entitled to a name | A1 | Evidence such as the ownership of a DNS name |
| P2 | A new business must pay before it has an identity | A1 | Part of the economic model |
| P3 | A business cannot be closed, and has no successor | A2, A4 | A closing record that can name a successor and a contact for recalls |
| P4 | Nobody can act for a business that disappeared | A3 | Open. Giving someone else this power is a risk |
| P5 | Products and services are not described | B1, B3 | A record for each product by its maker, with common product codes. Services separately |
| P6 | The index finds only known keys | B1, B2 | Search services, as part of discovery |
| P7 | Anyone can publish a false first entry for a UUID that they have seen | C1 | The first entry needs a receipt, or the UUID is calculated from the document that creates the item |
| P8 | Serial numbers and lots cannot be found | C2, C3, F3 | Keys that contain the manufacturer, the product and the number |
| P9 | Statements that affect several histories can be valid only in part | C3, E1, E2, E4 | One history for everything that changes the quantity, custody or ownership of an item. Rules for statements about several items are needed |
| P10 | It is unclear what a custodian may do without the owner | C3, C6, E2, E4, G2, G4 | A rule for each kind of statement, and a way for an owner to give permission |
| P11 | Phones must exchange documents without a connection | C5 | A direct connection, such as Bluetooth. This may belong in the applications |
| P12 | Partners that do not take part leave gaps | C7, F2, F3 | A statement for goods that leave supply-link, and a new portion that refers to the old one when they come back |
| P13 | A mixture keeps old sources forever | D3 | A statement by the owner that a source is used up |
| P14 | The owner or custodian of a part is found through the whole | E1, E3 | The library follows the links, up to a limit |
| P15 | Quantities cannot be checked against reality | E2, G2, G5, G6 | Show differences and reasons, but do not judge them. Never allow an increase |
| P16 | Places and stock levels are public | F1, G1 | Parties publish less detail, or encrypt it |
| P17 | A false recall can do harm | F3 | Show recalls by the producer separately from warnings by others |
| P18 | A statement without a receipt is doubtful after a theft | H1 | Receipts for statements that change the ownership, and perhaps the custody |

The most important ones are P8, P9 and P10, because they affect how goods are stored and who may
change them. P5 comes before P8, because a product must be identified first.

## Not Covered
Services, rentals and payments are not covered, because supply-link starts with tracking tangible
goods. The EPCIS standard by GS1 describes similar events. We should compare it with this document
before we design the documents for goods.
