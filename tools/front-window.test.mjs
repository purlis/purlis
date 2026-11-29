// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// Bringing the bench's window in front without Apple Events (run 46263494936). Run with
// `node --test tools/`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { bringToFront, frontPid, pidOf } from "./front-window.mjs";

/**
 * A stand-in for `spawnSync` on a Mac where `front()` is the pid in front: `lsappinfo` answers as
 * macOS prints it, and `osascript` as `osascript` says, recording every call.
 */
function mac({ front, name = () => "Finder", osascript = () => ({ status: 0 }) }) {
  const calls = [];
  const options = {};
  const run = (command, args, given) => {
    calls.push([command, ...args].join(" "));
    options[command] = given;
    if (command === "lsappinfo" && args[0] === "front") return { status: 0, stdout: "ASN:0x0-0x30030:\n" };
    if (command === "lsappinfo" && args[0] === "info" && args[2] === "name") {
      return { status: 0, stdout: `"LSDisplayName"="${name()}"\n` };
    }
    if (command === "lsappinfo" && args[0] === "info") {
      const pid = front();
      return { status: 0, stdout: pid === undefined ? '"pid"=[ NULL ] \n' : `"pid"=${pid}\n` };
    }
    if (command === "osascript") return osascript();
    throw new Error(`unexpected ${command}`);
  };
  return { run, calls, options };
}

const settle = async () => {};

test("the pid in front is read from LaunchServices' answer, and none from a null one", () => {
  assert.equal(pidOf('"pid"=845\n'), 845);
  assert.equal(pidOf('"pid"=[ NULL ] \n'), undefined);
  assert.equal(frontPid(mac({ front: () => 73093 }).run), 73093);
  assert.equal(frontPid(mac({ front: () => undefined }).run), undefined);
});

test("an app already in front is left alone, with no Apple Event sent", async () => {
  const { run, calls } = mac({ front: () => 73093 });
  let asked = false;
  const how = await bringToFront(73093, { run, settle, focusItself: async () => (asked = true) });
  assert.equal(how, "already in front");
  assert.equal(asked, false);
  assert.ok(!calls.some((c) => c.startsWith("osascript")), calls.join("\n"));
});

test("an app behind another activates itself, and System Events is never told", async () => {
  let front = 845;
  const { run, calls } = mac({ front: () => front });
  const how = await bringToFront(73093, { run, settle, focusItself: async () => (front = 73093) });
  assert.equal(how, "activated itself");
  assert.ok(!calls.some((c) => c.startsWith("osascript")), calls.join("\n"));
});

test("where the app cannot bring itself forward, System Events is the last resort", async () => {
  let front = 845;
  const { run } = mac({ front: () => front, osascript: () => ((front = 73093), { status: 0 }) });
  const how = await bringToFront(73093, { run, settle, focusItself: async () => {} });
  assert.equal(how, "brought forward by System Events");
});

test("with no Automation grant and no way forward, it fails naming every way it tried", async () => {
  const { run } = mac({
    front: () => 845,
    // What osascript says to a user without the grant.
    osascript: () => ({ status: 1, stderr: "execution error: Not authorized to send Apple events to System Events. (-1743)\n" }),
  });
  await assert.rejects(
    bringToFront(73093, { run, settle, focusItself: async () => {} }),
    (error) => {
      assert.match(error.message, /the app \(pid 73093\) is not in front/);
      assert.match(error.message, /it asked to be activated, and pid 845 \(Finder\) stayed in front/);
      assert.match(error.message, /System Events refused \(execution error: Not authorized .*\(-1743\)\), which needs this user's Automation grant/);
      return true;
    },
  );
});

test("a page that cannot be asked to activate falls through to System Events, and says so", async () => {
  const { run } = mac({ front: () => 845, osascript: () => ({ status: 1, stderr: "(-1743)" }) });
  await assert.rejects(
    bringToFront(73093, { run, settle, focusItself: async () => { throw new Error("set_focus not allowed"); } }),
    /it could not be asked to activate itself \(set_focus not allowed\)/,
  );
});

test("the failure names the app that is in front, so the next run's log says what covered the window", async () => {
  const { run } = mac({
    front: () => 845,
    name: () => "UserNotificationCenter",
    osascript: () => ({ status: 1, stderr: "(-1712)" }),
  });
  await assert.rejects(
    bringToFront(73093, { run, settle, focusItself: async () => { throw new Error("not allowed by ACL"); } }),
    /pid 845 \(UserNotificationCenter\) was in front/,
  );
});

test("System Events is given seconds, not the two minutes an Apple Event waits for a session it cannot reach", async () => {
  // Run 46311226246: every attempt on the benchmark Mac waited out AppleEvent's own timeout
  // (-1712), two minutes each, before failing.
  const { run, options } = mac({
    front: () => 845,
    osascript: () => ({
      status: null,
      signal: "SIGTERM",
      error: Object.assign(new Error("spawnSync osascript ETIMEDOUT"), { code: "ETIMEDOUT" }),
    }),
  });
  await assert.rejects(
    bringToFront(73093, { run, settle, focusItself: async () => {} }),
    /System Events did not answer in 10 s/,
  );
  assert.equal(options.osascript.timeout, 10_000);
});

test("LaunchServices naming no app in front is said as that, not as an app", async () => {
  // What the benchmark Mac's runner was told, before activation and after (run 46311226246).
  const { run } = mac({ front: () => undefined, osascript: () => ({ status: 1, stderr: "(-609)" }) });
  await assert.rejects(
    bringToFront(73093, { run, settle, focusItself: async () => {} }),
    (error) => {
      assert.match(error.message, /\(LaunchServices named no app in front\)/);
      assert.match(error.message, /it asked to be activated, and LaunchServices still named no app in front/);
      return true;
    },
  );
});
