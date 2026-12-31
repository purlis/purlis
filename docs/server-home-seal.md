# How a server home is sealed and unlocked

The design note for [#10610](https://github.com/purlis/purlis/issues/10610), milestone M84 · Server
home. **Nothing here is built.** It says how the rulings in [`docs/server-home.md`](server-home.md)
(*Locked after a reboot*) and [ADR 0143](adr/0143-a-home-can-run-on-a-server.md) §7 are carried out,
and changes none of them. Where this note and those differ, they are right. What only the person can
settle is in [Open questions for the person](#open-questions-for-the-person).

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
- **No phone can unlock yet.** The phone says so, and says what can.

## The keys

| Key | What it is | Where it is |
|---|---|---|
| **The seal's key** | 32 random bytes, made by the home. A new one for each *generation* of the seal | unlocked: the home's memory, and the memory systemd holds for it. Locked: nowhere on the server, but wrapped |
| **A device's unlocking key** | a P-256 key pair, made by the device for one home and used for nothing else | the private half on the device. The public half at the home |
| **The recovery code's key** | a P-256 key pair worked out from the code | the private half nowhere: it is worked out when the code is typed. The public half **inside** the seal |
| **The home's signing key** | an Ed25519 key pair, used only for the seal's record, its copies and the next signing key. A new one for each generation | the private half **inside** the seal. The public half on each device, first pinned at pairing |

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

A device paired before the seal was made is sent the public half when it next links to the unlocked
home, as it gives its unlocking key.

### The signing key changes with the generation

**Each generation has a signing key of its own, and the one before it signs the new public half.**
That signature is a *handover*. It covers a label of its own, the seal's id, both generations and the
new public half. So a signing key kept from before a change signs nothing for a device that has
followed the change.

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

**A known limit: a handover proves only that the old key signed it.** Whoever holds an old signing key
can sign a different next key, and a device still on that key's generation can't tell the two apart by
the signature. That is why a device asks before it follows a handover it did not see in order. The
link it had open at the change is what ties the new key to the home, and a device that was away has
no such tie. The person does: they know whether they removed or froze a device, or made another
[change that needs a new generation](#taking-a-right-to-unlock-away). The question lowers this limit
and does not remove it, since it rests on the person's answer.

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
  treated as [one that can't be read](#unlocking).
- **The counters are lost at a reboot, and that is a limit.** They last as long as the key does in
  memory, and then start again from what the stores say. So after a reboot the home can't tell that a
  store is behind within one generation. An older generation is still told, by the one a device
  remembers. So is a list from before a freeze that still owes its second step, since
  [a full device remembers that freeze](#a-full-device-remembers-an-owed-freeze).
- **The seal's key encrypts the contents themselves.** There is no second key between the two: one
  that stayed the same while its wrapping changed would still open the store for whoever had kept
  it. The stores are small, so encrypting them whole costs nothing a person would notice.

## What is sealed, and what is not

**Every sealed store lives at `<config>/home-sealed/<generation>/<name>`.** This is a demand on
#10608 too, for the secret store it makes: the record names one generation, so
[one rename](#one-change-whole-or-not-at-all) moves all of them together. A sealed store kept
anywhere else would need a change of its own, and could be left behind under an old key.

| | Where | Tier |
|---|---|---|
| **Sealed:** the home's own secret store, the signing key's private half included | `<config>/home-sealed/<generation>/secrets`. #10608 makes it and settles its name | Machine, device-bound |
| **Sealed:** the device list: each device's name, rights, preset, freeze and keys, a frozen phone's unlocking key, the recovery code's public key and the hash of its proof included | `<config>/home-sealed/<generation>/devices` | Machine, device-bound |
| **Outside:** the seal's record | `<config>/home-seal.json` | Machine, device-bound |
| **Outside:** the home's link key, and the route's setting | as #10608 and `route.json` have them | as they are |
| **Outside, only with unattended restart on:** the seal's key itself | `<config>/home-seal-key.<generation>` | Machine, device-bound, never copied by a backup |
| **Memory only:** the seal's key and the write counters while unlocked | the home, and systemd's descriptor store | none, never a file |
| **On a full device:** its private unlocking key, the home's public signing keys it has pinned, the newest generation it has opened, and any freeze still owed | its keychain, one item for each home | Keyring |
| **On a phone that may unlock:** its private unlocking key | its Secure Enclave | (the phone) |
| **On a phone that may unlock:** the home's public signing keys it has pinned, and the newest generation it has opened | its Keychain, on this device only | (the phone) |

**The seal's record holds what the ruling lists, and what it needs to be read:**

- the format's version, the seal's id, the current generation, the signatures and the handovers;
- for each paired device, its public link and device keys;
- for each device that may unlock, its public unlocking key and its wrapped copy;
- the recovery code's wrapped copy.

It has no name, preset or freeze. A phone that is frozen, or whose preset does not let it unlock, is
there with its link and device keys alone. The two look the same.

**These rows go into [`docs/plane-format.md`](plane-format.md) in the change that first writes
them**, with their tiers, as ADR 0069 asks. Every path here is `0600` in a folder of the user's own,
written whole and synced, then renamed into place. A chat's sandbox is refused all of them, reading
and writing, as it is `phones.json`.

**The same change adds an amendment to ADR 0069**, a file of its own:
`docs/adr/0069/<yyyy-mm-dd>-a-server-homes-seal-key-may-be-a-machine-file.md`. That record keeps key
material in the Keyring tier and has a backup carry each lasting Machine store. The amendment says
two things:

- `home-seal-key.<generation>` is Machine and is **never copied**, by a backup or anything else;
- it is a raw key in a Machine file, allowed only while unattended restart is on, since a server with
  no desktop session has no keyring.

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
| **A browser's kept logins** | `<data>/browser-logins/`, sealed under a key in the keyring | that key is sealed, in the home's secret store. The files stay where they are | #10628 |
| **The keys purlis signs with**: a policy's acceptance, and a chat's commits | the keyring | sealed, in the home's secret store | #10631, #10626 |
| **The home's link key** | the keyring. On a runner, a file | outside, as ruled. Sealed in a backup | #10608 |

## Setting it up

**The seal is made before anything is signed in.** A sign-in kept before it would have been written to
the disk under a key the server held, and [a disk can keep old blocks](#a-device-removed-as-lost). So
the guided setup (#10612) makes the seal first, then signs in the forge and the harness.

1. The home looks at [where the key could reach a disk](#the-key-in-memory), and says what to change.
2. The home makes the seal's id, the first seal's key, the first signing key and the recovery code.
3. The window that is setting it up makes its unlocking key and sends the public half. It is given
   the public signing key to pin.
4. The person is shown the code once, to print. The window then hides it and asks for some of its
   words back, by their place: *Type words 3, 7 and 11*. The home picks the places. A wrong word is
   named, and the code can be shown again until this is done.
5. The home writes the sealed stores, then the record.

**Until step 5 the home is not one that locks**, and says so. Setup that stops before it leaves no
seal, and starts again with a new code. After it, the key that #10608 kept on the server is deleted.
It was never the seal's key: the contents were encrypted under a new one.

A full device paired before this has no unlocking key. It makes one the next time it links to the
unlocked home, and the home adds a copy for it. Until then, that device can't unlock.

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
   [freeze it remembers as owed](#a-full-device-remembers-an-owed-freeze).
5. **The home checks the key by opening the sealed stores with it.** There is no other check to keep
   in step. Where none opens, the key is wrong. Where some open and one does not, the key is right and
   that store can't be read.
6. The home checks the record's signature and reads the device's own record in the list. One that may
   not unlock is refused, the home stays locked, and it wipes the key.
7. The home hands the key to systemd to hold, answers *unlocked*, and brings its chats back.

- **The code takes the same path from step 5.** The command works out the key pair from the words,
  opens the code's copy, and gives the home the seal's key and the proof. **The home notes that the
  code did it only when the proof's hash is the one in the sealed list.** That note is what allows the
  10 minutes of pairing in that shell, and nothing else.
- **Two devices at once:** the second is told that the home is unlocked.
- **A store that does not open is never replaced by an empty one.** The home stays locked, wipes the
  key, says which store could not be read, and leaves the file as it is. The way back is a backup.

### What the key travels in

**The seal's key is sent only inside a session with forward secrecy**, so that a recording of the
link and a key taken later don't give it.

| Route | The layer that gives it |
|---|---|
| **SSH** | the Noise `XX` handshake between the device's link key and the home's, run inside the SSH stream that `purlis bridge` carries (ADR 0078 §3). SSH's own encryption is around it and is not what this rests on. #10609 must keep that handshake on this route |
| **A phone's route** | the Noise `XK` handshake (ADR 0136 §3). The key goes only after the handshake is complete, never in its first message |
| **A shell on the server** | none is needed: the command and the home are on one machine, over the home's local socket |

### When the home is older than the device remembers

**A device remembers the newest generation it has opened**, its counter and its random value. A home
is older when its counter is lower. It is treated the same in two other cases: the counter is equal
and the random value is not, or the handovers go on from an older key the device knows and not from
its newest. The second is what a restored home looks like to a device that did not unlock it.

The device checks the copy with the key it pinned for that generation, or with one the handovers lead
to from there.

1. The device says so before anything is opened, and asks. The person goes on only if they restored
   the home.
2. The device sends the key, and with it the generation it remembers.
3. **The home goes into the state a restored home has**, as ruled: only the device that unlocked it is
   let in until the person confirms the device list.
4. Confirming makes a new generation. **Its counter is one more than the higher of the two**: the
   home's own, and the one the device remembered. The restored home's signing key signs the handover.
5. The device then remembers that new generation, and pins its key, in place of the old. Until
   step 4 is done it keeps both the generation it remembered and that the person accepted this
   restore, so it does not ask twice about the same one.
6. **Each other device that had gone further than the backup asks once too**, when it next links, and
   then follows the new handover.

### A restored home's first unlock

A restored home has no link key until it is unlocked, as ruled, so the link above can't be proved the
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
  that the key could be written to the disk, and how to turn swap off. Where it can't tell, it says
  that. The home looks again at each start.
- **The home's process writes no dump that holds the key**: a core limit of 0 in its unit and in the
  process, and the process marked as not dumpable. A crash report purlis itself makes leaves the
  key's memory out.
- **A chat's sandbox can't read the home's entries in `/proc`**: not its memory, environment or open
  descriptors. The build proves it with a test on each sandbox a chat can have.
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

### One change, whole or not at all

1. Hold every write to the sealed stores.
2. Make a new seal's key and a new signing key, and sign the handover with the old one. Write each
   sealed store, with the device already gone or frozen in the list, into a folder for the new
   generation. With unattended restart on, write the new `home-seal-key.<generation>` beside the old
   one. Sync each file, and each folder that holds one.
3. Give systemd the new key to hold beside the old one, and wait until it has it.
4. **Write the new record in the old one's place.** This one rename is the change. The record names the
   generation, so it names which folder and which key file count.
5. **Sync the folder that holds the record.** Until then a power cut could bring the old record back,
   so nothing is deleted before it.
6. End the device's open links.
7. **Open the new generation from the disk**, by the code a start uses: the record, its signature and
   every sealed store. Only then let go of the old keys, delete the old folder and key file, and send
   the handover to the devices that are linked.
8. Only then answer *removed* or *frozen*.

- **A crash before step 4 leaves the old generation whole**, and one after step 5 the new. Between
  them it is one or the other, and both are still there.
- **After a crash, the next start does step 7.** It finds both keys in systemd's hands, uses the one
  that opens the generation the record names, and opens every store. It deletes the other generation
  only after that. After a reboot, this waits for the unlock.
- **The old generation is never kept for longer than that check.** A copy kept from before must open
  nothing on the server, as ruled, and an old folder is something an old key opens.
- **A step that fails before the rename leaves everything as it was**, and the person is told that the
  device could not be removed. A full disk is the likely case.
- **A sync that fails after the rename deletes nothing.** Both generations and both keys stay, the
  answer is not yet *removed*, and the home tries steps 5 to 8 again.

### Freezing is done in two steps

A freeze is asked for in a hurry, and a new generation needs room on the disk. So the part that stops
the phone comes first, and is small:

1. **The phone is marked frozen in the current list, and its links are ended.** This is one small
   write, whole or not at all. From here the home refuses the phone everything, an unlock included,
   since the list is read before one is taken (step 6 of [Unlocking](#unlocking)).
2. **The home makes the new generation**, as above. The same write that marked the phone noted that
   this is owed. The home tries again by itself as room comes free.

**A start that finds the note does the freeze again, before it takes any phone's link**: it marks the
phone, then makes the new generation. After a reboot that is as soon as the home is unlocked. Where
the disk is still full, the phone stays refused and the step stays owed. The note is read from the
list, so by itself it has [the limit the counters have](#what-the-seals-key-encrypts). A full device's
memory of the freeze covers that.

**The answer says which step is done**: *frozen, one step left*, or *frozen*. An unfreeze before
step 2 is done takes the mark and the note away together.

A removal has no such first step: its device is gone from the list only in the new generation. A
person whose disk is full frees some space and removes it again.

#### A full device remembers an owed freeze

**The home tells each full device of an owed freeze**: those linked when step 1 is written, and any
other when it next links. It names the phone, the generation and the list's write counter at the
freeze. The device keeps this in its keychain, so it outlasts a restart of the device and a reboot of
the home.

- **The device refuses a device list from before the freeze**: one of the same generation whose write
  counter is lower than the one it remembers. It compares at each link to the unlocked home, and
  sends what it remembers with the key when it unlocks one.
- **On a refusal, the home does the freeze again before it takes any phone's link**, and ends those
  that are open. Its list's counter then goes on from the higher of the two. The device says what
  happened, and takes the list once the phone is marked in it.
- **The device forgets the freeze** when it has followed the handover to a newer generation, which
  ends the phone's copy, or when the home shows it a list with a higher counter in which the phone was
  unfrozen.
- **It works only through a full device that was told.** A home unlocked by the recovery code, or by
  a device that was not, relies on the note alone until one that was told links.

### Why an old copy is useless

| Someone kept | Against the home as it is now |
|---|---|
| the device's old wrapped copy | it opens to an old key |
| the old seal's key itself | no store the home has is encrypted under it. [Old blocks on the disk may be](#a-device-removed-as-lost) |
| the device's private unlocking key | no copy is wrapped to it |
| an old signing key | a device that has followed the handover checks with a newer one. One that has not [asks the person first](#the-signing-key-changes-with-the-generation) |
| the old recovery code | its copy is gone, and it opens only an old key |

**A backup made before the change still opens for the removed device**, as `docs/server-home.md` says.
Removing a device names those backups.

**A locked home can't remove or freeze anyone**, because the list is sealed. The person unlocks it
first.

### A device removed as lost

A new generation changes what the home has now. It does not reach two things:

- **Old blocks.** A deleted file can stay on an SSD, in a snapshot of the disk or in the provider's
  copy of it, encrypted under the old key.
- **The sign-ins themselves.** A token stays valid at the forge or the harness's vendor until it is
  renewed or revoked there. Encrypting it again does not change it.

**So removing a device asks whether it was lost.** If it was, the home offers to renew each sign-in it
keeps, the forge's and each harness's, and lists the vault values to change, which only the person can
do. The offer can be left for later, and stays on the home's page until it is done or dismissed.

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
| *can't be read* | the key is right, but a sealed store does not open or the record's signature does not check. The home says which |

- **A locked home can only compare the generation the device names** with the one in its record. It
  can't tell from the key which generation that key is of.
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
> Its chats start again once it is unlocked. This phone can't unlock it. Unlock it in purlis on your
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
the line *This phone can't unlock it* goes. A phone at Read and answer, or a frozen one, keeps the
screen above. The home does not say which of the two it is.

### In the window

| Where | Words |
|---|---|
| the home's row | *{home} is locked.* **Unlock {home}** |
| while it unlocks | *Unlocking {home}…* |
| this computer has no copy | *This computer can't unlock {home} yet. Unlock it from another computer, or run `purlis home unlock` on the server and type your recovery code.* |
| this computer's key is gone | *This computer no longer has its key for {home}. Unlock it from another computer, or run `purlis home unlock` on the server and type your recovery code.* |
| the copy's signature does not check | *purlis did not unlock {home}: the answer is not signed by the home this computer paired with. Check that it is the right server.* |
| the home is older, or was restored | *{home} went back to an older state after this computer last opened it, as after a restore. Unlock it only if you restored it.* **Unlock {home}** · **Cancel** |
| the home's signing key changed while this computer was away | *{home} changed its signing key while this computer was away, as after a device is removed or frozen. Unlock it only if you made such a change.* **Unlock {home}** · **Cancel** |
| the device list is from before a freeze | *{home}'s list of devices was from before {device} was frozen, so purlis is freezing it again.* |
| the key was wrong | *purlis could not unlock {home}: this computer's key does not open it. Unlock it from another computer, or run `purlis home unlock` on the server and type your recovery code.* |
| the secrets can't be read | *purlis could not unlock {home}: its secrets can't be read. Restore it from a backup.* |
| the device list can't be read | *purlis could not unlock {home}: its list of devices can't be read. Restore it from a backup.* |
| the record's signature does not check | *purlis could not unlock {home}: its record of who may unlock it was changed outside purlis. Restore it from a backup.* |
| a removal failed, the disk full | *purlis could not remove {device}: the server's disk is full. Free some space, then remove it again.* |
| a removal failed, any other reason | *purlis could not remove {device}: {reason}. Remove it again.* |
| a freeze is half done | *{device} is frozen. One step is left, because the server's disk is full. Free some space, and purlis finishes it.* |
| a freeze failed | *purlis could not freeze {device}: the server's disk is full. Free some space, then freeze it again.* |
| a device was removed as lost | *{device} is removed. What it could open before may still be on old copies of the server's disk, so renew the sign-ins {home} uses.* **Renew sign-ins…** · **Dismiss** |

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
the Secure Enclave and needs Face ID, opens a copy wrapped with the suite above. The format can't
change cheaply once homes have it, so this comes before the crate.

- **If it opens**, the phone uses CryptoKit.
- **If it does not, the fallback is** the key agreement (ECDH) in the Secure Enclave, and HPKE's key
  schedule in software from its result. The format is the same, so nothing on the server changes. The
  crate must then take a shared secret it did not compute, or the phone needs another piece of code
  for that part. That is why the choice waits.
- **The floor is iOS 17**, the first with CryptoKit's HPKE, and already the app's own. The fallback
  needs no higher one.

## Trade-offs

| Chosen | What it costs | Instead of |
|---|---|---|
| Encrypt everything again when a right goes | a removal writes every sealed store | wrapping a lasting inner key, which a kept copy would still open |
| Delete the old generation once the new one has been opened from the disk | no old generation to go back to if the disk fails later: the way back is a backup | keeping it until the next start, which could be months, with an old key still opening it |
| A key pair for the recovery code | one step more to work out | a key straight from the code, which needs the code at every removal |
| The device opens its copy and sends the key | the seal's key is on the device for a moment | the home sending a challenge: it holds nothing that could check the answer and open the stores |
| A seal in software | what is on the disk alone can't tell the home from a full copy of its disk: [question (a)](#open-questions-for-the-person) | a TPM or a cloud's own key service, which many servers lack |
| P-256 for all | none of X25519's simplicity. And a large quantum computer, if one is built, could open a record someone had kept | a second suite for computers; or a post-quantum one, which every phone's Secure Enclave would have to hold. The format's version leaves room for it |
| The format's version in every label, the code's HKDF label included | a new version needs a new copy for each device and the code | one label for ever, where two formats could read each other's keys |
| A record that can be read while locked | it shows how many devices are paired, and for each whether it may unlock | hiding both, when the home must find a device's copy before it is open |
| A full device's key in its keychain | weaker than secure hardware | the Mac's Secure Enclave. It can come later with no change of format: the device gives a new key |
| HPKE | a new crate | `age`, whose own recipients are X25519, so the Secure Enclave needs a plugin; or sealed boxes, for the same reason |
| 12 words | longer to print than letters and digits | 26 letters and digits, which are easier to get wrong unseen |
| The key in a file for unattended restart | the disk alone then opens the secrets, as the switch says | binding it to a TPM (`systemd-creds`), which many servers lack. It could be added later |

## Open questions for the person

None of these is decided. Each has a recommendation.

**(a) Should a device be able to tell a copy of the server's disk from the locked home itself?** The
link key is outside the seal by ruling, so it is on the disk.

- **What a locked home can prove:** that it holds the link key the device knows, and that the copy it
  gives was signed by the home the device paired with.
- **What it can't prove:** that it is the server itself and not a copy of its disk. All it can use
  while locked is on that disk. A secret inside the seal can't be used before the seal's key arrives,
  so it can't be the proof.

*Recommended: the proof comes from outside the disk. Either a key in the machine's own hardware, a TPM
or a Secure Enclave, or a pin the person confirms on a device.* Many servers have no TPM, and a pin is
one more thing to do at an unlock. Either one adds to what the ruling says a locked home answers.

**(b) Which stores count as *the secret stores*?** The ruling names no list. [The
table](#every-store-that-holds-a-secret) leaves two unsealed: a harness's own sign-in files, and a
plain-file vault. *Recommended: seal every store the table names*, the link key aside, which is ruled.
A harness reads its sign-in from a file, so sealing it means that the home gives the harness a file in
memory while unlocked, and keeps what the harness writes there.

**(c) How is the key kept out of swap and dumps?** The [checks](#the-key-in-memory) find swap and turn
dumps off. They don't stop the system from moving the key's memory to swap. *Recommended: allow
`mlock`, confined to one small module with its own tests.* That is a ninth place for `unsafe`, which
is the person's to rule (`AGENTS.md`). It covers the home's own copy. The one systemd holds still
rests on the swap check.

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
| `src/sign.rs` | the signing key: a copy, a record and a handover signed, and checked. Following handovers from a known key, and naming those the caller must ask about |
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
- a copy opens for its device, and for no other device, home, generation or place;
- a copy or a record with no signature, or another key's, is refused;
- handovers are followed over several generations. One that is missing, changed, out of order or from
  another home is refused, and an old signing key signs nothing that is taken for the new generation;
- handovers the device did not see in order are named to the caller, and none is followed until it says
  yes;
- handovers that go on from an older known key are told apart from those that go on from the newest;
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
[one change](#one-change-whole-or-not-at-all), and the next start finds one whole generation.
An owed freeze is tested there too: with an older list put back and the home rebooted, a full device
that was told refuses the list, and the phone is frozen again before its link is taken.

**After it, in the tickets that own them:** the stores and the unit (#10608), the device list (#10609),
then the lock itself, its answers and its screens (#10610).

## The ticket's criteria

| Criterion of #10610 | Where it is met |
|---|---|
| After a reboot it answers only *locked* until a paired device unlocks it | [What a locked home answers](#what-a-locked-home-answers) |
| Unattended restart is opt-in, with the trade-off said | [Unattended restart](#unattended-restart) |
| The recovery code unlocks, pairs no device and answers no ask | [Unlocking](#unlocking): it gives the seal's key and the proof that it was the code, and nothing else |
| A revoked key can't unlock, nor can an old copy | [Why an old copy is useless](#why-an-old-copy-is-useless) |
| A frozen phone can't unlock, nor can an old copy | [Freezing is done in two steps](#freezing-is-done-in-two-steps): refused from the first, and its copy ends with the second |
| A locked home pairs nobody, and the code allows 10 minutes of it in a shell | [Unlocking](#unlocking). The shell's command is a later change |
| A daemon restart leaves it unlocked, and a reboot or giving up locks it | [Staying unlocked when the home restarts](#staying-unlocked-when-the-home-restarts). The start-up is a later change |
