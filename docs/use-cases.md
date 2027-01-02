# Use Cases

* **Date:** 2027-01-01
* **Status:** Draft. It applies the planned design in
  [`storage-architecture.md`](storage-architecture.md) to real situations, to find out what is
  missing. What is decided is in decisions 61 to 71 in
  [`architecture-decisions.md`](architecture-decisions.md). The documents for goods do not exist
  yet.

Nine use cases are described in full, and the rest are short.
Problems have numbers such as P1, and are listed [at the end](#problems-found).

## How Goods Are Identified
Most businesses already have identifiers for their goods. Many need context to be unique. An
identifier is stored as a type and a plain string, and the context is in other fields of the
document (decision 65):

| | Example | Found by | What can be tracked |
|---|---|---|---|
| **Serial number** | A mixer, one of thousands | Manufacturer, model and serial number | Each item, and its model |
| **Unique item** | An oven that was made to order | The maker's own number, or a UUID from supply-link | The item |
| **Lot with an identifier** | Flour from lot 4711 | Producer, product and lot number | Each part of the lot, with its quantity |
| **No identifier** | Flour from a silo that is refilled | The documents of the delivery | Quantities, and possible sources |
| **Logistic unit** | A pallet load | The SSCC on its label | The unit and everything inside |

A lot can have many owners at the same time. What is tracked is therefore a *portion*: a product, a
quantity, one owner and one custodian. It names its lot, or several lots that it may come from.

Sacks of flour from the same batch normally have no identifiers of their own, so they are fungible.
Sacks from different batches may also be mixed in the mill or a warehouse. Often, the best possible
answer is that a sack came from one of the batches of a certain day or of several days.

## The List

| Group | Use cases |
|---|---|
| **A. Joining and leaving** | **A1**, A2, A3, A4, A5 |
| **B. Finding partners** | **B1**, B2, B3 |
| **C. Selling and delivering** | C1, C2, **C3**, C4, C5, C6, C7, **C8** |
| **D. Splitting** | D1, D2, D3 |
| **E. Combining** | **E1**, **E2**, **E3**, E4 |
| **F. Track and trace** | F1, F2, **F3**, **F4**, F5, F6, F7 |
| **G. Inventory** | G1, G2, G3, G4, G5, G6 |
| **H. Security** | H1, H2 |

Those in bold are described in full.

## A. Joining and Leaving

### A1. A new business registers
**People:** Jane, who owns a bakery and has a smartphone. A notary.

| Step | What happens | Documents |
|---|---|---|
| 1 | Jane installs an application. It already contains the first schemas and knows some public servers | |
| 2 | She chooses the ID `janesbakery` and the display name "Jane's Bakery". The application finds no entry for it in the index | |
| 3 | The application creates a recovery key and an administrator key. Jane stores the recovery key away from the phone | |
| 4 | She chooses a notary, and the application signs the registration with the recovery key | `organization_registration` |
| 5 | The notary checks the registration, and adds the ID to the index | Receipt, index entry |
| 6 | The notary confirms the ID after checking the histories of the other notaries | Second receipt, index entry |
| 7 | Jane adds an identity for daily work, `orders@janesbakery` | `account_registration`, receipt, index entry |
| 8 | She publishes her display name, address and telephone number | Contact information, index entry |

**What works:** every step except the contact information has a record type already.

**Problems:**
* Several businesses can have the same display name, such as Jane's Bakery. Only the ID
  `janesbakery` is unique. People need the place or type of business to tell them apart. (P1)
* Nothing shows that Jane is entitled to the ID. Someone else could be the first to take the ID that
  people expect from a well-known bakery. (P1)
* The ID is pending between steps 5 and 6. Labels that are printed in that time could show an ID
  that she then loses. The application should wait.
* Jane has to pay the notary before she has an identity in supply-link. (P2)
* The name of Jane's bakery may already be in documents of its suppliers. The application shows her
  similar names, and she can claim them (decision 66). Others can claim the same name, so this
  proves nothing. (P1)
* Many people will leave the recovery key on the phone. One theft then takes everything. The
  application has to make the safe way easy.

### A2. A business leaves supply-link
Jane retires. She signs a separation record with her recovery key.

* The record marks her registration, and retires all her keys. Old signatures stay valid. (P3)
* This is permanent. If she opens a bakery again, she starts anew with another identity.
* The application should show her unfinished business first (A5). It does not prevent her from
  leaving, and is not the concern of supply-link.

### A3. A business disappears
A mill goes bankrupt and stops answering. Its keys are still active, and it is still the owner or
custodian of goods.

* Supply-link does nothing about this. The business and its partners must solve it themselves. (P4)
* Applications can show how long ago a business was last active.

### A4. A business is sold or merged
Another company buys the mill. It can take over the identity and receive the recovery key, or move
the goods to its own organization.

* If the recovery key is handed over, the seller may keep a copy. The buyer must replace it at once.
* If the goods move to another organization, this needs normal transfers of ownership. One transfer
  is enough for everything in one logistic unit.

### A5. What business is unfinished?
The mill wants to know what it still has to do, for example before it leaves supply-link.

* The library lists open offers from and to the mill, goods that it owns or has in its custody, and
  reports of losses that wait for an answer.
* This needs a search by party. It is a rare request and may be slow. (P19)

## B. Finding Partners

The answers in this group are proposals. Nothing about finding partners is decided yet, except that
buyers and sellers can advertise themselves and discover each other.

### B1. Finding a supplier
**People:** Jane, who needs organic flour from a mill within 100 km. A mill that she does not know.

| Step | What happens | Documents |
|---|---|---|
| 1 | The mill advertises organic flour, with a description, categories, the area that it delivers to, and a date when the advertisement ends | Advertisement, index entry |
| 2 | Jane searches for a category and a place | |
| 3 | Servers return the advertisements that fit, and Jane's application checks the signatures | |
| 4 | The application shows facts about each mill, such as how long it has been registered and how many transfers others have accepted from it. Jane can audit its goods (F6) | |
| 5 | Jane contacts the mill | Inquiry, or a telephone call |
| 6 | They agree, and the mill delivers as in C3 | |

Jane can also find a mill without any advertisement. If she likes the bread of another bakery, its
history may show where the flour came from. Some businesses will therefore not share their
suppliers, which is their choice.

**What works:** advertisements are signed documents like all others. Only the mill can replace its
own.

**Problems:**
* Everyone must describe products in the same way. Several classifications exist, and no single one
  will suit everyone. A category can be stored like an identifier: the name of the classification
  and a code as plain text. An advertisement can have several. (P5)
* The index finds only known keys. A search by category and place needs another secondary index on
  the servers. (P6)
* Advertisements cost nothing, so there can be too many, or false ones. A date when each ends
  removes old ones. Servers can limit how many they keep for each business, and applications can
  filter. (P6)
* A search for words in the description is much harder than one for a category, especially in
  several languages. It could be left to separate search services. (P6)
* Servers see what Jane searches for.
* An inquiry needs a way to reach the mill, as does a recall notice. (P24)
* Nothing shows that "organic" is true. A certificate would be a statement by another business about
  the mill. (P25)

### B2. Finding customers
A mill looks for bakeries. It can advertise as in B1. Jane can also advertise that she is *looking
for* flour, and the mill searches for that. The same kind of document serves both, and says whether
something is offered or wanted.

* Mills could send inquiries to every bakery that they find. Applications need a way to limit
  unwanted messages. (P24)

### B3. Finding other partners
Jane looks for a carrier with refrigerated vehicles. The same kind of document works, if the
classification includes services. (P5)

* The area matters more than for goods: where the carrier collects, and where it delivers.

## C. Selling and Delivering

### C1. A unique item
A manufacturer sells an oven that was made to order. The transfers in "Custody and Ownership" in the
storage architecture describe this case completely. The oven is created as an item, and its custody
and ownership move separately.

* The oven has one history, which is identified by the document that created it. Someone else can
  create another item with the same number, but it has its own history. The library shows who made
  each. (P7)

### C2. Items with serial numbers
A dealer sells 20 mixers of the same model. The type plate of each shows the manufacturer, the model
and the serial number, which together identify it.

* People write identifiers in different ways. The search ignores the case of letters, spaces and
  punctuation. (P8)
* Two manufacturers can use the same serial number. The search finds both mixers, and the
  manufacturer and model show which is the right one. (P8)
* The dealer enters the name of the manufacturer, and the application suggests names that it has
  seen in other documents.
* The manufacturer may not use supply-link. The dealer then creates the items, and the library
  records that the dealer did it. It does not check where a serial number comes from.
* Twenty mixers need twenty transfers, unless they are packed in one logistic unit (see E1).

### C3. Part of a lot
**People:** a mill, which has 1,000 kg of flour from lot 4711. Jane, who buys 50 kg. A carrier.

| Step | What happens | Documents |
|---|---|---|
| 1 | The mill describes the lot, and creates portion **M** with 1,000 kg | Lot, portion |
| 2 | The mill takes 50 kg for Jane. Portion **J** is new, and the rest stays in M | Split |
| 3 | The mill offers the custody of J to the carrier, which accepts at pickup | Offer, acceptance |
| 4 | The mill offers the ownership of J to Jane | Offer |
| 5 | The carrier offers the custody to Jane, who accepts at delivery | Offer, acceptance |
| 6 | Jane checks the flour and accepts the ownership | Acceptance |

**What works:** transfers need no change, because J has one owner and one custodian. The split is in
the histories of both M and J, so it can be followed in both directions. An audit finds a
split whose quantities do not add up (F6).

**Problems:**
* The sacks have no identifiers of their own. When the flour arrives, Jane finds the portion through
  the offers that name her, or through the packing slip.
* If a split ended M and created two new portions, the history of what stays at the mill would start
  again after every sale. It is better if M continues.
* The mill may not know exactly which batch the sacks came from. Portion J then lists all the
  possible ones.
* If the mill offers all of M and sells a part of it at the same time, both statements are kept, and
  the library shows the contradiction. (P9)
* The split is a fact, but the 1,000 kg are an assertion of the mill.
* A carrier that wants to split a portion, for example to use two vehicles, needs the owner's
  permission. The owner can give it in advance. (P10)
* Steps 2 to 6 create 7 documents and 8 index entries. With about 4.9 KB for each signed document,
  this is about 73 KB for a sack of flour, without any receipts. This is not a reason to change the
  design now, but it should be measured in real use.
* Other mills can use the same lot number. The mill and the product must be in the document too.
  (P8)

### C4. Goods without an identifier
A farmer sells tomatoes without a lot number. The portion names no lot, and only the farmer and the
day are known. A PLU code says what kind of tomatoes they are. Where there is no code either, a
description and a category have to be enough. Everything else works as in C3.

* A recall can only name the farmer and a range of days.

### C5. Delivery without a signal
The carrier arrives at a cellar where neither phone has a connection.

* Jane's phone needs the offers in advance, and the carrier's phone needs its own.
* The phones must exchange signed documents directly. These are too large for one QR code. (P11)
* If the mill aborts an offer while Jane accepts it offline, the abort can win although Jane has the
  flour. This is a known limit of the design.

### C6. Damaged or missing goods, and returns
Jane receives 50 kg, but 10 kg are wet. She accepts the custody and declines the ownership, with a
comment and a photograph of the wet sacks.

* She wants to accept 40 kg and return 10 kg. The portion must be split first, which needs the
  permission of the mill, because it is still the owner. (P10)
* As the custodian, Jane may report the damage without asking. (P10)
* A return is a transfer in the other direction, and needs nothing new.
* If a box is missing from a delivery, the carrier and Jane may disagree. The library can show both
  statements, but cannot decide who is right.

### C7. A partner that does not use supply-link
The mill delivers to a shop that does not take part, which sells to a restaurant that does.

* Nobody has to share information. A business that takes part can also keep a transfer to itself.
  The next buyer then sees an owner who is not the seller, and has to ask. (P12)
* The mill can record that the flour left supply-link. Nobody confirms this. (P12)
* The restaurant starts a new history for flour that came from outside. If it recognizes the
  original label, it can refer to the older history. Applications show this as a gap. (P12)

### C8. The recipient does not respond
**People:** the mill, the carrier and Jane, as in C3. Jane neither acknowledges the delivery nor
accepts the transfers.

| Step | What happens | Documents |
|---|---|---|
| 1 | The mill offers Jane the ownership of portion J, and the carrier has the custody | Offer |
| 2 | The carrier delivers the flour, and offers Jane the custody | Offer |
| 3 | Jane does nothing | |

The records look the same in all of these cases, unless Jane declines:

| What really happened | What may follow |
|---|---|
| Jane was busy, or forgot | She accepts later |
| Jane does not use supply-link, or has stopped using it | She never accepts |
| Jane refuses the flour because it is wet | She should decline, with a comment and a photograph. The carrier takes it back, or there is a dispute |
| The flour was left with a neighbor, or at the wrong address | The carrier looks for it |
| The carrier never delivered it | Jane should decline, and say so in the comment |

**What works:** nothing false is recorded as a fact. The mill is still the owner and the carrier is
still the custodian, because no transfer was accepted. Both offers stay open, and everyone who can
see them can also see how old they are.

**Problems:**
* If Jane refuses the flour, she can decline the transfers, so a refusal does not have to look like
  silence. Silence itself has no explanation. (P20)
* The carrier is still shown as the custodian, next to an offer that Jane has not answered. This
  protects everyone else, because a carrier cannot get rid of its responsibility for lost goods by
  itself. (P20)
* Whether silence counts as acceptance depends on the contract and the law. The library does not
  decide this.
* Jane may accept a week later. She can say in the comment when she received the flour.
* Jane may accept the custody and never answer the offer of ownership. The mill then stays the owner
  of flour that was eaten long ago. An audit finds the open offer.
* Jane may bake with flour that she never accepted. Her production statement is recorded, and an
  audit finds that it does not fit the history. Her customers then see a gap in the record of their
  bread, which is a good reason for her to accept transfers. (P21)
* If the mill aborts its offer because it heard nothing, Jane can no longer accept. The mill has to
  make a new offer.
* If a warehouse does not respond for a whole pallet, this affects every box on it. According to
  the records, the warehouse does not hold any of them, so it cannot pass them on. (P14)

## D. Splitting

### D1. A lot with an identifier
This is step 2 of C3. All parts name the same lot.

### D2. Goods without an identifier
A shop sells a few kilograms from a box of apples. Each customer buys for private use, so the shop
only records how much it sold. A portion for each customer would be of no use.

### D3. Mixing lots
A mill fills a silo with lot 4711 on Monday and with lot 4712 on Tuesday, and takes flour out all
the time. Sacks from different lots can also be mixed in a warehouse.

* What comes out can contain either lot. It is a portion that lists both as possible sources. A
  recall of one lot then says that the portion *may* contain it.
* A silo that is never empty seems to keep old sources forever. The mill can record the result of an
  inventory count, such as that nothing of lot 4711 is left. The application interprets this. (P13)

## E. Combining
Goods are combined in two ways: they are packed together, or they are used in production.

Production has two common kinds. *Discrete manufacturing* assembles parts from a bill of materials,
and can often be undone. *Process manufacturing* combines ingredients by a formula or recipe, and
cannot be undone. This is not precise enough here: turning a steel bar into a shaft is discrete
manufacturing, but the bar no longer exists afterward. What matters is what happens to each input:

| Input | Example | Afterward |
|---|---|---|
| **Component with its own identifier** | A part with a serial number | Keeps its identity |
| **Component that is identified by its place** | The only rotor in a motor | Is known as the rotor of this motor while it is installed |
| **Material** | Flour, paint, or one of 12 equal bolts | Loses its identity. Only its source and quantity are known |
| **Consumable** | Oil that cools and lubricates a cutting tool | Is used up, and is not part of the product |

A change in which the inputs no longer exist and the output is something new is called a
*transformation*, as in the EPCIS standard. Consumables should be recorded too, because contaminated
oil can also be the reason for a recall.

| Link | The parts keep their identity | Custody follows the whole | Ownership follows the whole | It can be undone |
|---|---|---|---|---|
| **Packed in** (E1) | Yes | Yes | No | Yes |
| **Used up in** (E2) | No | | | No |
| **Component of** (E3) | Yes | Yes | Yes | Often |

### E1. All parts keep their identity: logistic units
**People:** a carrier, which collects 40 boxes from three sellers on one pallet. A warehouse, which
receives it. The pallet belongs to a rental company.

| Step | What happens | Documents |
|---|---|---|
| 1 | The carrier already has the custody of the boxes and the pallet, and packs the boxes | Packing statement that lists the 40 boxes, and an entry for each box |
| 2 | The carrier offers the custody of the pallet, and the warehouse accepts | Offer, acceptance |
| 3 | The warehouse unpacks the boxes, and has the custody of each one | Unpacking statement, and an entry for each box |

**What works:** one transfer is enough for 40 boxes. Ownership does not change, and each box keeps
its own.

**Problems:**
* Logistic units can be nested: items in cases, cases in pallet loads, pallet loads in containers,
  and containers on a train. The custodian of a box is the custodian of the outermost one. (P14)
* Only the outermost logistic unit can change its custody. A box must be unpacked first. This
  connects the histories of the box and the pallet. (P9)
* Ownership can change at every level and at any time. If a box and the whole pallet load are sold
  at the same moment, only the sale with the earlier receipt covers the box. (P9)
* One offer can cover the whole pallet load, but only what the seller owns in it at that moment.
* The warehouse accepts a pallet without looking into it. If a box is missing, it notices only in
  step 3.
* The history of a pallet that is used for years becomes very long, although nobody needs the old
  part.

### E2. No part keeps its identity
**People:** Jane, who bakes 60 loaves of bread from 30 kg of her flour, and yeast and water.

| Step | What happens | Documents |
|---|---|---|
| 1 | Jane uses 30 kg of portion J | Production statement |
| 2 | She creates portion **B** with 60 loaves of her own lot `0101` | In the same statement |
| 3 | She sells loaves to people who do not use supply-link, and records in the evening how many | Quantity statement |

**What works:** the production statement is in the histories of J and B. It can be followed from the
bread to the flour, and from the flour to the bread.

**Problems:**
* One statement changes several histories: flour, yeast and bread. If Jane's second phone sells some
  of the flour at the same time, both statements are recorded. If there was not enough for both, an
  audit finds this. (P9)
* Nobody can check that 30 kg of flour make 60 loaves. Jane could hide a loss, or add flour from
  another source. (P15)
* The water, and perhaps the yeast, has no portion. The statement must be able to name something
  that is not tracked.
* A bakery that works for another company uses flour that it does not own. It needs the owner's
  permission, which can be given in advance. Who owns the bread? The permission should say so. (P10)

### E3. Some parts keep their identity
**People:** a manufacturer, which builds a motor and installs it in an oven.

| Input of the motor | Kind |
|---|---|
| The speed controller, with a serial number | Component with its own identifier |
| The rotor, of which there is only one | Component that is identified by its place |
| 12 equal bolts, and paint from a lot | Material |
| Oil for the cutting tools | Consumable |

| Step | What happens | Documents |
|---|---|---|
| 1 | The manufacturer builds the motor, which gets a serial number | Production statement |
| 2 | It installs the motor in an oven | Production statement, in which the motor is a component |
| 3 | The oven is sold as in C1. The motor and its components move with it | Offers, acceptances |

**What works:** one kind of statement covers E2 and E3, because each input has its own kind.

**Problems:**
* The motor has no transfer of its own, so its owner is found through the oven. Its history must not
  seem to end at the manufacturer. (P14)
* A recall of the motor must lead to the present owner of the oven, who may have bought it used.
  (P14)
* When the rotor is taken out, it loses its identity, unless someone records where it came
  from.

### E4. Taking apart, or replacing a part
A repair shop replaces the motor. It has the custody of the oven, but does not own it.

* The old motor gets its own owner again: the one who owns the oven at that moment. This can be
  calculated from both histories, but only if their order is known. (P9)
* The shop needs the owner's permission to replace a part. The owner can give it with the order for
  the repair. (P10)

## F. Track and Trace

### F1. Where is my shipment?
Jane wants to know where her flour is. The index leads to the present custodian.

* Supply-link knows *who* has it, and not *where* it is. The carrier could make statements about the
  place, but they do not have to. These would show everyone where valuable goods are. (P16)

### F2. Where did this come from?
A customer scans a loaf. The application follows the links from the bread to the flour, the lot and
the mill.

* Many products have hundreds of sources, and each has its own. An application has to stop
  somewhere, or show one level at a time.
* The answer ends wherever someone does not take part. (P12)

### F3. Recall, part one: what is the common source?
**People:** an investigator. Three people became ill after eating spinach from three shops.

| Step | What happens | Documents |
|---|---|---|
| 1 | The investigator enters what is known of each case: the lot number on a bag, or the shop and the day | |
| 2 | The library finds the portions that fit. If only the shop and the day are known, there can be several | |
| 3 | It follows each portion back through its owners, custodians, splits, production and logistic units | |
| 4 | It compares the results, and lists what they have in common, and for how many of the cases | |
| 5 | The investigator judges the list, adds more cases, or visits the places | |

For example:

| In common | Cases |
|---|---|
| Lot 88 of a farm | 1 of 3 |
| The custody of the warehouse `hall7@coldstore`, between Monday and Wednesday | 3 of 3 |
| The custody of a carrier, on different days | 3 of 3 |

The warehouse is the best place to look first, although the spinach came from different farms. The
library only counts. It does not say what the cause is.

**What works:** the history already contains every step, so nobody has to ask each company for its
records.

**Problems:**
* The custodian of a large warehouse company does not show *which* warehouse it was. Statements
  about the place are optional. A company can use one identity for each site, such as
  `hall7@coldstore`, which needs nothing new. (P19)
* A large distributor appears in nearly every history. It helps to compare with spinach that made
  nobody ill. The investigator can do this with the same search.
* The people who became ill probably do not use supply-link. The search starts from their sales
  slips or from the shops. (P12)
* A mixture has several possible sources, so the result is a list of suspects and not proof. More
  cases make the list shorter. (P13)
* The search itself should stay private. Servers see what someone asks for, and a rumor could harm
  an innocent company. (P17)

### F4. Recall, part two: where did it go?
**People:** the mill, which finds out that lot 4711 is contaminated. Jane, who baked bread with it.
A shop, which bought the bread.

| Step | What happens | Documents |
|---|---|---|
| 1 | The mill publishes a recall of lot 4711, with the reason and what to do | Recall |
| 2 | The library finds the portions that name this lot, and follows them forward through splits, production and packing | |
| 3 | It lists the affected goods with their present owner and custodian. Each is *certain*, or *possible* if it has several sources | |
| 4 | The owners and custodians learn of the recall | |
| 5 | Jane destroys 20 kg of flour, and says that this is because of the recall | Quantity statement that refers to the recall |
| 6 | The shop removes the bread, and does the same | The same |
| 7 | The mill sees who has responded, and telephones the others | |

**What works:** the newest entry of a portion leads to its splits and production statements, which
name the new portions. The search can therefore go forward, one portion at a time.

**Problems:**
* The bread has Jane's own lot number `0101`, and the shop sees nothing that mentions lot 4711. The
  shop's application can trace its goods back and search for recalls. The mill's application can
  also send notices to everyone that the goods can be traced to. Each application decides when to do
  this. (P23)
* A notice must reach phones that are not used for days. (P24)
* The search for a lot, or for a custodian and a time, needs secondary indexes. Recalls are not
  common, so it may be slow. (P19)
* The search stops where someone did not record a split or production, or where goods left
  supply-link. The result must show these places, because people have to continue there. (P12)
* Everything from a silo that is never empty is *possible*. The library also returns the inventory
  counts, so that the application can rule out some of it. (P13)
* Anyone can publish a recall, even a false one to ruin a competitor. Applications decide whether it
  is credible. The library can tell them how the signer is related to the goods: the producer, an
  earlier or present owner or custodian, or nobody who ever had them. (P17)
* A public authority may order a recall without ever having had the goods. Nothing shows that an
  identity belongs to an authority. (P25)
* If the mill was wrong, it withdraws the recall. Both stay visible.

### Tracing in Several Use Cases
F2, F3, F4, F6 and F7 all follow the links between goods:

| Use case | Direction | What is done with the result |
|---|---|---|
| F2 Where did this come from? | Backward | It is shown |
| F3 Common source | Backward, for several goods | The results are compared |
| F4 Where did it go? | Forward | The present owners and custodians are listed |
| F6 and F7 Audits | Backward | It is checked for discrepancies and gaps |

Every trace needs the goods to start from, and limits such as a period or a number of steps. It
always reports where it stopped, and why. Whether there is one operation or one for each direction
is open, and depends on how many parameters apply to only one of them.

### F5. Is this item genuine?
A customer scans the label on an expensive mixer before buying it. The index shows who made it, who
owns it and whether it was reported stolen.

* The seller should be the owner. If not, the customer should be careful.
* This proves that the *label* belongs to a genuine item. See H2. The customer must compare the
  mixer with its documents.

### F6. A customer audits goods
A restaurant wants to know whether it can trust a new supplier of flour. It asks for an audit of a
portion that the supplier offers.

* The library follows the history back through every owner, custodian, split and production, and
  lists discrepancies and gaps. The storage architecture has a [table of
  findings](storage-architecture.md#audits).
* The report must also say what it could not check, such as documents that nobody could provide.
  Otherwise an incomplete history looks like a clean one. (P22)
* A history without findings does not prove that the goods are good. It shows only that the records
  are consistent.
* The history of bread or of a motor has many branches. The application must be able to say how far
  the audit goes. (P22)
* The restaurant wants to trust the supplier, and not only one portion. An audit of all the recent
  goods of the supplier would say more, but is a larger search. (P19)

### F7. A business audits itself
Jane asks for an audit of everything that her bakery recorded last month. She wants to find mistakes
before her customers do.

| The audit finds | What Jane can do |
|---|---|
| A delivery that she never accepted | Accept it now, and say in the comment when it arrived |
| Bread from flour that she did not own yet | Accept the transfer of the flour. The order stays visible |
| 60 kg used from a portion of 50 kg | Correct the statement with the wrong number |
| An offer to a shop that did not answer | Ask the shop, or abort the offer |

* This needs a search by party and time. It may be slow, and her own nodes have the documents. (P19)
* The library can find only contradictions between records. If nothing was recorded about some
  flour, the audit cannot notice it. Jane can compare the records with her own accounts.
* Nothing is erased, so customers can see that something was corrected, and when.

## G. Inventory

### G1. Advertising stock levels
Supply-link makes it possible to share stock levels, but nobody has to. It can be an advantage, for
example for dealers of rare goods or collectibles. The key could be
`("inventory", organization, product, place)`, and only the organization may replace the entry.

* A business can give an exact quantity, or say that it has *more than* a number. "In stock" means
  more than 0.
* Every change creates an entry that is kept. A business with many sales should publish at
  intervals.
* Competitors can see the levels, and old entries stay public. Someone can also add up the portions
  that a business has shared, without any advertisement. (P16)
* Two buyers can want the same last item. An advertisement is not a reservation. The sale starts
  with an offer.

### G2. A count finds less than expected
The mill should have 950 kg of portion M, but has only 930 kg. It makes a quantity statement with
the reason "unknown loss".

* The library accepts the reason. Other businesses and consumers decide whether they trust the
  business that gave it. Reputation management will help with this later. (P15)
* If a warehouse counts goods that belong to others, it may report the loss without asking. The
  owner can record that it disagrees. The library keeps no total, so it does not have to choose.
  (P10)

### G3. Spoilage and expiry
Jane throws away 5 kg of flour. This is a quantity statement with another reason. The expiry date
belongs to the lot, so that every portion has it.

### G4. Theft of items with serial numbers
Ten mixers are stolen from the dealer, who reports each one as stolen.

* A later buyer sees the report when scanning the label. The thief cannot make a transfer, because
  the dealer is still the owner.
* If the carrier had the custody, it can report the theft without asking the owner. (P10)
* If the dealer gets them back, the report must be withdrawn, but stay visible.

### G5. Normal loss
Fuel evaporates, and grain dries. There is less although nothing is wrong. Scales are
not exact either.

* A buyer may measure 49.8 kg instead of 50 kg. An audit reports every difference, and the
  application decides which ones matter. Otherwise people would see warnings all the time. (P15)

### G6. A count finds more than expected
The mill finds 20 kg that nobody recorded.

* The library records the count, and an audit finds the increase. It does not decide whether it was
  an honest mistake. (P15)
* Goods of unknown origin could enter a lot in this way, and hide counterfeits. An application can
  therefore warn about it.
* The mill can also create a new portion without a known source.

## H. Security

### H1. A stolen phone with a company's key
A thief takes Jane's phone. She uses her recovery key to declare its keys compromised since the
morning.

* The thief may have sold or given away goods in the meantime. Those statements are now doubtful,
  and so are Jane's own statements from the same day.
* A receipt is the only evidence that a document was signed before the theft. Older statements
  *without* receipts become doubtful too. Receipts are optional, so the application should explain
  this risk. (P18)

### H2. A copied label
Someone prints 1,000 copies of a genuine label and puts them on counterfeits. Each copy leads to the
same genuine item.

* The library cannot detect this. Hints are one item that is offered by several people, or a seller
  who is not the owner.
* A customer who becomes the recorded owner makes the other copies worthless. This only works for
  items with their own identifier, and not for 60 loaves of the same lot.

## Problems Found
**Decided** means that the direction is clear, and not that it is implemented. Other answers are
only first ideas.

| | Problem | Use cases | Status | Answer |
|---|---|---|---|---|
| P1 | Display names are not unique, and nothing shows who is entitled to an ID | A1 | Partly decided | IDs are unique (decision 63). The place or type of business helps to tell display names apart |
| P2 | A new business must pay before it has an identity | A1 | Open | Part of the economic model |
| P3 | A business could not leave | A2 | Decided | A separation record (decision 62) |
| P4 | Nobody can act for a business that disappeared | A3 | Decided | Not the concern of supply-link |
| P5 | Products and services are not described | B1, B3 | Partly decided | A description, a category and any codes, such as a PLU code (decision 65). Proposal: a category is the name of a classification and a code |
| P6 | The index finds only known keys | B1 | Open | A secondary index for category and place. Advertisements end by themselves |
| P7 | Anyone can publish false statements about an identifier that they have seen | C1 | Decided | Each item has its own history, and the library shows who created it |
| P8 | Identifiers need context, and are written in different ways | C2, C3 | Decided | A type and a plain string, with the context in other fields. The search ignores small differences (decision 65) |
| P9 | Statements that are made at the same time can contradict each other | C3, E1, E2, E4 | Decided | All are recorded in an order. An audit finds discrepancies, and applications judge them (decisions 67 and 70) |
| P10 | What may a custodian do without the owner? | C3, C6, E2, E4, G2, G4 | Decided | Pack, unpack and report. Everything else needs permission (decision 61) |
| P11 | Phones must exchange documents without a connection | C5 | Open | A direct connection, such as Bluetooth. This may belong in the applications |
| P12 | Businesses that do not take part or do not share leave gaps | C7, F2, F3, F4 | Decided | Assertions that goods left supply-link, or came from outside (decision 68) |
| P13 | A mixture keeps old sources forever | D3, F3, F4 | Decided | Inventory counts are recorded, and applications interpret them (decision 71) |
| P14 | The owner or custodian of a part is found through the whole | C8, E1, E3 | Open | The library follows the links, up to a limit |
| P15 | Quantities cannot be checked against reality | E2, G2, G5, G6 | Decided | The library records them and keeps no total. An audit finds discrepancies (decisions 67 and 70) |
| P16 | Shared places and stock levels are public | F1, G1 | Decided | Sharing is optional, and can be less exact |
| P17 | A false recall or a rumor can do harm | F3, F4 | Decided | Anyone can publish a recall, and applications decide whether it is credible (decision 71) |
| P18 | A statement without a receipt is doubtful after a theft | H1 | Decided | Receipts are optional for goods, and applications explain the risk (decision 68) |
| P19 | Some searches start from a party, a lot, a place or a time | A5, F3, F4, F6, F7 | Partly decided | Secondary indexes, which may be slow. Places are often not recorded |
| P20 | If a recipient does not respond, nobody can tell why | C8 | Decided | A recipient can decline, with a comment and evidence. Without an answer, the offer stays open (decision 69) |
| P21 | Someone uses goods that they do not own or hold, according to the records | C8 | Decided | The statement is recorded, and an audit finds it (decision 70) |
| P22 | An audit can be large, and some documents may be missing | F6 | Partly decided | The parameters set the scope (decision 70). The report says what was not checked |
| P23 | Owners may not learn of a recall, because their goods have another lot number | F4 | Decided | Businesses can search for recalls, and issuers can send notices (decision 71) |
| P24 | A notice or inquiry must reach a business that may be offline, without allowing floods of messages | B1, B2, F4 | Open | See the questions about notices in the storage architecture |
| P25 | Nothing shows that a business is certified, or is a public authority | B1, F4 | Open | Statements by one business about another, which may belong to reputation management |

Privacy laws may add more problems. They must be studied before the documents for goods are
designed.

## Not Covered
Services are not covered. Payments, rentals and leases are out of scope for now, because supply-link
starts with tracking tangible goods. The EPCIS standard by GS1 describes similar events. We should
compare it with this document before we design the documents for goods.
