# How a server home is sealed and unlocked

The design note for [#10610](https://github.com/purlis/purlis/issues/10610), milestone M84 · Server
home. **Nothing here is built.** It says how the rulings in [`docs/server-home.md`](server-home.md)
(*Locked after a reboot*) and [ADR 0143](adr/0143-a-home-can-run-on-a-server.md) §7 are carried out,
and changes none of them. Where this note and those differ, they are right.

It covers the seal's key, what is sealed, removing and freezing a device, what a locked home
answers, and what a phone shows. It leaves out how the host starts, how the daemon restarts and the
`purlis home unlock` command, except for what each must be given.

**Blocked by** [#10608](https://github.com/purlis/purlis/issues/10608), which makes the home's own
secret store, and [#10609](https://github.com/purlis/purlis/issues/10609), which makes the list of
several devices. Only [the crate](#the-first-unit-a-crate-of-its-own) can be built before them.

## In short

- **One random key, the seal's key, encrypts the secret store and the device list.**
- **The home keeps one wrapped copy of that key for each device that may unlock, and one for the
  recovery code.** Each is wrapped to a public key, so the home can make a new copy with neither the
  device nor the code there.
- **A device unlocks by opening its own copy** and sending the seal's key back over its link.
- **Taking a right to unlock away makes a new seal's key** and encrypts everything again under it. A
  copy of the old key then opens nothing the home holds.
- **No phone can unlock yet.** The phone says so, and says what can.

## The keys

| Key | What it is | Where it is |
|---|---|---|
| **The seal's key** | 32 random bytes, made by the home. A new one for each *generation* of the seal | unlocked: the home's memory, and the memory systemd holds for it. Locked: nowhere on the server, but wrapped |
| **A device's unlocking key** | a P-256 key pair, made by the device for one home and used for nothing else | the private half on the device. The public half at the home |
| **The recovery code's key** | a P-256 key pair worked out from the code | the private half nowhere: it is worked out when the code is typed. The public half **inside** the seal |

**The recovery code has a key pair because the seal's key changes when the code is not there.** With a
key made straight from the code, removing a device would need the person to type the code again. The
public half is used only while the home is unlocked, so it stays inside the seal, and the list of
what is outside stays as ruled.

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

### The recovery code

- **128 random bits, shown as 12 words** from the BIP-39 English list. The words carry a 4-bit
  checksum, so most typing mistakes are named as a mistake and not as a wrong code. That matters
  because the code is typed unseen. Only the list and the checksum are used, and nothing else of
  BIP-39.
- **From the code to its key pair:** HKDF-SHA256 over the 128 bits, with the seal's id as salt and a
  label of its own, gives 32 bytes. HPKE's own `DeriveKeyPair` turns those into the key pair.
- **No slow password hash.** Those protect secrets that people choose. This one is random, and its
  strength is its 128 bits.
- **A new code is a new generation**, so the old code ends with the old key.

### What the seal's key encrypts

- **Each sealed store is one XChaCha20-Poly1305 message**, with a new random 24-byte nonce at each
  write. It is bound to the store's name, the seal's id and the generation.
- **The seal's key encrypts the contents themselves.** There is no second key between the two: one
  that stayed the same while its wrapping changed would still open the store for whoever had kept
  it. The stores are small, so encrypting them whole costs nothing a person would notice.

## What is sealed, and what is not

| | Where | Tier |
|---|---|---|
| **Sealed:** the home's own secret store | made and named by #10608 | as #10608 names it |
| **Sealed:** the device list: each device's name, rights, preset, freeze and keys, a frozen phone's unlocking key and the recovery code's public key included | `<config>/home-sealed/<generation>/devices` | Machine, device-bound |
| **Outside:** the seal's record | `<config>/home-seal.json` | Machine, device-bound |
| **Outside:** the home's link key, and the route's setting | as #10608 and `route.json` have them | as they are |
| **Outside, only with unattended restart on:** the seal's key itself | `<config>/home-seal-key` | Machine, device-bound |
| **Memory only:** the seal's key while unlocked | the home, and systemd's descriptor store | none, never a file |
| **On a full device:** its private unlocking key | its keychain, one item for each home | Keyring |

**The seal's record holds what the ruling lists, and nothing more:**

- the format's version, the seal's id and the current generation;
- for each paired device, its public link and device keys;
- for each device that may unlock, its public unlocking key and its wrapped copy;
- the recovery code's wrapped copy.

It has no name, preset or freeze. A phone that is frozen, or whose preset does not let it unlock, is
there with its link and device keys alone. The two look the same.

**These rows go into [`docs/plane-format.md`](plane-format.md) in the change that first writes
them**, with their tiers, as ADR 0069 asks. Every path here is `0600` in a folder of the user's own,
written whole and synced, then renamed into place. A chat's sandbox is refused all of them, reading
and writing, as it is `phones.json`.

**Two exceptions for backup** ([#10613](https://github.com/purlis/purlis/issues/10613)). ADR 0069 has
a backup carry each Machine store. `home-seal-key` is never copied. The seal's record is copied
without the phones, as ruled.

## Setting it up

1. The home makes the seal's id, the first seal's key and the recovery code.
2. The window that is setting it up makes its unlocking key and sends the public half.
3. The person is shown the code once, and says that they have it.
4. The home writes the sealed stores, then the record.

**Until step 4 the home is not one that locks**, and says so. After it, the key that #10608 kept on the
server is deleted, and was never the seal's key: the contents were encrypted under a new one.

A full device paired before this has no unlocking key. It makes one the next time it links to the
unlocked home, and the home adds a copy for it. Until then, that device can't unlock.

## Unlocking

1. A device links, and proves its link and device keys as it does today.
2. The home answers *locked*, with the seal's id, the generation, and that device's wrapped copy where
   it has one.
3. The device opens the copy and sends the seal's key back over the same link.
4. **The home checks the key by opening the device list with it.** There is no other check to keep in
   step.
5. The home reads the device's record in the list. One that may not unlock is refused, and the home
   stays locked.
6. The home opens the secret store, hands the key to systemd to hold, answers *unlocked*, and brings
   its chats back.

- **The code takes the same path from step 4.** The command works out the key pair from the words,
  opens the code's copy and gives the home the seal's key. The home notes that the code did it, which
  is what allows the 10 minutes of pairing in that shell, and nothing else.
- **Two devices at once:** the second is told that the home is unlocked.
- **A device remembers the newest generation it has opened.** If the home shows an older one, as
  after a restore, the device says so and asks before it sends anything.
- **A store that does not open is never replaced by an empty one.** The home stays locked, says
  which store could not be read, and leaves the file as it is. The way back is a backup.

### Staying unlocked through a restart

The host already gives systemd a sealed memory file to hold for each chat
(`crates/host/src/keeping.rs`). The seal's key is one more, under a name of its own, by the same
functions. A restart, a crash or an update hands it to the next host. A reboot, a stopped service,
and a service systemd has given up on each drop it, so each locks the home. The unit must keep
systemd's default for `FileDescriptorStorePreserve=`, since `yes` would keep the key past a stop.

### Unattended restart

Turned on from a full device, it writes the seal's key to `home-seal-key`. The switch says:

> **Unlock by itself after a restart**
> The key that opens this home's secrets is then kept on the server. Anyone who can read the
> server's disk can open them.

**Turning it off makes a new generation**, and does not only delete the file. A copy of the file
then opens nothing the home holds.

## Taking a right to unlock away

**Each of these makes a new generation of the seal:**

- a device is removed, or removes itself;
- a phone is frozen;
- a phone's preset, or a policy's cap on presets, no longer lets it unlock;
- a device's unlocking key is replaced by another, as when a phone pairs again;
- a new recovery code is made;
- unattended restart is turned off.

Adding a device, unfreezing a phone and raising a preset only add a copy of the current key. A frozen
phone's public unlocking key stays in the sealed list, so unfreezing asks nothing of the phone. A
phone past its daily cap keeps its copy, as ruled.

### One change, whole or not at all

1. Hold every write to the sealed stores.
2. Make a new seal's key. Write each sealed store, with the device already gone or frozen in the list,
   into a folder for the new generation. Sync it.
3. Give systemd the new key to hold beside the old one, and wait until it has it.
4. **Write the new record in the old one's place.** This one rename is the change. The record names the
   generation, so it names which folder counts.
5. Let go of the old key, delete the old folder, and end the device's open links.
6. Only then answer *removed* or *frozen*.

- **A crash before step 4 leaves the old generation whole**, and one after it the new. The next host
  finds both keys in systemd's hands, uses the one that opens the record's generation, and clears the
  rest.
- **A step that fails leaves everything as it was**, and the person is told that the device was
  **not** removed. A full disk is the likely case.
- **With unattended restart on**, `home-seal-key` names its generation, and the new one is written
  before step 4. The old one goes in step 5.

### Why an old copy is useless

| Someone kept | Against the home as it is now |
|---|---|
| the device's old wrapped copy | it opens to an old key |
| the old seal's key itself | nothing is encrypted under it any more |
| the device's private unlocking key | no copy is wrapped to it |
| the old recovery code | its copy is gone, and it opens only an old key |

**A backup made before the change still opens for the removed device**, as `docs/server-home.md` says.
Removing a device names those backups.

**A locked home can't remove or freeze anyone**, because the list is sealed. The person unlocks it
first.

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

An unlock is answered in one of four ways:

| Answer | When |
|---|---|
| *unlocked* | the key opened the list, and this device may unlock |
| *another generation* | the key is of an older one. The device takes the current copy and tries once more |
| *not allowed* | the list says that this device may not unlock |
| *can't be read* | a sealed store is damaged. The home stays locked, and says which |

**Nothing else changes a locked home.** It starts no chat, sends no notice, pairs nobody, and runs no
waiting root action. It keeps no request for later: a client asks again once it is unlocked. How the
answers are framed, and their protocol version, belong to the ticket that builds them.

## What the person sees

Words follow [`docs/ui-copy.md`](ui-copy.md). `{home}` is the name the device already knows, since a
locked home gives none.

### On a phone

**Today no phone can unlock.** The presets that would allow it have no ticket, so every phone gets
*locked* and nothing to open. Its screen for that home shows this and nothing else:

> **{home} is locked**
> Its chats start again once you unlock it. This phone can't unlock it. Unlock it in purlis on your
> computer, or with your recovery code on the server.
>
> **Check again**

- **There is no Unlock button**, not even one that is off. The phone can do nothing here but look
  again.
- **It is not *Out of reach*.** The home answered. The two have different ways out, so they never
  share words.
- **With several homes**, only this one's rows say *Locked*. The others go on.
- **What the phone last read from this home is hidden while it is locked**, and is back after the
  unlock.
- **A Deny the phone was keeping to send** stays on the phone, as it does when the home is out of
  reach.

**Once presets exist**, a phone at Standard or Full has **Unlock**, which asks for Face ID, and the
line *This phone can't unlock it* goes. A phone at Read and answer, or a frozen one, keeps the screen
above. The home does not say which of the two it is.

### In the window

| Where | Words |
|---|---|
| the home's row | *{home} is locked.* **Unlock** |
| while it unlocks | *Unlocking {home}…* |
| this computer has no copy | *This computer can't unlock {home} yet. Unlock it from another computer, or with your recovery code on the server.* |
| this computer's key is gone | *This computer no longer has its key for {home}. Unlock it from another computer, or with your recovery code on the server.* |
| the home shows an older generation | *{home} is older than when this computer last opened it, as after a restore. Unlock it only if you restored it.* **Unlock** · **Cancel** |
| a store can't be read | *purlis could not unlock {home}: its {store} can't be read. Restore it from a backup.* |
| a removal failed | *{device} was not removed: {reason}* |

## The tools

| For | Tool | Why this one |
|---|---|---|
| wrapping | the `hpke` crate (RFC 9180) | a published standard, with test vectors. Apple's CryptoKit has it too, for the phone |
| encrypting the stores | `chacha20poly1305` (XChaCha20-Poly1305) | already in the tree through `snow`. Random nonces are safe at its nonce size |
| deriving the code's key | `hkdf` and `sha2` | already in the tree |
| the code's words | the `bip39` crate, for its list and checksum | a known list of words that are hard to confuse |
| random bytes, and wiping keys | `getrandom`, `zeroize` | as purlis uses them today |
| holding the key through a restart | systemd's descriptor store | built for this, and in use |

No construction here is purlis's own. **`hpke` and `bip39` would be new to the tree.** The build
ticket checks their versions, licences (`cargo deny`), upkeep and any published review before it adds
them. It also proves on a device that CryptoKit's HPKE opens a copy with a Secure Enclave key.

## Trade-offs

| Chosen | What it costs | Instead of |
|---|---|---|
| Encrypt everything again when a right goes | a removal writes every sealed store | wrapping a lasting inner key, which a kept copy would still open |
| A key pair for the recovery code | one step more to work out | a key straight from the code, which needs the code at every removal |
| The device opens its copy and sends the key | the seal's key is on the device for a moment | the home sending a challenge: it holds nothing that could check the answer and open the stores |
| P-256 for all | none of X25519's simplicity | a second suite for computers |
| A full device's key in its keychain | weaker than secure hardware | the Mac's Secure Enclave. It can come later with no change of format: the device gives a new key |
| HPKE | a new crate | `age`, whose own recipients are X25519, so the Secure Enclave needs a plugin; or sealed boxes, for the same reason |
| 12 words | longer to print than letters and digits | 26 letters and digits, which are easier to get wrong unseen |
| The key in a file for unattended restart | the disk alone then opens the secrets, as the switch says | binding it to a TPM (`systemd-creds`), which many servers lack. It could be added later |

## The first unit: a crate of its own

**`crates/home-seal` (`purlis-home-seal`) holds the wrapping and nothing around it.** Bytes go in and
bytes come out. It opens no file or socket, knows nothing of systemd, and depends on no other purlis
crate, so it can be built and reviewed before #10608 and #10609.

| File | Holds |
|---|---|
| `Cargo.toml` | the crates above, with `serde`, `serde_json` and `thiserror` |
| `src/lib.rs` | the public types, and what each promises |
| `src/key.rs` | the seal's key: made, wiped when dropped, and never printed |
| `src/wrap.rs` | a copy wrapped to a public key, and opened with a private one |
| `src/code.rs` | the recovery code: made, shown as words, read back, and turned into its key pair |
| `src/contents.rs` | one store, sealed and opened |
| `src/record.rs` | the seal's record: its shape, version and limits, and refusing what it does not know |
| `src/generation.rs` | the next generation: from the devices that stay, a new key, record and sealed stores, for the caller to write |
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
- after a device is left out, its old copy, the old key and its private key open nothing of the new
  generation. The same for an old recovery code;
- the next generation is made from public keys alone;
- a changed byte anywhere is refused, and nothing panics on bytes that make no sense;
- each single mistyped word is a mistake or a wrong code, and never another key that is accepted;
- the record holds no name, preset or freeze;
- printing any type shows no key.

**After it, in the tickets that own them:** the stores and the unit (#10608), the device list (#10609),
then the lock itself, its answers and its screens (#10610).

## The ticket's criteria

| Criterion of #10610 | Where it is met |
|---|---|
| After a reboot it answers only *locked* until a paired device unlocks it | [What a locked home answers](#what-a-locked-home-answers) |
| Unattended restart is opt-in, with the trade-off said | [Unattended restart](#unattended-restart) |
| The recovery code unlocks, pairs no device and answers no ask | [Unlocking](#unlocking): it gives the seal's key and nothing else |
| A revoked key can't unlock, nor can an old copy | [Why an old copy is useless](#why-an-old-copy-is-useless) |
| A frozen phone can't unlock, nor can an old copy | the same: a freeze makes a new generation |
| A locked home pairs nobody, and the code allows 10 minutes of it in a shell | [Unlocking](#unlocking). The shell's command is a later change |
| A daemon restart leaves it unlocked, and a reboot or giving up locks it | [Staying unlocked through a restart](#staying-unlocked-through-a-restart). The start-up is a later change |
