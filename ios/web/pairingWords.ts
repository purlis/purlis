// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the phone says when a pairing ends with no phone paired** (#9911, ADR 0136 §4): what
 * happened, then what to do. The computer's words for the same steps are the window's
 * (`app/src/settings/PairPhone.tsx`): its Pair a phone, and its Paired phones under Settings,
 * Phones.
 */
import type { PairingEnded } from "./bridge";

const WORDS: Record<Exclude<PairingEnded, "refused" | "went_away">, string> = {
  code_used: "This code has already been used. Cancel on your computer and pair again.",
  code_expired: "This code has expired. Make a new one on your computer and scan it.",
  no_code:
    "Your computer is not waiting for a phone. On your computer, choose Pair a phone, then scan the new code.",
  not_accepted:
    "Your computer did not take this code. Make a new one on your computer and scan it.",
  not_understood:
    "Your computer's purlis and this app do not understand each other. Update both, then pair again.",
  unreachable:
    "This phone could not reach your computer. Check that both are on the same network, and that purlis may use the local network in Settings, Privacy & Security, Local Network.",
  camera_refused: "purlis may not use the camera. Allow it in Settings, purlis, Camera.",
  no_camera: "This phone has no camera purlis can scan the code with.",
  no_passcode:
    "This phone has no passcode, and pairing needs one, so only you can answer from it. Set one in Settings, Face ID & Passcode.",
  unlock_cancelled:
    "Pairing needs Face ID or Touch ID. Scan the code again and use it when this phone asks.",
  unlock_locked:
    "Face ID or Touch ID is locked. Lock your iPhone and unlock it with its passcode, then scan the code again.",
  unlock_not_set_up:
    "Face ID or Touch ID isn't set up on this phone. Set it up in Settings, then make a new code on your computer and scan it.",
  unlock_off:
    "purlis may not use Face ID or Touch ID. Allow it in Settings, purlis, then make a new code on your computer and scan it.",
  unlock_none_here:
    "This phone has no Face ID or Touch ID, so it can read here, and can't approve. Make a new code on your computer and scan it to pair it that way.",
  unlock_unavailable:
    "Face ID or Touch ID can't be used right now. Leave purlis and open it again, then scan the code again.",
  home_needs_update:
    "This phone has no Face ID or Touch ID to approve with, and your computer's purlis can't pair it that way yet. Update purlis on your computer, then pair again.",
  keys_failed:
    "This phone could not make or keep its keys for your computer. Restart the phone, then pair again.",
  other_key:
    "This computer is already paired with a different key. Remove it first, then add it again.",
  not_a_code: "This is not a purlis pairing code. On your computer, choose Pair a phone.",
  not_private:
    "This code names an address outside a private network, and purlis pairs only on your own network. Choose that network for phones on your computer, then make a new code.",
};

/**
 * The words for a pairing that ended for `why`; `said` is the computer's own reason, and
 * `afterNumber` whether the phone had shown its number, after which the computer may have paired.
 */
export function endedSaid(why: PairingEnded, said: string | undefined, afterNumber: boolean) {
  if (why === "refused") {
    const reason = (said ?? "").trim();
    if (reason === "")
      return "Your computer did not pair this phone. Make a new code there and scan it.";
    return /[.?]$/.test(reason) ? reason : `${reason}.`;
  }
  if (why === "went_away") {
    // The phone shows no pairing yet, so it never says it is paired: it checks by itself.
    return afterNumber
      ? "The connection ended before your computer said whether pairing finished. This phone checks again when it next reaches your computer. If it still shows no pairing, remove it on your computer under Paired phones, then pair again."
      : "The connection to your computer ended before pairing finished. Make a new code on your computer and scan it.";
  }
  return WORDS[why];
}
