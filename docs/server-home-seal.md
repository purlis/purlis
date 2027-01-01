# How a server home is sealed and unlocked

The design note for [#10610](https://github.com/purlis/purlis/issues/10610), milestone M84 · Server
home. **Nothing here is built.** It says how the rulings in [`docs/server-home.md`](server-home.md)
(*Locked after a reboot*) and [ADR 0143](adr/0143-a-home-can-run-on-a-server.md) §7 are carried out,
and changes none of them, except where questions (d) and (e) ask. Where this note and those differ,
they are right. What only the person can settle is in
[Open questions for the person](#open-questions-for-the-person).

It covers the seal's key, what is sealed, removing and freezing a device, what a locked home
answers, and what a phone shows. It leaves out how the host starts, how the daemon restarts and the
`purlis home unlock` command, except for what each must be given.

**Blocked by** [#10608](https://github.com/purlis/purlis/issues/10608), which makes the home's own
secret store, and [#10609](https://github.com/purlis/purlis/issues/10609), which makes the list of
several devices. Only [the crate](#the-first-unit-a-crate-of-its-own) can be built before them.

## In short

- **One random key, the seal's key, encrypts the home's secret store and the device list.**
- **The home keeps one wrapped copy of that key for each device that may unlock, and one for the
  recovery code.** Each is wrapped to a public key, so the home can make a new copy with neither the
  device nor the code there.
- **The home signs each copy**, and a device opens only a copy its own home signed.
- **A person unlocks by a press.** Their device opens its own copy and sends the seal's key back over
  its link.
- **Taking a right to unlock away makes a new seal's key** and encrypts everything again under it. A
  copy of the old key then opens nothing the home holds.
- **Removing or freezing a device stops it first**, in two small writes, and makes the new key next.
  When the key changes is [question (d)](#open-questions-for-the-person), and this note is written
  for its second option.
- **No phone can unlock yet.** The phone says so, and says what can.

## The keys

| Key | What it is | Where it is |
|---|---|---|
| **The seal's key** | 32 random bytes, made by the home. A new one for each *generation* of the seal | unlocked: the home's memory, and the memory systemd holds for it. Locked: on the server only wrapped, unless [unattended restart](#unattended-restart) is on, when a file there holds it |
| **A device's unlocking key** | a P-256 key pair, made by the device for one home and used for nothing else | the private half on the device. The public half at the home |
| **The recovery code's key** | a P-256 key pair worked out from the code | the private half nowhere: it is worked out when the code is typed. The public half **inside** the seal |
| **The home's signing key** | an Ed25519 key pair, used only for the seal's record, its copies and the next signing key. A new one for each generation | the private half **inside** the seal. The public half on each device that may unlock, first pinned at pairing. A phone that may not unlock has none |

**The recovery code has a key pair because the seal's key changes when the code is not there.** With a
key made straight from the code, removing a device would need the person to type the code again. The
public half is used only while the home is unlocked, so it stays inside the seal, and the list of
what is outside stays as ruled.

### A generation

**A generation is named by a counter and a random value**: the counter goes up by one each time, and
the 128 random bits are new. The counter says which of two is older. The random value tells apart two
generations with the same count, as when a home and its restored backup have each gone on.

### How a copy is wrapped

**With HPKE (RFC 9180) in its base mode**, the standard way to encrypt a small secret to a public
key. One suite for every device and for the code: DHKEM(P-256, HKDF-SHA256), HKDF-SHA256,
ChaCha20-Poly1305.

- **P-256, because it is the curve Apple's Secure Enclave holds.** A phone's unlocking key is ruled to
  live there. One curve means one format for every kind of device.
- **Each copy is bound to what it is for**, through HPKE's `info`: a fixed label with the format's
  version, the seal's id, the generation, and whether it is for a device (and which) or for the code.
  A copy moved to another place in the file, or from another home, does not open.
- **The seal's id** is random and made at setup. It is not the server's device id, so a restore onto a
  new server needs no new copies.
- **The code's copy carries a proof beside the key**: 32 random bytes, new in each generation. The
  sealed device list holds their SHA-256. Only the code's copy has them, so the home knows by them
  that [the code did it](#unlocking).

### How a copy is authenticated

HPKE's base mode says who can open a copy, and not who made it. So the home signs:

- **each copy**, with the seal's id, the generation and whom it is for;
- **the whole record**, with the same signing key and another label.

**A device refuses a copy that is unsigned, or whose signature does not check against the key it
pinned.** It opens nothing, sends nothing and says so. It is given only its own copy, so that copy
has a signature of its own.

**The home checks the record's signature once it is unlocked**, with the public half of the signing
key it finds inside. The recovery code pins nothing, so for the code this is the check, and it comes
after the copy is opened. A record that fails it leaves the home locked.

**A full device checks the whole record too**, against its own pin, [at each link to an unlocked
home](#at-each-link-to-an-unlocked-home). That covers a home the recovery code unlocked, or one that
unlocked by itself: the next full device to link checks what neither could.

A device paired before the seal was made is sent the public half when it next links to the unlocked
home, as it gives its unlocking key. So is a phone whose preset is raised to one that may unlock.

#### What the signatures are for

| What they settle | What they leave to something else |
|---|---|
| a copy or a record is taken only if the signing key made it | whether a record and its stores are the latest: older ones were signed too. The generation, the write counters and [what a full device remembers](#a-full-device-remembers-an-owed-freeze-or-removal) are for that, within their limits |
| a copy is taken only for its own home, device and generation | who asked for a change: the home signs every change made while it is unlocked |
| a next signing key is followed only if the one before it signed it | whether a device saw the change happen: where it did not, [it asks](#the-signing-key-changes-with-the-generation) |
| | which machine a locked home answers from: [question (a)](#open-questions-for-the-person) |

### The signing key changes with the generation

**Each generation has a signing key of its own, and the one before it signs the new public half.**
That signature is a *handover*. It covers a label of its own, the seal's id, both generations and the
new public half. So a signing key kept from before a change signs nothing for a device that has
followed the change.

- **The full device that ordered the change signs the handover too**, with its device key and over
  the same words, where it is linked when the change is made and answers
  [within 5 seconds](#one-change-whole-or-not-at-all). The home's signature is always there and is
  what a handover rests on. The device's says who asked.
- **The record keeps every handover**, from the first generation on. There is one for each new
  generation, so the list stays short, and a device that was away for several can follow them all.
- **A device follows the handovers from the newest key it knows** to the current one, and checks its
  copy with that. Where one is missing or does not check, it refuses the copy, as an unsigned one.
- **It follows by itself only a handover it saw in order**: one the unlocked home sent it over a link
  that was open when the change was made, going on from the newest key it knows. **For any other it
  asks the person first**, once for all the handovers it missed, and opens nothing until they say yes.
- **It pins the new key once its copy has opened**, or once it has followed the handovers the unlocked
  home sent it. It never goes back to an older key by itself.
- **It keeps the public halves it has pinned, each with its generation**, so it can still check a home
  [restored from a backup](#when-the-home-is-older-than-the-device-remembers).
- **The old private half ends with the old generation**: it is only in the old folder, which is
  deleted, and in memory, which is wiped.

**A known limit: a handover proves which key signed it, and nothing more.** So a device asks before it
follows one it did not see in order. The link it had open at the change is what ties the new key to
the home, and a device that was away has no such tie. The person does: they know whether they removed
or froze a device, or made another
[change that needs a new generation](#taking-a-right-to-unlock-away). The question lowers this limit
and does not remove it, since it rests on the person's answer.

**At an unlocked home, a full device's question names the device that made each change**, by the name
the asking device knows it by. For that, full devices pin each other's device keys:

- **At pairing**, a new full device is given the device keys of the others, and the full device that
  confirms it pins the new one's.
- **Each other full device is given the new key when it next links**, signed by the device that
  confirmed the pairing, and pins it if it has that device's key pinned. One paired from a shell on
  the server has no such signature, so each other full device asks the person before it pins the key.
- **A signature counts only from a full device that is pinned and was not removed.** A device that
  removes itself does not sign.
- **At a locked home the question names no device.** Whether a device was removed is in the sealed
  list, which a device that was away cannot read there. So it asks the person plainly whether they
  know of the change, and does not say who made it.
- **A phone's question never names one**, since a phone pins no other device's key.
- **Where no device's signature counts, the question says that purlis cannot tell which device made
  the change.** That is so for a change made from a shell, for one a policy made, and for one whose
  device did not sign in time.
- **It is so too for a second step that [the home finishes later by
  itself](#freezing-and-removing-are-done-in-two-steps).** The person confirms that change on a full
  device: one that did not see it in order asks there. A phone's answer is for that phone alone, and
  never stands in for it.

A handover names its device by its public device key, since the record holds no name.

### The recovery code

- **128 random bits, shown as 12 words** from the BIP-39 English list. The words carry a 4-bit
  checksum, so most typing mistakes are named as a mistake and not as a wrong code. That matters
  because the code is typed unseen.
- **The 12 words are not a wallet's seed**: only the list and the checksum are BIP-39's.
- **From the code to its key pair:** HKDF-SHA256 over the 128 bits, with the seal's id as salt and a
  label of its own that holds the format's version, gives 32 bytes. HPKE's own `DeriveKeyPair` turns
  those into the key pair.
- **No slow password hash.** Those protect secrets that people choose. This one is random, and its
  strength is its 128 bits.
- **A new code is a new generation**, so the old code ends with the old key.
- **It can be checked without locking anything.** A command in a shell on the server, on an unlocked
  home, reads the code unseen, opens the current copy with it and says whether it opened. It does
  nothing else: no 10 minutes of pairing start. Its name is the build ticket's.

### What the seal's key encrypts

- **Each sealed store is one XChaCha20-Poly1305 message**, with a new random 24-byte nonce at each
  write. It is bound to the format's version, the store's name, the seal's id, the generation and the
  store's **write counter**, which goes up by one at each write.
- **The latest write counters are kept beside the seal's key**, in the same memory. The store is
  written first and its counter noted after, so a crash between the two leaves a store that is one
  ahead, which is taken. A store that is behind its counter is not the last one written. It is
  treated as [one that cannot be read](#unlocking).
- **The counters are lost at a reboot, and that is a limit.** They last as long as the key does in
  memory, and then start again from what the stores say. So after a reboot the home cannot tell that a
  store is behind within one generation. An older generation is still told, by the one a device
  remembers. So is a list from before a freeze or a removal that still owes its second step,
  since [a full device remembers it](#a-full-device-remembers-an-owed-freeze-or-removal).
- **The seal's key encrypts the contents themselves.** There is no second key between the two: one
  that stayed the same while its wrapping changed would still open the store for whoever had kept
  it. The stores are small, so encrypting them whole costs nothing a person would notice.
- **A browser's kept logins have a key of their own, and it changes with the generation too.** They
  can be large, and an unlock should not have to read them. So their key is in the home's secret
  store, new in each generation, and each change writes them again under it. None is left that an
  older key opens.

## What is sealed, and what is not

**Every sealed store lives at `<config>/home-sealed/<generation>/<name>`.** This is a demand on
#10608 too, for the secret store it makes: the record names one generation, so
[one rename](#one-change-whole-or-not-at-all) moves all of them together. A sealed store kept
anywhere else would need a change of its own, and could be left behind under an old key.

| Path | Tier | What it holds |
|---|---|---|
| `<config>/home-sealed/<generation>/secrets`. #10608 makes it and settles its name | Machine, device-bound | **Sealed:** the home's own secret store, the signing key's private half and the key of the kept logins included |
| `<config>/home-sealed/<generation>/devices` | Machine, device-bound | **Sealed:** the device list: each device's name, rights, preset, freeze and keys, a frozen phone's unlocking key, the recovery code's public key and the hash of its proof. Any [step still owed](#freezing-and-removing-are-done-in-two-steps) too |
| `<config>/home-sealed/<generation>/browser-logins/` | Machine, device-bound | **Sealed:** each browser's kept login, under this generation's key for them |
| `<config>/home-seal.json` | Machine, device-bound | **Outside:** the seal's record |
| the home's link key, and `route.json` | as #10608 and `docs/plane-format.md` have them | **Outside:** the link key, and the route's setting |
| `<config>/home-seal-key.<generation>`, only with unattended restart on | Machine, device-bound, never backed up | **Outside:** the seal's key itself. The last mark is new, and [the amendment below](#the-amendment-to-adr-0069) makes it |
| a keychain item for each home, on a full device | Keyring | its private unlocking key; the home's public signing keys it has pinned; the other full devices' device keys; the newest generation it knows; that the person accepted a restore not yet confirmed; any freeze or removal still owed; and any change it asked for that has no answer yet |
| a Secure Enclave key for each home, on a phone that may unlock | Keyring | its private unlocking key |
| a Keychain item for each home, on a phone that may unlock and on that phone only | Keyring | the home's public signing keys it has pinned, the newest generation it knows, and that the person accepted a restore not yet confirmed |

**The newest generation a device knows** is the newest it has opened, or has followed a handover to.

**While the home is unlocked, the seal's key and the write counters are in memory**: the home's, and
systemd's descriptor store. They have no path, so they have no row and no tier.

**The seal's record holds what the ruling lists, and what it needs to be read:**

- the format's version, the seal's id, the current generation, the signatures and the handovers, each
  with the device key that ordered it, where one did
  ([question (e)](#open-questions-for-the-person));
- for each paired device, its public link and device keys;
- for each device that may unlock, its public unlocking key and its wrapped copy;
- the recovery code's wrapped copy.

It has no name, preset or freeze. A phone that is frozen, or whose preset does not let it unlock, is
there with its link and device keys alone. The two look the same.

**These rows go into [`docs/plane-format.md`](plane-format.md) in the change that first writes
them**, with their tiers, as ADR 0069 asks. Every file here is `0600` in a folder of the user's own,
written whole and synced, then renamed into place, and the folder that holds it is synced after. A
chat's sandbox is refused all of them, reading and writing, as it is `phones.json`.

### The amendment to ADR 0069

**The change that first writes these files adds an amendment to ADR 0069**, a file of its own:
`docs/adr/0069/<yyyy-mm-dd>-a-server-home-keeps-sealed-secrets-in-machine-files.md`. That record lets
only the Keyring, and a plain-file vault, hold a secret value. It has a backup carry every Machine
store with no mark that says otherwise. The amendment says:

- **The sealed stores are Machine files that hold secret values**, on a server home alone, since a
  server with no desktop session has no keyring. They hold them only sealed. They are
  Machine, device-bound, with no other mark, so a backup carries them.
- **They are not the Keyring's headless form**, the age-encrypted file that stands in for a keyring
  on a runner. That form is in the Keyring tier, which is never backed up, and the ruling puts these
  stores in a home's backup. It also has no copy for each device, no recovery code and no generation,
  which are what lock a home and take a right away.
- **`home-sealed/<generation>/browser-logins/` is backed up too**, with the rest of its generation.
  The ruling has a backup hold *the secrets*, and this note counts a kept login as one. Its key is in
  the secret store, so the two are of use only together.
- **It is an exception to §2 and §5 as well.** Both say that a backup carries no secret value. A
  server home's backup carries these, only sealed. §5 brings a device-bound store back as the same
  device or not at all. A restored home is the same home on another server, and the person confirms
  its device list.
- **`home-seal-key.<generation>` is a raw key in a Machine file**, allowed only while unattended
  restart is on.
- **There is a new mark, *never backed up***, for a Machine store that nothing may copy and that none
  of today's marks describes truly: this file is not rebuildable, transient or legacy, and with no
  mark a backup would carry it. The tier line is `Machine, device-bound, never backed up`, with any
  reason after ` — `.

**The new mark is a change to the test as well.**
`crates/purlis-core/tests/it/every_store_the_plane_format_names_has_a_tier.rs` lists the marks it
takes, in `MARKS`, and refuses any other. The same change adds this one there, and to the tiers
section of `docs/plane-format.md`. Until then the line above does not pass. **The test's `backed_up()`
must learn it too**: it skips only *rebuildable*, *transient* and *legacy*, so with `MARKS` alone
changed it would still count the key's file as backed up.

**A new mark may need the person's ruling**, since the marks are part of a record they accepted. It
is put to them before the amendment is written.

**The seal's record is copied into a backup without the phones**, as ruled
([#10613](https://github.com/purlis/purlis/issues/10613)).

### Every store that holds a secret

The ruling seals *the secret stores and the device list*. This table names each store that holds a
secret, or says who is a device, so that none is left out by not being thought of. A store added
later gets a row here.

| Store | Today, on a desktop or a pool | On a server home | Ticket |
|---|---|---|---|
| **The home's secret store** | none | sealed | #10608 |
| **The device list** | `peers.json` holds one desktop | sealed | #10609 |
| **The phones' records** | `phones.json` | sealed, as part of the device list. Only the public keys the ruling names are outside, in the record | #10609, #10610 |
| **A workspace vault's values**, and a vault provider's sign-in | the keyring | sealed, in the home's secret store | #10625 |
| **A plain-file vault's values** | a file in the clone | not sealed: **open question for the person** (b) | #10625 |
| **A forge sign-in** | the keyring. On a native SSH pool, `forge-host/credentials.json` | sealed, in the home's secret store | #10626 |
| **A harness's sign-in** | a file the harness keeps, in `<data>/profiles/<name>/` or its own folder | not sealed: **open question for the person** (b). While locked it is not used, as ruled | #10609 |
| **A browser's kept logins** | `<data>/browser-logins/`, sealed under a key in the keyring | sealed, in the generation's folder. Their key is in the home's secret store, and is new in each generation | #10628 |
| **The keys purlis signs with**: a policy's acceptance, and a chat's commits | the keyring | sealed, in the home's secret store | #10631, #10626 |
| **The home's link key** | the keyring. On a runner, a file | outside, as ruled. Sealed in a backup | #10608 |

## Setting it up

**The seal is made before anything is signed in.** A sign-in kept before it would have been written to
the disk under a key the server held, and [a disk can keep old blocks](#a-device-removed-as-lost). So
the guided setup (#10612) makes the seal first, then signs in the forge and the harness.

1. The home looks at [where the key could reach a disk](#the-key-in-memory), and says what to change.
2. The home makes the seal's id, the first seal's key, the first signing key and the recovery code.
3. The window that is setting it up makes its unlocking key and sends the public half. It is given
   the public signing key, and does not pin it yet.
4. **The person is shown the code once**, to print. The window then hides it and asks for some of its
   words back, by their place: *Type words 3, 7 and 11*. The home picks the places. A wrong word is
   named. The same code is never shown again: where the person cannot give the words, the home makes a
   new code and shows that one once.
5. The home writes the sealed stores, then the record, and syncs both and their folders.
6. **The window pins the signing key once the home says that the seal is written.** Setup that stops
   earlier leaves no pin for a seal that was never made.

**Until step 5 the home is not one that locks**, and says so. Setup that stops before it leaves no
seal, and starts again with a new code. After it, the key that #10608 kept on the server is deleted.
It was never the seal's key: the contents were encrypted under a new one.

A full device paired before this has no unlocking key. It makes one the next time it links to the
unlocked home, and the home adds a copy for it. Until then, that device cannot unlock.

## Unlocking

**An unlock is always a press.** A device that links to a locked home shows *locked* and waits. It
never opens its copy or sends the key by itself, not even when it unlocked the same home a minute
before.

1. A device links, and proves its link and device keys as it does today.
2. The home answers *locked*, with the seal's id and the generation. A device that has a copy also
   gets that copy, signed, and the handovers.
3. The device follows the handovers, checks the copy's signature and the generation, and shows
   *locked*. Where it [did not see a handover in order](#the-signing-key-changes-with-the-generation),
   it asks the person before it follows it.
4. **The person presses Unlock.** The device opens the copy, and sends the seal's key back over the
   same link with the generation it opened. A full device adds any
   [freeze or removal it remembers as owed](#a-full-device-remembers-an-owed-freeze-or-removal).
5. **The home checks the key by opening the secret store and the device list with it.** There is no
   other check to keep in step. Where none opens, the key is wrong. Where some open and one does
   not, the key is right and that store cannot be read.
6. The home checks the record's signature and reads the device's own record in the list. One that may
   not unlock is refused, the home stays locked, and it wipes the key.
7. The home hands the key to systemd to hold.
8. **The home finishes what was left undone**, before it takes any other device's link: first a
   [change that stopped half way](#one-change-whole-or-not-at-all), then each freeze or removal that
   its list notes or the device sent, then a copy that [the list allows and the record
   lacks](#taking-a-right-to-unlock-away). Where the disk has no room for the second step of one, its
   first step is enough to go on. Where even that cannot be written, the home refuses the device from
   memory, and the full device goes on remembering.
9. The home answers *unlocked*, and brings its chats back.

- **The code takes the same path from step 5.** The command works out the key pair from the words,
  opens the code's copy, and gives the home the seal's key and the proof. **The home notes that the
  code did it only when the proof's hash is the one in the sealed list.** That note is what allows the
  10 minutes of pairing in that shell, and nothing else.
- **Two devices at once:** the second is told that the home is unlocked.
- **A store that does not open is never replaced by an empty one.** The home stays locked, wipes the
  key, says which store could not be read, and leaves the file as it is. The way back is a backup.
- **A kept login is not opened at an unlock**, and one that cannot be read does not keep the home
  locked. The browser that needs it signs in again.

### At each link to an unlocked home

**A device checks an unlocked home at every link, whoever unlocked it**: another device, the
recovery code, or [the home itself](#unattended-restart). Until these checks pass it takes nothing
else from the home.

**A phone that may not unlock checks nothing here.** It has no copy and no signing key pinned, and
goes by the link's own handshake, which proves the home's link key.

1. The home sends its generation and the handovers. A full device is sent the record, and a phone
   that may unlock its own copy.
2. The device follows the handovers, and asks first where it did not see one in order, as at an
   unlock.
3. **A full device checks the record's signature** with the key they lead to, or with the one
   [an older home](#when-the-home-is-older-than-the-device-remembers) is checked with. A phone checks
   its copy's.
   Where a signature or a handover does not check, the device says so and ends the link.
4. **It compares the generation with the newest it knows.** Where the home is older, it asks the
   person, as that section says.
5. A full device compares any
   [freeze or removal it remembers as owed](#a-full-device-remembers-an-owed-freeze-or-removal).

### What the key travels in

**The seal's key is sent only inside a session with forward secrecy**, so that a recording of the
link and a key taken later don't give it.

| Route | The layer that gives it |
|---|---|
| **SSH** | the Noise `XX` handshake between the device's link key and the home's, run inside the SSH stream that `purlis bridge` carries (ADR 0078 §3). SSH's own encryption is around it and is not what this rests on. #10609 must keep that handshake on this route |
| **A phone's route** | the Noise `XK` handshake (ADR 0136 §3). The key goes only after the handshake is complete, never in its first message |
| **A shell on the server** | none is needed: the command and the home are on one machine, over the home's local socket |

### When the home is older than the device remembers

**A device remembers the [newest generation it knows](#what-is-sealed-and-what-is-not)**, its counter
and its random value. The home is older in any of three cases:

- **its counter is lower.** Its handovers then stop short of the generation the device knows;
- **its counter is equal, and its random value is not;**
- **its counter is higher, but its handovers don't pass through the generation the device knows.**
  They leave from an older one that the device has pinned. A restored home looks like this, once its
  list is confirmed, to a device that did not unlock it.

A home whose handovers hold no generation the device knows is not an older one. It is refused, as one
whose signature does not check.

The device checks the copy, or the record of an unlocked home, with the key it pinned for that
generation, or with one the handovers lead to from there.

1. The device says so before anything is opened, and asks. The person goes on only if they restored
   the home.
2. The device sends the key, and a full device sends with it the generation it remembers. To a home
   that is already unlocked, a full device sends that generation alone.
   **The home takes this only from a full device, never from a phone.** A phone asks the person too,
   and their answer decides only whether that phone goes on. Whether a phone should unlock such a home
   at all is [question (g)](#open-questions-for-the-person).
3. **The home goes into the state a restored home has**, as ruled: only the device that unlocked it,
   or the shell where the recovery code was typed, is let in until the person confirms the device
   list. Who is let in where the home unlocked itself is [question
   (f)](#open-questions-for-the-person). **The list is confirmed on a full device that the person
   answers at**, and never on a phone. After the recovery code, that is a full device the shell pairs
   in its 10 minutes.
4. Confirming makes a new generation. **Its counter is one more than the higher of the two**: the
   home's own, and the one the full device remembered. The restored home's signing key signs the
   handover.
5. The device then remembers that new generation, and pins its key, in place of the old. Until
   step 4 is done it keeps both the generation it remembered and that the person accepted this
   restore, so it does not ask twice about the same one.
6. **Each other device that had gone further than the backup asks once too**, when it next links, and
   then follows the new handover. A home whose list was already confirmed is not put back into the
   state of step 3 by that.

### A restored home's first unlock

A restored home has no link key until it is unlocked, as ruled, so the link above cannot be proved the
usual way. **How that first link is made is #10613's.** What it must keep:

- the key travels only inside a session with forward secrecy;
- the device checks the copy's signature against the signing key it pinned for the backup's
  generation, whose private half the backup carries sealed;
- it is a press, in a restore the person started from that device;
- whatever key the link used for this is thrown away once the sealed link key is back.

### Staying unlocked when the home restarts

The host already gives systemd a sealed memory file to hold for each chat
(`crates/host/src/keeping.rs`). The seal's key, with the write counters, is one more, under a name of
its own, by the same functions. A restart, a crash or an update hands it to the next host. A reboot,
a stopped service, and a service systemd has given up on each drop it, so each locks the home. The
unit must keep systemd's default for `FileDescriptorStorePreserve=`, since `yes` would keep the key
past a stop.

- **Two places in the store are the seal's alone**, taken off what chats may use of
  `FileDescriptorStoreMax=`. systemd drops one descriptor too many without a word, so a home full of
  chats must not be able to push the key out.
- **Two, because the new one is held before the old one is let go**, for a new generation and for a
  new write counter alike.
- **The key is kept before any chat's terminal**, so a crash during the start finds the key wherever
  it finds a chat.

### Unattended restart

Turned on from a full device, it writes the seal's key to `home-seal-key.<generation>`, one file for
each generation. The switch says:

> **Unlock by itself after the server restarts**
> The key that opens this home's secrets is then kept on the server. Anyone who can read the
> server's disk can open them.

**A start uses the file whose generation the record names**, and no other. During a change there are
two, so a crash at any point leaves the one that fits.

**Turning it off makes a new generation**, and does not only delete the file. A copy of the file
then opens nothing the home holds.

### The key in memory

An unlocked home has the key in memory. These rules keep it there:

- **Setup checks swap.** It goes on where swap is off, only in memory, or encrypted. Otherwise it says
  that the key could be written to the disk, and how to turn swap off. Where it cannot tell, it says
  that. The home looks again at each start.
- **The home's process writes no dump that holds the key**: a core limit of 0 in its unit and in the
  process, and the process marked as not dumpable. A crash report purlis itself makes leaves the
  key's memory out.
- **A chat's sandbox cannot read the memory, environment or open descriptors of any process outside
  the chat's own tree.** The home is outside it, and so is the user's systemd manager, which holds
  the key for the home, so one rule covers both. **It is untested so far on a native Linux host with
  a systemd user manager.** When the seal is built, a test is run on one, for each sandbox a chat can
  have, and names both processes.
- **The key is wiped** when the home locks, when an unlock is refused, and when a generation ends.

**The limits, which setup says too:** root on the server can read any process. So can whoever holds a
snapshot of the running machine's memory. A chat run with no sandbox is a process of the same
account, and the account is the person, as ruled. Whether the key's memory is also locked is
[an open question](#open-questions-for-the-person).

## Taking a right to unlock away

**Each of these makes a new generation of the seal:**

- a device is removed, or removes itself;
- a phone is frozen;
- a phone's preset, or a policy's cap on presets, no longer lets it unlock;
- a device's unlocking key is replaced by another, as when a phone pairs again;
- a new recovery code is made;
- unattended restart is turned off;
- the person confirms the device list after a restore.

Adding a device, unfreezing a phone and raising a preset only add a copy of the current key, and sign
the record again. A frozen phone's public unlocking key stays in the sealed list, so unfreezing asks
nothing of the phone. A phone past its daily cap keeps its copy, as ruled.

**Each of these writes the list first, and the list is what counts.** A start that finds a device the
list lets unlock, with no copy in the record, makes the copy and signs the record again. After a
reboot that is done [before the home answers *unlocked*](#unlocking).

### One change, whole or not at all

1. Make a new seal's key, a new signing key and a new key for the kept logins. Sign the handover
   with the old signing key, and ask the full device that ordered the change to sign it too, where it
   is linked. **The home waits at most 5 seconds for that**, then goes on without it. The number is a
   design choice: the device signs with no press, so this is time for a slow link. Writes to the
   sealed stores go on during the wait.
2. Hold every write to the sealed stores, from here until the change is done or has failed. Write
   each sealed store and each kept login, with the device already gone or frozen in
   the list, into a folder for the new generation. A kept login that could not be read before is
   left out. With unattended restart on, write the new `home-seal-key.<generation>` beside the old
   one. Sync each file, and each folder that holds one.
3. Give systemd the new key to hold beside the old one, and wait until it has it.
4. **Write the new record in the old one's place.** This one rename is the change. The record names the
   generation, so it names which folder and which key file count.
5. **Sync the folder that holds the record.** Until then a power cut could bring the old record back,
   so nothing is deleted before it.
6. End the device's open links.
7. **Open the new generation from the disk**, by the code a start uses: the record, its signature
   and every sealed store and kept login. Only then let go of the old keys, delete the old folder
   and key file, and send the handover to the devices that are linked.
8. Only then answer that the change is done: *removed*, *frozen*, or the words for another.

- **A crash before step 4 leaves the old generation whole**, and one after step 5 the new. Between
  them it is one or the other, and both are still there.
- **After a crash, the next start does step 7.** It finds both keys in systemd's hands, uses the one
  that opens the generation the record names, and opens every store. It deletes the other generation
  only after that. After a reboot, this waits for the unlock, and is done
  [before the home answers *unlocked*](#unlocking).
- **The old generation is never kept for longer than that check.** A copy kept from before must open
  nothing on the server, as ruled, and an old folder is something an old key opens.
- **A step that fails before the rename leaves everything as it was**, and the person is told what
  was not done, and why. A full disk is the likely case. For a freeze or a removal, the first step
  below still holds, and this one stays owed.
- **A sync that fails after the rename deletes nothing.** Both generations and both keys stay, the
  answer is not yet *removed*, and the home tries steps 5 to 8 again.
- **A change lost to a crash before anything of it was kept is told by the window that asked.** That
  device keeps what it asked for until the home answers. When it next links, and the home shows
  neither the change nor a note that it is owed, the window says that it did not happen and offers
  it again.

### Freezing and removing are done in two steps

**This section is written for the second option of [question (d)](#open-questions-for-the-person)**,
where the key changes in step 2. That is not decided. The question lists what the first option would
change here.

A freeze or a removal is asked for in a hurry, and a new generation needs room on the disk. So the
part that stops the device comes first, and is small:

1. **The device is stopped.** This is two small writes, each whole or not at all, and then its links
   are ended:
   - **the current list** marks the phone frozen, or no longer has the removed device. The same write
     notes that step 2 is owed. From here the home refuses the device everything, an unlock included,
     since the list is read before one is taken (step 6 of [Unlocking](#unlocking));
   - **the record** no longer holds the device's wrapped copy, nor anything else of a removed device,
     and is signed again. So a device with a step owed is never handed its copy.

   **Each file is synced, and then the folder that holds it**, before the home answers *one step
   left* and before it tells any full device.
2. **The home makes the new generation**, as above. It tries again by itself as room comes free.

**After step 1 the seal's key is still the old one.** Until step 2 is done, a copy the device kept
from before still opens to a key that the stores are under. Whether step 1 should change the key
itself is [question (d)](#open-questions-for-the-person).

**A start that finds the note does both steps again, before it takes any link of that device**: the
list, the record, then the new generation. After a reboot that is [before the home answers
*unlocked*](#unlocking). Where the disk is still full, the device stays refused and the step stays
owed. The note is read from the list, so by itself it has [the limit the counters
have](#what-the-seals-key-encrypts). A full device's memory covers that.

**The answer says which step is done**: *frozen, one step left*, or *frozen*, and the same for
*removed*. An unfreeze before step 2 is done takes the mark and the note away in one write of the
list, and then puts a copy back in the record. Where the home stops between the two, [the next start
puts the copy back](#taking-a-right-to-unlock-away). A removal cannot be taken back: the device pairs
again.

**A lowered preset or a lowered policy cap that no longer lets a phone unlock takes the same two
steps.** In step 1 the list holds the new preset or cap and the note, and the record loses the phone's
copy. The home then refuses that phone an unlock at once. Its other rights are what its preset now
gives, so it is let in for those and its links are not ended. A cap that reaches several phones is
one write of each file and one new generation. What this note says of an owed freeze holds for it
too, and raising the preset or the cap again is its unfreeze.

Where the list cannot be written in step 1, nothing has changed, and the person is told so and why.
Where the list is written and the record cannot be, the device stays refused, and the home tries the
record again before it answers.

#### A full device remembers an owed freeze or removal

**The home tells each full device of an owed freeze or removal**: those linked when step 1 is synced,
and any other when it next links. Each has **a random id of its own**, new each time. The device
remembers:

- that id, whether it is a freeze or a removal, and the device's name;
- **the public unlocking key of the frozen phone or removed device**, or its public device key where
  it has no unlocking key;
- the generation and the list's write counter at step 1.

It keeps this in its keychain, so it outlasts a restart of the device and a reboot of the home.

- **The device refuses a device list from before the freeze or removal**: one of the same generation
  whose write counter is lower than the one it remembers, or one of any generation in which that key
  is neither frozen nor gone and no unfreeze names that id. It compares at each link to the unlocked
  home, and sends what it remembers with the key when it unlocks one.
- **On a refusal, the home does the freeze or removal again before it takes any link of that
  device**, and ends those that are open. Its list's counter then goes on from the higher of the
  two. The full device says what happened, and takes the list once the device is marked or gone in
  it.
- **The full device forgets a freeze or removal in two cases only:**
  - it has followed the handover to a newer generation, **and** that generation's record, with its
    signature checked, has no copy for the key it remembers. Where the key is a device key, the list
    must show that device frozen under that id, or not at all;
  - the home's list has an unfreeze that names that id.
- **A higher write counter or a newer generation is not enough by itself**: either can come from a
  list that never had the freeze. Nor is a record of the same generation with no copy, since step 1
  leaves such a record while step 2 is still owed.
- **The list keeps an unfreeze's id** until each full device that was told of that freeze has been
  told of the unfreeze, or is removed.
- **The full devices that were told carry this memory.** Each compares when it next links, whoever
  unlocked the home. Until then the home goes by the note in its list.

### Why an old copy is useless

| Someone kept | Against the home as it is now |
|---|---|
| the device's old wrapped copy | it opens to an old key, once [step 2](#freezing-and-removing-are-done-in-two-steps) is done |
| the old seal's key itself | no store the home has is encrypted under it. [Old blocks on the disk may be](#a-device-removed-as-lost) |
| the device's private unlocking key | no copy is wrapped to it |
| an old signing key | a device that has followed the handover checks with a newer one. One that has not [asks the person first](#the-signing-key-changes-with-the-generation) |
| the old recovery code | its copy is gone, and it opens only an old key |

**A backup made before the change still opens for the removed device**, as `docs/server-home.md` says.
Removing a device says so, and names those the home knows of ([the words](#in-the-window)).

**A locked home cannot remove or freeze anyone**, because the list is sealed. The person unlocks it
first.

### A device removed as lost

A new generation changes what the home has now. It does not reach two things:

- **Old blocks.** A deleted file can stay on an SSD, in a snapshot of the disk or in the provider's
  copy of it, encrypted under the old key.
- **The sign-ins themselves.** A token stays valid at the forge or the harness's vendor until it is
  renewed or revoked there. Encrypting it again does not change it.

A browser's kept login is one of these: its key is new, and the website still takes the session it
holds until the person signs out there.

**So removing a device asks whether it was lost** ([the words](#in-the-window)). The device is
removed either way. If it was lost, the home offers to renew each sign-in it keeps, the forge's and
each harness's. It lists the vault values to change, and the websites whose browser logins it keeps,
to sign out of everywhere. Only the person can do those two. The offer can be left for later, and
stays on the home's page until it is done or dismissed.

## What a locked home answers

**One answer, whatever was asked:** *locked*. It does not say which projects, chats or devices there
are, or whether what was asked for exists.

| Who asks | The answer |
|---|---|
| a device with a wrapped copy | *locked*, and what it needs to unlock |
| a paired device with none | *locked* |
| a client over SSH with no paired key | *locked*, and that pairing waits until the home is unlocked |
| a caller on the network with no paired key | nothing: the handshake fails, as today |
| the `purlis home` commands, in a shell on the server | *locked*, and that the recovery code opens it |

An unlock is answered in one of five ways:

| Answer | When |
|---|---|
| *unlocked* | the key opened the stores, and this device may unlock |
| *another generation* | the device says it opened a generation that is not the record's. It takes the current copy and tries once more. The person is asked again only if that copy is older than the device remembers |
| *wrong key* | the generation is the record's, and the key opens no sealed store |
| *not allowed* | the list says that this device may not unlock |
| *cannot be read* | the key is right, but a sealed store does not open or the record's signature does not check. The home says which |

- **A locked home can only compare the generation the device names** with the one in its record. It
  cannot tell from the key which generation that key is of.
- **After every answer but *unlocked*, the home stays locked and wipes the key it was sent.**
- **Nothing else changes a locked home.** It starts no chat, sends no notice, pairs nobody, and runs
  no waiting root action. It keeps no request for later: a client asks again once it is unlocked.

**How the answers are framed, and their protocol version, belong to the ticket that builds them.** It
also sets **a floor for clients**: one too old to know *locked* is refused as it links, with a
sentence that client can already show, such as *Update purlis on this computer to open this home*. It
is never left with an answer it would draw as an error or as *Out of reach*.

## What the person sees

Words follow [`docs/ui-copy.md`](ui-copy.md). `{home}` is the name the device already knows, since a
locked home gives none. A command is drawn in code font.

### On a phone

**Today no phone can unlock.** The presets that would allow it have no ticket, so every phone gets
*locked* and nothing to open. Its screen for that home shows this and nothing else:

> **{home} is locked**
> Its chats start again once it is unlocked. This phone cannot unlock it. Unlock it in purlis on your
> computer, or run `purlis home unlock` on the server and type your recovery code.
>
> **Check {home} again**

- **There is no Unlock button**, not even one that is off. The phone can do nothing here but look
  again.
- **It is not *Out of reach*.** The home answered. The two have different ways out, so they never
  share words.
- **With several homes**, only this one's rows say *Locked*. The others go on.
- **What the phone last read from this home is hidden while it is locked**, and is back after the
  unlock.
- **A Deny the phone was keeping to send** stays on the phone, as it does when the home is out of
  reach.

**Once presets exist**, a phone at Standard or Full has **Unlock {home}**, which asks for Face ID, and
the line *This phone cannot unlock it* goes. A phone at Read and answer, or a frozen one, keeps the
screen above. The home does not say which of the two it is.

It then needs these words too. Each keeps **Check {home} again**:

| When | Words |
|---|---|
| the answer is *not allowed* | *{home} is still locked: this phone may not unlock it. Unlock it in purlis on your computer, or run `purlis home unlock` on the server and type your recovery code.* |
| the key was wrong, or the phone no longer has it | *This phone's key does not open {home}. Unlock it in purlis on your computer, then pair this phone again.* |
| a signature does not check | *purlis did not unlock {home}: it could not confirm that this is the home this phone paired with. Check that it is the right server.* |
| the home is older, or was restored | *{home} went back to an older state after this phone last opened it, as after a restore. Go on only if you restored it.* **Unlock {home}** · **Cancel** |
| who can unlock it changed while the phone was away | the window's words with no device named, and *this phone* for *this computer* |
| either question, at a home that is already unlocked | the same words, with **Open {home}** for **Unlock {home}** |
| a store or the record cannot be read | *purlis could not unlock {home}: some of what it keeps cannot be read. Open purlis on your computer to see what.* |

### In the window

| Where | Words |
|---|---|
| the home's row | *{home} is locked.* **Unlock {home}** |
| while it unlocks | *Unlocking {home}…* |
| this computer has no copy | *This computer cannot unlock {home} yet. Unlock it from another computer, or run `purlis home unlock` on the server and type your recovery code.* |
| this computer's key is gone | *This computer no longer has its key for {home}. Unlock it from another computer, or run `purlis home unlock` on the server and type your recovery code.* |
| the copy's signature does not check | *purlis did not unlock {home}: it could not confirm that this is the home this computer paired with. Check that it is the right server.* |
| an unlocked home's record or a handover does not check | *purlis did not open {home}: it could not confirm that this is the home this computer paired with. Check that it is the right server.* |
| this computer is not allowed | *{home} is still locked: this computer may not unlock it. Unlock it from another computer, or run `purlis home unlock` on the server and type your recovery code.* |
| the home is older, or was restored | *{home} went back to an older state after this computer last opened it, as after a restore. Go on only if you restored it.* **Unlock {home}** · **Cancel** |
| a new generation was made while this computer was away | *Who can unlock {home} may have changed while this computer was away. {device} made the change. This happens when you remove a device, freeze a phone, stop a phone from unlocking, pair a phone again, make a new recovery code, turn off Unlock by itself after the server restarts, or confirm the devices after a restore. Go on only if you know of this change.* **Unlock {home}** · **Cancel** |
| the same, after several changes | *Who can unlock {home} may have changed {count} times while this computer was away. The changes came from {devices}.* Then the same list, and *Go on only if you know of these changes.* |
| the same, at a locked home | the same words without the sentence that names a device |
| the same, at an unlocked home where no device's signature counts, or for a second step the home finished later by itself | *purlis cannot tell which device made the change.* in place of *{device} made the change.* |
| either question, at a home that is already unlocked | the same words, with **Open {home}** for **Unlock {home}** |
| the device list is from before a freeze or a removal | *{home} gave an older list of devices, one that still lets {device} in. purlis is freezing {device} again.* Or *is removing {device} again.* |
| a full device was paired from a shell on the server | *Someone added {device} to {home} from a shell on the server. Trust it only if you added it.* **Trust {device}** · **Not now** |
| the key was wrong | *purlis could not unlock {home}: this computer's key does not open it. Unlock it from another computer, or run `purlis home unlock` on the server and type your recovery code.* |
| the secrets cannot be read | *purlis could not unlock {home}: its secrets cannot be read. Restore it from a backup.* |
| the device list cannot be read | *purlis could not unlock {home}: its list of devices cannot be read. Restore it from a backup.* |
| the record's signature does not check | *purlis could not unlock {home}: what it keeps about who may unlock it is damaged, or was changed outside purlis. Restore it from a backup.* |
| removing a device | ***Was {device} lost?** If someone else may have it, purlis also helps you renew the sign-ins {home} uses. Once removed, {device} must pair again to use {home}.* **Remove as lost** · **Remove {device}** · **Cancel** |
| a freeze or a removal failed, the disk full | *purlis could not freeze {device}: the server's disk is full. Free some space, then freeze it again.* Or *could not remove*, and *remove it again.* |
| a freeze or a removal failed, any other reason | *purlis could not freeze {device}: {reason}. Freeze it again.* Or *could not remove*, and *Remove it again.* |
| one step is left, the disk full | *{device} is frozen. One step is left, because the server's disk is full. Free some space, and purlis finishes it.* Or *is removed.* |
| one step is left, any other reason | *{device} is frozen. One step is left: {reason}. purlis tries again by itself.* Or *is removed.* |
| one step is left after a crash or a reboot | *{device} is frozen. One step is left, because {home} stopped before it was done. purlis is finishing it.* Or *is removed.* |
| a lowered preset or cap, with one step left | *{device} can no longer unlock {home}.* in place of *{device} is frozen.*, then the same words |
| a freeze or a removal was lost to a crash | *{device} is not frozen: {home} stopped before it could freeze it. Freeze it again.* Or *is not removed*, and *Remove it again.* **Freeze {device}** or **Remove {device}** · **Dismiss** |
| another change was lost to a crash | *{home} stopped before it could {change}, so nothing changed. Try it again.* **Dismiss** |
| a device was removed, and backups are left | *{device} can still open the backups made before you removed it. purlis knows of {backups}. Delete them, and any others you made.* **Dismiss** |
| the same, and the home knows of none | *{device} can still open any backup made before you removed it. purlis knows of none. Delete any you made.* **Dismiss** |
| a device was removed as lost | *{device} is removed. What it could open before may still be on old copies of the server's disk, so renew the sign-ins {home} uses, and sign out of the websites its browsers stay signed in to.* **Renew sign-ins…** · **Dismiss** |

## The tools

| For | Tool | Why this one |
|---|---|---|
| wrapping | HPKE (RFC 9180). The `hpke` crate is the candidate, [once the proof below is done](#proved-before-the-crate-is-chosen) | a published standard, with test vectors. Apple's CryptoKit has it too, for the phone |
| signing the record and its copies | `ed25519-dalek` | already in the tree. CryptoKit checks its signatures |
| encrypting the stores | `chacha20poly1305` (XChaCha20-Poly1305) | already in the tree through `snow`. Random nonces are safe at its nonce size |
| deriving the code's key | `hkdf` and `sha2` | already in the tree |
| the code's words | the `bip39` crate, for its list and checksum | a known list of words that are hard to confuse |
| random bytes, and wiping keys | `getrandom`, `zeroize` | as purlis uses them today |
| holding the key when the home restarts | systemd's descriptor store | built for this, and in use |

No construction here is purlis's own. **`hpke` and `bip39` would be new to the tree.** The build
ticket checks their versions, licences (`cargo deny`), upkeep and any published review before it adds
them.

### Proved before the crate is chosen

**The first thing built is a proof on a real iPhone**: CryptoKit's HPKE, with a P-256 key that lives in
the Secure Enclave and needs Face ID, opens a copy wrapped with the suite above. The format cannot
change cheaply once homes have it, so this comes before the crate.

- **If it opens**, the phone uses CryptoKit.
- **If it does not, the fallback is** the key agreement (ECDH) in the Secure Enclave, and HPKE's key
  schedule in software from its result. The format is the same, so nothing on the server changes. The
  crate must then take a shared secret it did not compute, or the phone needs another piece of code
  for that part. That is why the choice waits.
- **The floor is iOS 17**, the first with CryptoKit's HPKE, and already the app's own. The fallback
  needs no higher one.

## Trade-offs

| Proposed | What it costs | Instead of |
|---|---|---|
| Encrypt everything again when a right goes | a removal writes every sealed store and every kept browser login, and needs room for them twice while it does | wrapping a lasting inner key, which a kept copy would still open |
| Delete the old generation once the new one has been opened from the disk | no old generation to go back to if the disk fails later: the way back is a backup | keeping it until the next start, which could be months, with an old key still opening it |
| Freeze and remove in two steps, with the key changed in the second. **Not decided:** [question (d)](#open-questions-for-the-person) | between the two, the seal's key is still the old one | changing the key in the first step, which (d) recommends; or a file kept to hold the room for one new generation, so that a change never fails for space. It would have to grow with every kept login, and take that room for good |
| The device that ordered a change signs it too | full devices must pin each other's keys, a change can wait up to 5 seconds for the signature, and one finished later has none | the home's signature alone, where the question could name nobody |
| A key pair for the recovery code | one step more to work out | a key straight from the code, which needs the code at every removal |
| The device opens its copy and sends the key | the seal's key is on the device for a moment | the home sending a challenge: it holds nothing that could check the answer and open the stores |
| A seal in software | what is on the disk alone does not say which machine answers: [question (a)](#open-questions-for-the-person) | a TPM or a cloud's own key service, which many servers lack |
| P-256 for all | none of X25519's simplicity. And a large quantum computer, if one is built, could open a record someone had kept | a second suite for computers; or a post-quantum one, which every phone's Secure Enclave would have to hold. The format's version leaves room for it |
| The format's version in every label, the code's HKDF label included | a new version needs a new copy for each device and the code | one label for ever, where two formats could read each other's keys |
| A record that can be read while locked | it shows how many devices are paired, and for each whether it may unlock | hiding both, when the home must find a device's copy before it is open |
| A full device's key in its keychain | weaker than secure hardware | the Mac's Secure Enclave. It can come later with no change of format: the device gives a new key |
| HPKE | a new crate | `age`, whose own recipients are X25519, so the Secure Enclave needs a plugin; or sealed boxes, for the same reason |
| 12 words | longer to print than letters and digits | 26 letters and digits, which are easier to get wrong unseen |
| The key in a file for unattended restart | the disk alone then opens the secrets, as the switch says | binding it to a TPM (`systemd-creds`), which many servers lack. It could be added later |

## Open questions for the person

None of these is decided.

**(a) Should a locked home prove which machine it runs on?** The link key is outside the seal by
ruling, so it is on the disk.

- **What a locked home can prove:** that it holds the link key the device knows, and that the copy it
  gives was signed by the home the device paired with.
- **What it cannot prove:** which machine it runs on. All it can use while locked is on its disk. A
  secret inside the seal cannot be used before the seal's key arrives, so it cannot be the proof.

*Recommended: the proof comes from outside the disk. Either a key in the machine's own hardware, a TPM
or a Secure Enclave, or a pin the person confirms on a device.* Many servers have no TPM, and a pin is
one more thing to do at an unlock. Either one adds to what the ruling says a locked home answers.

**(b) Which stores count as *the secret stores*?** The ruling names no list. [The
table](#every-store-that-holds-a-secret) leaves two unsealed: a harness's own sign-in files, and a
plain-file vault. *Recommended: seal every store the table names*, the link key aside, which is ruled.
A harness reads its sign-in from a file, so sealing it means that the home gives the harness a file in
memory while unlocked, and keeps what the harness writes there.

**(c) How is the key kept out of swap and dumps?** The [checks](#the-key-in-memory) find swap and
turn dumps off. They don't stop the system from moving the key's memory to swap. There are three
routes, in no order. Each needs proving on a real server before one is chosen, and more than one can
be used:

| Route | What it would do | What it costs, and what to prove |
|---|---|---|
| **`mlock`**, in one small module with its own tests | keep the home's own copy of the key in memory | a ninth place for `unsafe`, which is the person's to rule (`AGENTS.md`). It says nothing of the copy systemd holds |
| **`MemorySwapMax=0`** on the home's unit | keep everything in the unit out of swap, with no code | it covers the home's chats too where they run in its unit, which then cannot use swap. To prove: that it takes effect in a user's own unit on each system a home supports, and whether it covers the memory file systemd holds |
| **A crate that locks memory behind a safe function** | the same as `mlock`, with no `unsafe` of purlis's own | a new dependency, whose own `unsafe` and upkeep need a review. To prove: that its function is sound as purlis would use it. It says nothing of the copy systemd holds |

**(d) Should the first step of a freeze or a removal change the seal's key?** The ruling says that
freezing or removing a device changes it. In
[the two steps](#freezing-and-removing-are-done-in-two-steps) above, the first refuses the device,
and the key changes only in the second. Until then the seal's key is the old one.

- **Changing it in the first step** keeps to the ruling's words from the first answer on. That step
  then writes the secret store and the device list again under the new key, so it needs more room and
  can fail on a full disk where a smaller write would not. The kept browser logins have a key of
  their own and can be large, so they could still wait for the second step.
- **Changing it in the second step** keeps the first one as small as it can be, and leaves a time in
  which the device is refused but the key is the old one.

*Recommended: change the seal's key in the first step.* This note is written for the second option. The
first would rewrite these parts of it:

- **[The two steps](#freezing-and-removing-are-done-in-two-steps).** Step 1 becomes a generation of its
  own, with a new seal's key, a new signing key, a handover and a new record. Step 2 is left with the
  kept logins. It is either a second generation, with a second handover for each freeze or removal, or
  a change inside the first one, which this note has no way to make yet.
- **[When a full device forgets](#a-full-device-remembers-an-owed-freeze-or-removal).** A newer
  generation whose record has no copy for the key would be there after step 1, with step 2 still
  owed. So that rule needs another sign that step 2 is done.
- **The kept logins**, in [What the seal's key encrypts](#what-the-seals-key-encrypts) and the table of
  paths. Their key and their folder change with the generation. Between the steps they would stay
  under the old key for them and in the old folder, so that folder could not be deleted after step 1.
- **The tests of #10610**, listed under [the first unit](#the-first-unit-a-crate-of-its-own). *A told
  device forgets only on proof* takes a newer generation with no copy as that proof, and would change
  with the rule.
- **What is said of the time between the steps**: [Why an old copy is
  useless](#why-an-old-copy-is-useless), the trade-offs, [the ticket's
  criteria](#the-tickets-criteria), and the words for a full disk, which could then stop step 1.

**(e) Should the ruled list of what is outside the seal be widened?** **The design in this note cannot
work without the wider record.** [The seal's record](#what-is-sealed-and-what-is-not) holds more than
that list names. None of it is secret, and a device needs it before anything is open: to read the
record, to tell who made its copy, and to tell which generation the copy is of.

- **Widen the list.** It would then name, besides what it names today: the signatures, the handovers,
  the seal's id, the generation, the format's version, and the public device key of the device that
  ordered each change.
- **Keep the list as it is**, with a smaller record: the public keys and the wrapped copies alone. It
  shows less while the home is locked, and costs this:
  - a device cannot check who made its copy before it opens it;
  - a device cannot tell an older copy from a wrong key, or an older home from the current one, until
    the home is unlocked;
  - the signing key cannot change in a way that a device which was away can follow;
  - the format has no version to read, so a later change of format is harder;
  - each device keeps the seal's id itself, and the recovery code's key is worked out without it;
  - the parts of this note on signatures, handovers and generations are written again.

*Recommended: widen the list to name all six.*

**(f) Who is let in where a home that unlocked itself turns out to be older than a full device
remembers?** The ruling lets in the device that unlocked a restored home, or the shell where the code
was typed, until the person confirms the device list. With unattended restart on there is neither.
*Recommended: the full device on which the person answered the question, and no other.*

**(g) Should a phone unlock a home that turns out older than a full device remembers?** A phone can
compare the home only with [what the phone itself remembers](#when-the-home-is-older-than-the-device-remembers).
What it says about an older home is never taken, so its unlock does not put the home in the state a
restored home has.

- **It may, once the person says yes on the phone.** This note is written for this option. The home's
  chats come back without a computer, and the home goes by its older list until a full device links
  and compares.
- **It does not.** The phone says that the home is older, and to unlock it on a computer or with the
  recovery code. The person then waits until they are at one of those. The phone's words for an older
  home would change, and lose their **Unlock {home}**. A phone that links to a home whose list was
  already confirmed after a restore would still ask, and go on.

*Recommended: it does not. A phone leaves an older home locked*, which keeps to the rule that a phone's
claim is never taken.

## The first unit: a crate of its own

**`crates/home-seal` (`purlis-home-seal`) holds the wrapping and nothing around it.** Bytes go in and
bytes come out. It opens no file or socket, knows nothing of systemd, and depends on no other purlis
crate, so it can be built and reviewed before #10608 and #10609. It comes after
[the proof on an iPhone](#proved-before-the-crate-is-chosen).

| File | Holds |
|---|---|
| `Cargo.toml` | the crates above, with `serde`, `serde_json` and `thiserror` |
| `src/lib.rs` | the public types, and what each promises |
| `src/key.rs` | the seal's key: made, wiped when dropped, and never printed |
| `src/wrap.rs` | a copy wrapped to a public key, and opened with a private one |
| `src/sign.rs` | the signing key: a copy, a record and a handover signed, and checked. A handover's second signature, by the device that ordered it, checked against the keys the caller has pinned. Following handovers from a known key, and naming those the caller must ask about |
| `src/code.rs` | the recovery code: made, shown as words, read back, turned into its key pair, and its proof |
| `src/contents.rs` | one store, sealed and opened, with its write counter |
| `src/record.rs` | the seal's record: its shape, version and limits, and refusing what it does not know |
| `src/generation.rs` | a generation's name, which of two is older, and the next one: from the devices that stay, new keys, a handover, a record and sealed stores, for the caller to write |
| `tests/it/main.rs` and its modules | the tests below |

**Outside the crate** the change touches the root `Cargo.toml` (its member lists and the workspace
dependency) and `Cargo.lock`. It also touches `deny.toml` if a licence needs it, and the lists that
name each crate for CI if their own tests ask for the new one.

**It touches none of** `hookchannel.rs`, `hookchannel/prompts.rs`, `promptline.rs`, `hookwire.rs`,
`hookwire/spool.rs`, `secrets/seen*`, `phonereads.rs`, `homefacts.rs`, `vaults.rs`, `homechats.rs`,
`homeprojects.rs`, `hosting.rs`, `hosting/at_home.rs` or `keeping.rs`. It has no `unsafe`, no protocol
number and no store, since nothing calls it yet.

**Its tests:**

- RFC 9180's own test vectors for the suite;
- **a fixed known answer from the code's words to its key pair**: the same words and seal's id give
  the same public key in every build, so that no change to a label or a library ends a printed code
  unseen;
- a copy opens for its device, and for no other device, home, generation or place;
- a copy or a record with no signature, or another key's, is refused;
- handovers are followed over several generations. One that is missing, changed, out of order or from
  another home is refused, and an old signing key signs nothing that is taken for the new generation;
- handovers the device did not see in order are named to the caller, and none is followed until it says
  yes;
- handovers that go on from an older known key are told apart from those that go on from the newest,
  and from those that stop short of it;
- a handover names the device that ordered it only where that device's signature checks against a
  pinned key. It is still followed as before where there is none;
- after a device is left out, its old copy, the old key and its private key open nothing of the new
  generation. The same for an old recovery code;
- the next generation is made from public keys alone;
- of two generations, the older is told by the counter, and two with one count are told apart;
- a store sealed under another name, format version, generation or write counter does not open as
  this one;
- the code's copy gives a proof whose hash is the list's, and no device's copy gives one;
- a changed byte anywhere is refused, and nothing panics on bytes that make no sense;
- each single mistyped word is a mistake or a wrong code, and never another key that is accepted;
- the record holds no name, preset or freeze;
- printing any type shows no key.

**The writing around it is tested in #10610**: the home is stopped after each step of
[one change](#one-change-whole-or-not-at-all), and the next start finds one whole generation. Tested
there too:

- **a kept browser login changes with the generation**: after a change, its old key and its old file
  open nothing the home holds, and the login still works;
- **an owed freeze outlasts an older list**: with an older list put back and the home rebooted, a
  full device that was told refuses the list, and the phone is frozen again before its link is
  taken. The same for a removal;
- **a told device forgets only on proof**: a list with a higher counter, and a newer generation
  whose record still has a copy for that key, each leave the freeze remembered. So does a record of
  the same generation with no copy. A newer generation with no copy for the key ends it, and so does
  an unfreeze that names its id. An unfreeze that names another id does not;
- **a device with a step owed is never handed its copy**, by a locked home or an unlocked one;
- **step 1 is on the disk before anyone is told**: the home is stopped before each sync, and no
  answer or full device has then heard of the freeze;
- **what was left undone is finished before *unlocked***, and before any link of the device it is
  about;
- **an unlocked home is compared at every link**, also after an unlock by the code or by itself;
- **a change lost to a crash is reported as not done** by the window that asked;
- **an unfreeze cut short is finished**: the home is stopped between the list and the record, and the
  next start puts the phone's copy back;
- **a lowered preset or cap stops an unlock at once**: after step 1 the home refuses that phone an
  unlock and gives it no copy, and still lets it in for what its preset allows;
- **a device that does not sign holds nothing up**: the change goes on after 5 seconds, and the sealed
  stores take writes during the wait;
- **only a full device can say that the home is older**: what a phone sends changes neither the home's
  state nor its counter, and a phone cannot confirm the device list.

**After it, in the tickets that own them:** the stores and the unit (#10608), the device list (#10609),
then the lock itself, its answers and its screens (#10610).

## The ticket's criteria

| Criterion of #10610 | Where it is met |
|---|---|
| After a reboot it answers only *locked* until a paired device unlocks it | [What a locked home answers](#what-a-locked-home-answers) |
| Unattended restart is opt-in, with the trade-off said | [Unattended restart](#unattended-restart) |
| The recovery code unlocks, pairs no device and answers no ask | [Unlocking](#unlocking): it gives the seal's key and the proof that it was the code, and nothing else |
| A revoked key cannot unlock, nor can an old copy | [Why an old copy is useless](#why-an-old-copy-is-useless), once the second step of the removal is done. The home refuses the device from the first |
| A frozen phone cannot unlock, nor can an old copy | [Freezing and removing are done in two steps](#freezing-and-removing-are-done-in-two-steps): the home refuses the phone from the first. That a kept copy opens nothing rests on the second, which changes the seal's key |
| A locked home pairs nobody, and the code allows 10 minutes of it in a shell | [Unlocking](#unlocking). The shell's command is a later change |
| A daemon restart leaves it unlocked, and a reboot or giving up locks it | [Staying unlocked when the home restarts](#staying-unlocked-when-the-home-restarts). The start-up is a later change |
