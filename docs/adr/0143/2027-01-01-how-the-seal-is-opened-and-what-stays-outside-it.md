# How the seal is opened, and what stays outside it, 2027-01-01

Amends [ADR 0143](../0143-a-home-can-run-on-a-server.md) §7, D-10605-1 and D-10605-3, for #10610.
The decisions were made with the design note, [How a server home is sealed and
unlocked](../../server-home-seal.md#decisions), which has the how of each and keeps the letters used
here. [`docs/server-home.md`](../../server-home.md) is written to them. Nothing here is built.

## What changes

- **(a) A device can tell the real server before it sends the seal's key.** The proof comes from
  outside the disk: a key in a TPM or a Secure Enclave, or a pin the person confirms on a device. §7
  has a locked home answer only *locked* and an unlock. What it gives for an unlock now includes this
  proof.
- **(b) Every store that holds a secret is sealed**, a harness's sign-in files and a plain-file vault
  included. §7 says *the secret stores and the device list*;
  [the note's table](../../server-home-seal.md#every-store-that-holds-a-secret) names each one. The
  home's link key stays outside, as ruled before.
- **(d) The seal's key changes in the first step of a freeze or a removal.** The browsers' kept logins
  are written again in the second, under a new key of their own.
- **(e) The list of what is outside the seal also names** the signatures, the handovers, the seal's
  id, the generation, the format's version, and the public device key of the device that ordered each
  change. This adds to the list in D-10605-1. None of it is a name, a preset or a freeze. A
  backup (D-10605-3) carries these outside the seal too, and still no phone's copy.
- **(f) Where a home that unlocked itself turns out to be older than a full device remembers**, the
  full device on which the person answered is let in, and no other, until the device list is
  confirmed. D-10605-3 has the person confirm the list after a restore. This says who is let in until
  then when nobody unlocked the home.
- **(g) A phone does not unlock an older home.** A full device or the recovery code does. §7 lets a
  phone whose preset allows it unlock a locked home. This narrows when it may: only a home that is not
  older than the phone remembers.

The note's decision (c), on the key's memory, changes no text of this record.

## What stays

Everything else in the record: which devices and presets may unlock, what the recovery code does and
does not do, when the home locks, and that unattended restart is opt-in.
