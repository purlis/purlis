# Approvals use Face ID or Touch ID only, 2026-12-26

Status: **accepted** (2026-12-27) by the operator, and not built yet. The operator ruled the rule
itself on 2026-12-26: every signature a phone makes for its person uses a key that needs Face ID,
with no other unlock in its place. On 2026-12-27 the operator settled what was left open:

1. **Touch ID is accepted too**, under the same rule: the phone's biometric unlock alone, and never
   the passcode in its place.
2. **A paired phone's new key waits for one press at the computer**, beside the phone in the
   window's list of phones.
3. **An old key works for 30 days more.**

Amends [ADR 0136](../0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md)
§4, §6 and §8. Nothing here changes code.

**Why:** an approval lets a chat act on the person's computer, so it carries the strongest proof an
iPhone can give that the person made it. One rule for every signature is also simpler to explain
than one rule for each kind of action.

**In this record, *Face ID* means the biometric unlock the phone has: Face ID, or Touch ID on an
iPhone that has that instead.** Every rule is the same for both. The app's words name the one the
phone has. A bare § is a section of this record; one of ADR 0136's own is written *ADR 0136 §4*.

## The decision

**A phone signs an Allow, a reply, a start, a message and its own removal with one key, the approval
key, which works only with Face ID. While Face ID can't be used, the phone is reading only, and says
so. It never asks for the passcode in place of Face ID.**

**Reading only** means that the phone shows everything it shows today, and still sends what needs no
signature under ADR 0136 §6: Deny, Stop and a mark. It allows, replies, starts and sends nothing.

### 1. The key

- **The approval key takes the signing key's place.** It is a P-256 key in the Secure Enclave, one
  for each home, made with:

  | | Today's signing key | The approval key |
  |---|---|---|
  | access control | `privateKeyUsage`, `userPresence` | `privateKeyUsage`, `biometryCurrentSet` |
  | accessible | `WhenPasscodeSetThisDeviceOnly` | the same |

- **It is accessible only while the phone is unlocked, and on this device only.** The class stays
  the one today's key has. It is `WhenUnlockedThisDeviceOnly` with one thing more: turning the
  phone's passcode off, which turns Face ID off too, ends the key.
- **Each action asks for Face ID anew**, with the home's own words for what is signed, as today. An
  unlock is used again only within one action, for §4's second signature, and never for the next.
  The prompt has no *Enter Passcode* button (`localizedFallbackTitle` is empty).
- **iOS's flag takes Face ID and Touch ID alike**, so one kind of key serves every iPhone. The app
  asks iOS which one the phone has, only to choose its words.
- **The home can't see which unlock a phone used.** It takes the app's word for the kind of key, as
  ADR 0136 §1 already says of the unlock. What the home checks is the signature and which key made
  it.
- **Every later signature uses this key**: the large and root actions a later record may add are
  told apart by what the home asks for them, never by a weaker or stronger key.
- **Typing** (ADR 0139 §3) is not built. Its typing key has the same access control as this one, so
  the change that builds it (#10569) decides whether one key serves both.

### 2. When Face ID can't be used

The app looks before it asks, and again when a signature fails. On every screen that would sign, the
button is off and a line says why, with a way out. Reading goes on.

| What the phone finds | What it says | The way out |
|---|---|---|
| Face ID is locked, as after several tries or a restart | *Face ID is locked, so this phone is reading only. Lock your iPhone and unlock it with its passcode, then try again.* | iOS's own unlock. The app looks again when it comes to the front |
| Face ID isn't set up | *Face ID isn't set up, so this phone is reading only. Set it up in Settings, Face ID & Passcode.* | the phone's Settings. Then a phone with an old key takes §4's step, and one with no key pairs again (§3) |
| Face ID is off for purlis | *purlis may not use Face ID, so this phone is reading only. Allow it in Settings, purlis.* | **Open Settings** |
| The phone has neither | *This iPhone has no Face ID or Touch ID, so it is reading only. Answer on your computer.* | the computer |
| The key is gone (§3) | *Face ID changed on this iPhone, so it is reading only. Pair it again to answer from it.* | **Pair again** |

- **On a phone with Touch ID** the same rows say *Touch ID*, and *Settings, Touch ID & Passcode*.
  The key is gone when *your fingerprints changed on this iPhone*. iOS lets a person turn off only
  Face ID for one app, so that row is never shown there.
- **Cancel is not one of these.** Nothing is sent, and the phone offers the same try again as today.
- **Nothing waits for Face ID to come back.** An action that could not be signed was never made. The
  words the person typed stay in the box.

### 3. When the enrolled face changes

- **iOS ends the key when the enrolled face changes**, or when a fingerprint is added or removed.
  The app keeps, beside the key, the enrolment state iOS reported when it was made. The key is
  *gone* where iOS no longer finds it, or where it can't sign while Face ID works and that state
  differs. Any other failure is only a failed signature, and nothing is deleted for it.
- **The phone tells the home at once**, or on its next link: *my approval key is gone*, naming which
  key by the hash of its public half, so a late report never ends a newer key. This only takes power
  away, so it needs no signature, as a Deny needs none. The link has proved the phone's device key.
- **The home forgets that key**, durably, under the lock of ADR 0136 §8, before it answers. The
  phone stays paired and is reading only. Where the key was still waiting for its press (§4), only
  the wait ends, and an old key stands as it did. A signature by the forgotten key is refused, one
  still in flight included.
- **The person pairs the phone again**, as §4 has it, with new keys. The phone's introduction then
  also names the device id it had, signed by its old device key over the new handshake's hash. The
  home puts the new record in the old one's place in a single write once the number is typed. That
  number is the act at the computer, so the new key waits for no other press. No old row is left in
  the list. The old id ends as a removed phone's does (ADR 0136 §8).
- **What carries over.** The name is the one the phone gives as it pairs, as for any pairing. The
  home keeps no settings for each phone today. A later record that adds some says whether they move
  to the new id. When the phone was last seen starts again.

### 4. A phone paired before this

**A paired phone changes its key once, without pairing again: a step the person takes on the phone,
then one press at the computer.**

1. **The app stops offering the passcode at once.** From the version that has this, it asks iOS for
   Face ID alone, then hands that unlock to the old key. So §2 holds for the old key too, whatever
   version the home is. Until its press or its last day the old key keeps the access control it was
   made with, so §3 does not apply to it.
2. **The phone offers the step** once it is linked to a home that knows it, and no action of its own
   still waits for an outcome: *Approve with Face ID only. This phone makes a new key for
   approvals.* with **Continue**. It is offered on the Inbox and in Settings, and never done
   unasked.
3. **The phone makes the new key and keeps the old one.** It sends one action, *use this approval
   key*, holding the new public key and two signatures. The old key signs the whole action, as it
   signs any other. The new key signs a label of its own, both device ids, the action's id and its
   own public half, which shows that the phone holds it and that Face ID works with it. One Face ID
   prompt covers both, since iOS lets an unlock already given be used for a second key.
4. **The home checks both signatures, then holds the new key as *waiting***, durably, in the phone's
   record. It answers *done*, which here means *held*. It refuses a key that any record already
   holds, waiting or not. A phone has one waiting key at most, and a later one takes its place. **A
   waiting key signs nothing.** The old key works on until the press, or until its last day. A phone
   may give three new keys in an hour, over all its links. The home refuses more until the hour is
   over, so the list of phones holds still long enough to press on.
5. **The window asks for the press**: beside the phone in the list of paired phones, *Sam's iPhone
   made a new key at 14:05, so that it approves with Face ID only*, with **Use this key** and
   **Don't use it**, and in a notification that opens the list. The phone says *Waiting for your
   computer. Open the list of phones there and press Use this key.*
6. **The press writes the new key over the old** in one write, under the lock of ADR 0136 §8. From
   that write the old key is refused for this phone. The press names the waiting key by its hash, so
   a press on a row that has since changed is refused. The list is then drawn again, and the row
   says *This phone's new key changed at 14:20. Check your iPhone, then press again.* **Don't use
   it** drops the waiting key and leaves the old one as it was. After the old key's last day there
   is none to leave, so the phone is reading only until it pairs again. **Both buttons are the
   window's alone** (the scope `local-ui`), as the number typed at pairing is: no phone, no chat and
   no terminal can press either.
7. **A waiting key waits 7 days from when the phone gave it**, by the home's clock. Then the home
   drops it, as *Don't use it* does. While the old key works the phone offers the step again. After
   the old key's last day the phone pairs again.
8. **The phone reads in the snapshot which key the home holds**, and signs with that one. It deletes
   the old key once the home has retired it, by the press or by its last day, and the new key once
   the home neither holds it nor has it waiting. If the answer to step 3 is lost, it sends the
   action again under the same id (ADR 0135 §4).

**The cutover.** The first time a home with this change reads a record with an old key, it gives
that record a last day, **30 days** on, and writes it down.

- Until then the old key works. The phone and the window both show the day.
- After it, the home refuses every signature by the old key, one for this step included, and deletes
  the key. The day is judged by the home's clock when an action is carried out.
- **A new key already waiting on that day goes on waiting.** The old key signed for it in time, and
  the press is what admits it, within the key's own 7 days. The phone is reading only until then.
- **A phone that never took the step is then reading only**, whether or not its app was updated. Its
  way out is to pair again (§3). An older app shows the home's own words for the refusal: *Update
  purlis on this phone, then pair it again to answer from it.*

**A new pairing is never made with an old key.** A home with this change refuses an introduction
that does not name the kind of its key: *Update purlis on this phone, then pair again.* A new app
that pairs with an older home sends its approval key as the signing key, which that home accepts as
it is. Such a home keeps it as `signing_key`, so once that home updates it reads the key as an old
one, with a last day, and the phone takes the step once more. The app knows the home's age as they
pair from the version of the phone's link: **1.1** is the first whose home reads the kind of a key.

### 5. A phone with no Face ID or Touch ID set up

- **It can pair, and is reading only.** Its introduction holds a device key and no approval key, and
  says so. The code and the number typed on the computer are what pair it, as for any phone.
- **The phone says so before the code is scanned**, and the window says so beside the number: *This
  phone can read here, and can't approve.*
- A phone with no passcode still can't pair. The app holds that rule.
- **It can't sign its own removal**, so **Remove pairing…** forgets the pairing on the phone and
  says to remove the phone on the computer too, as it does today where a removal can't be signed.
- With an older home, one whose link is 1.0, it can't pair, since that home needs a signing key. The
  phone says to update purlis on the computer.

### 6. What the home holds

- **An action is refused where the phone's record has no approval key**, or an old one past its day.
  The refusal has a reason of its own, so the phone can say which.
- **The key is read again as the action is carried out**, under the lock that §3, §4's press and
  removal take. Today only the pairing is read again there.
- **The event log records** the step taken, the press or its refusal, a key reported gone, a key
  past its day and a waiting key past its wait, each with the phone's device id and never a key.
- **An older `phones.json` put back by hand**, on the same computer, is read as any file of its
  version: a key it holds works again, and one from version 1 gets a new last day. That is an act of
  the computer's own user, which ADR 0136 §1 leaves out of scope.
- **The window's list of paired phones** says for each: *Approves with Face ID* or *with Touch ID*,
  *Reading only*, or *Approves until 25 January, then reading only*. A waiting key adds its line and
  two buttons (§4). Which of the two unlocks is named comes from the phone, and only the words
  depend on it.

## The protocol

The build claims **client protocol 1.10**, **session protocol 1.129** and **phone link 1.1**. Client
1.9 is held by another change, so 1.10 is claimed past it. Whichever change lands second takes the
next free number. Each part is additive, and a side that does not know it is never
sent it.

| Where | What |
|---|---|
| client protocol, action | *use this approval key*: the new public key, which unlock it takes (for the words) and the new key's signature, signed as a whole by the old key |
| client protocol, action | *my approval key is gone*: the hash of that key, and no signature |
| client protocol, snapshot | what this phone approves with: an approval key, an old key and its last day, or nothing; and the hash of a key that waits for its press |
| client protocol, outcome | a *refused* that says the approval key is missing, retired or past its day |
| phone link, version | 1.1, by which each side knows as they pair that the other knows the kinds of key |
| pairing, introduction | the kind of approval key, or that there is none; the device id it replaces, with the old device key's signature |
| session protocol, paired phones | what each phone approves with, and a waiting key's hash and when the phone gave it, for the window |
| session protocol, request | the press: use, or don't use, the waiting key with this hash on this phone |

An older home refuses an action it does not know, so the app offers §4's step only where the hello
agreed 1.10.

## Where it is kept

| What | Where | Tier |
|---|---|---|
| what each phone approves with: the approval key, an old key and its last day, or nothing; and a new key that waits for its press | `<config>/phones.json` on the home, in place of `signing_key` | Machine, device-bound, not rebuildable, as today |
| the approval key | the phone's Secure Enclave | (the phone) |
| the enrolment state it was made under | the phone's Keychain, with the pairing's pin | (the phone) |

**There is no new store.** `phones.json` goes to version 2, and `docs/plane-format.md` changes
first, in the change that builds this. A home reads version 1 and writes version 2. An older purlis
lets no phone in while it finds version 2, and never writes over it, so a retired key can't come
back into use there.

## Tests

Each is seen to fail first. A simulator has no Secure Enclave and no enrolled face to sign with, so
the rules are held in Rust and with keys made in software, and iOS's own behaviour is tried on a
real iPhone.

| Where | Test |
|---|---|
| Rust, the home, with a stub phone | `a_new_approval_key_needs_both_keys_signatures`, `a_new_approval_key_waits_for_a_press_at_the_computer`, `a_waiting_key_signs_nothing`, `a_press_for_a_key_the_list_no_longer_holds_is_refused`, `a_refused_key_leaves_the_old_one_as_it_was`, `a_key_waiting_on_the_last_day_still_takes_its_press`, `a_waiting_key_past_its_wait_is_dropped`, `a_phone_gives_three_new_keys_an_hour_and_no_more`, `the_press_is_refused_to_every_scope_but_local_ui`, `a_waiting_key_is_kept_through_a_restart`, `the_old_key_is_refused_from_the_write_that_retires_it`, `an_action_in_flight_under_a_retired_key_is_refused`, `an_old_key_is_refused_after_its_last_day_and_cannot_bring_a_new_one`, `a_last_day_is_kept_through_a_restart`, `a_phone_with_no_approval_key_may_deny_stop_and_mark_and_nothing_else`, `a_key_reported_gone_is_forgotten_before_the_answer`, `a_late_report_of_a_gone_key_leaves_a_newer_one`, `an_approval_key_any_record_holds_is_refused` |
| Rust, pairing | `an_introduction_that_names_no_kind_of_key_is_refused`, `a_phone_with_no_approval_key_pairs_as_reading_only`, `a_phone_paired_again_takes_its_old_records_place_in_one_write`, `a_replacement_not_signed_by_the_old_device_key_is_refused` |
| Rust, versions and the file | `every_version_the_protocol_names_is_one_it_speaks`, `a_client_before_1_10_is_sent_nothing_of_approval_keys`, `version_1_phone_records_are_read_and_given_a_last_day` |
| Rust, the bridge | a lost answer to the step ends with one key on each side, and the same one; the phone signs with the key the snapshot names |
| Swift, with keys and a Face ID made in software | each row of §2 shows its words and its way out, with Face ID and with Touch ID; no path asks iOS for an unlock that takes the passcode; the old key is deleted only once the home holds the new one; a failed signature under an unchanged enrolment deletes nothing |
| The page, in Vitest and stories | each reading-only state, the step, its wait and its last day, with Deny and Stop still there |
| The window, in Vitest and stories | the list of phones with a waiting key: both buttons, by keyboard too, and a press that came too late |
| A real iPhone | the prompt offers no passcode; five failed tries lead to reading only, and unlocking the phone brings approvals back; changing the enrolled face, and adding an alternate appearance, end the key; one prompt covers §4's two signatures; turning Face ID off for purlis is told apart from having none; the same tries on an iPhone with Touch ID, where adding a fingerprint ends the key |

Apple's documentation does not say whether adding an alternate appearance ends the key. §3 works
either way, and the real iPhone says which.

## What it costs

- **A phone out of Face ID's reach can't approve**, where today its passcode would do. The person
  unlocks the phone and tries again, or answers on the computer.
- For up to 30 days a phone that has not had its press approves as it did before.
- One step and one press for each phone and home already paired, and a new pairing after the
  enrolled face or fingerprints change.

## Alternatives

| Weighed | Why not |
|---|---|
| Pair every phone again | Simpler to build, but it stops every phone on the day of an update |
| The phone takes the step alone | Every other grant to a phone is made at the computer, and this one is a new key |
| Reading only on an iPhone with Touch ID | iOS holds both unlocks to the same rule, and ADR 0139 agreed both for typing |
| Change the key with no step | The person would see a Face ID prompt they did not ask for |
| `biometryAny` | The key would go on after the enrolled face changes, so the home's record would no longer mean the face it was made with |
| Two keys, a lighter one for everyday actions | An Allow runs a command, so it needs the same proof as anything larger |
| No last day | Two kinds of approval would stay for good |

## Not part of this change

From the design the operator agreed on 2026-12-26. Each needs a record of its own.

- **Presets of what a phone may do** (Read and answer, Standard, Full), kept in the home, and the
  large and root actions they sort. They need a list of each device's keys in the home, on this
  record's pairing path. A runner's link admits one paired computer and has no such list, so it is
  **a prerequisite of the presets, and not of this change**.
- **Delays for root actions**, and another device confirming one.
- **Limits**: how long a phone's lasting grants hold, and a daily cap.
- **Recovery**: by a second device, and by a printed code that unlocks a server home and does
  nothing else. A server home that is locked after a restart is #10610, where these later steps
  join.

## What changes when this is built

| Where | What |
|---|---|
| ADR 0135 §5 | *A phone asks for its own unlock* becomes Face ID |
| `docs/plane-format.md` | `phones.json` version 2 |
| `docs/phone-inbox.md` | *asks for the phone's unlock* becomes Face ID, and reading only |
| `docs/phone-app-design.md` | the screens of §2 and §4 |
| the window's list of phones | what each approves with, and the press of §4 |
| `ios/README.md`, and iOS's Face ID prompt text | the passcode goes from what the unlock may be |
| a changelog fragment | what the person sees, the last day included |
