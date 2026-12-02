// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import {
  type Machine,
  type ReferenceBasis,
  OPEN_HANG_MS,
  OPEN_MEDIAN_MS,
  type Open,
  REFERENCE_MAX_SCALE,
  SWAP_GROWTH_MB,
  judgeOpens,
  machineScale,
  machineSummary,
  referenceBasis,
  opensVerdict,
  parseSwapUsedMb,
  runnerSummary,
} from "./openTimes";

const steady = (n: number, ms: number): number[] => Array.from({ length: n }, () => ms);

describe("the fifty-sessions opening's times", () => {
  it("pass when a few opens are slow on a loaded runner, as the four runs of 2026-11-23 were", () => {
    for (const spike of [8063, 8302, 8052, 8822]) {
      expect(opensVerdict([...steady(49, 3400), spike])).toBeNull();
    }
    expect(opensVerdict([...steady(46, 3400), 8100, 8300, 8800, 9000])).toBeNull();
  });

  it("pass the two attempts of main's run 45144506452, whose medians were 5,586 and 5,545 ms", () => {
    expect(opensVerdict([...steady(24, 4600), ...steady(21, 5586), ...steady(5, 6797)])).toBeNull();
    expect(opensVerdict([...steady(24, 4700), ...steady(21, 5545), ...steady(5, 6191)])).toBeNull();
  });

  it("fail when every open got slower than the median limit, though none is over the old per-open line", () => {
    expect(opensVerdict(steady(50, OPEN_MEDIAN_MS))).toBeNull();
    expect(opensVerdict(steady(50, OPEN_MEDIAN_MS + 1))).toContain("a start is slower than it was");
    expect(opensVerdict(steady(50, 7500))).toContain("a start is slower than it was");
  });

  it("fail when more than one open in ten is slow", () => {
    expect(opensVerdict([...steady(44, 3400), ...steady(6, 8600)])).toContain(
      "too many opens were slow",
    );
  });

  it("fail on one open that hung, and name its time", () => {
    const said = opensVerdict([...steady(49, 3400), OPEN_HANG_MS + 1]);
    expect(said).toContain("an open hung");
    expect(said).toContain(String(OPEN_HANG_MS + 1));
  });

  it("do not judge an opening that timed nothing", () => {
    expect(opensVerdict([])).toContain("no open was timed");
  });
});

const open = (ms: number, swapMb: number | null): Open => ({
  ms,
  runner: { swapMb, freeMb: 400, load: 3.5 },
});
/** Fifty opens of `ms`, swap rising by `rise` MB over the run from 100 MB. */
const run = (ms: number, rise: number): Open[] =>
  Array.from({ length: 50 }, (_, i) => open(ms, 100 + Math.round((rise * i) / 49)));

describe("judging the opens beside the runner", () => {
  it("holds a quick run, swapping or not", () => {
    expect(judgeOpens(run(3400, 0)).state).toBe("held");
    expect(judgeOpens(run(3400, 4000)).state).toBe("held");
  });

  it("fails slow opens on a runner whose swap stayed flat", () => {
    const judged = judgeOpens(run(OPEN_MEDIAN_MS + 500, SWAP_GROWTH_MB));
    expect(judged.state).toBe("failed");
    expect(judged.said).toContain("a start is slower than it was");
  });

  it("is inconclusive on slow opens when swap grew, and says the runner was swapping", () => {
    const judged = judgeOpens(run(OPEN_MEDIAN_MS + 500, SWAP_GROWTH_MB + 1));
    expect(judged.state).toBe("inconclusive");
    expect(judged.said).toContain("the runner was swapping");
    expect(judged.said).toContain("runner: swap 100 MB");
  });

  it("still fails an open over the hang limit on a swapping runner", () => {
    const opens = run(5000, 4000);
    opens[10] = open(OPEN_HANG_MS + 1, 900);
    expect(judgeOpens(opens).state).toBe("failed");
  });

  it("counts swap that jumped before the first open's sample, from the baseline taken before the run", () => {
    const opens = Array.from({ length: 50 }, () => open(OPEN_MEDIAN_MS + 500, 900));
    expect(judgeOpens(opens).state).toBe("failed");
    expect(judgeOpens(opens, 0).state).toBe("inconclusive");
  });

  it("does not call a run swapping when the platform gave no swap figure", () => {
    const opens = Array.from({ length: 50 }, () => open(OPEN_MEDIAN_MS + 500, null));
    expect(judgeOpens(opens).state).toBe("failed");
    expect(runnerSummary(opens)).toContain("swap n/a -> n/a");
  });

  it("fails an opening that timed nothing", () => {
    expect(judgeOpens([]).state).toBe("failed");
    expect(runnerSummary([])).toBe("runner: not sampled");
  });

  it("reads swap used from sysctl vm.swapusage", () => {
    expect(
      parseSwapUsedMb(
        "vm.swapusage: total = 2048.00M  used = 1180.25M  free = 867.75M  (encrypted)",
      ),
    ).toBe(1180.25);
    expect(parseSwapUsedMb("vm.swapusage: total = 4.00G  used = 1.50G  free = 2.50G")).toBe(1536);
    expect(parseSwapUsedMb("")).toBeNull();
  });
});

/** The first attempt's opens of main's run 46782893409 (#8516): every one slower, swap flat. */
const SLOW_RUNNER_OPENS = [
  8207, 6956, 7049, 6570, 6903, 6501, 6586, 6635, 6918, 8572, 7532, 7600, 6805, 7535, 7235, 6768,
  7005, 6941, 8629, 8261, 7422, 7854, 7659, 7624, 6241, 7537, 7421, 9214, 8932, 7495, 8049, 7885,
  7661, 7748, 7461, 8258, 8971, 8939, 8340, 8333, 8085, 8634, 7948, 11048, 10430, 7492, 9309,
];
/** The opens the limits were set from (run 45144506452, median 5,586 ms), as {@link Open}s. */
const BASIS_OPENS = [...steady(24, 4600), ...steady(21, 5586), ...steady(5, 6797)];
const opensOf = (samples: readonly number[]): Open[] => samples.map((ms) => open(ms, 0));
const scaled = (samples: readonly number[], by: number): number[] =>
  samples.map((ms) => Math.round(ms * by));
/** GitHub-hosted macOS today, its basis provisional until #8615 calibrates it. */
const HOSTED_MAC = referenceBasis("darwin", "github-hosted");
const BASIS = HOSTED_MAC?.ms ?? 0;
const machineWith = (referenceMs: number | null, basis: ReferenceBasis | null): Machine => ({
  name: "GitHub Actions 1000123456",
  image: "macos-26-arm64 20261123.0526.1",
  referenceBeforeMs: referenceMs,
  referenceAfterMs: null,
  basis,
});
/** A GitHub-hosted macOS runner whose reference took `referenceMs`, with today's basis. */
const hosted = (referenceMs: number | null): Machine => machineWith(referenceMs, HOSTED_MAC);
/** The same runner once its basis is calibrated (#8615): the limits then gate, scaled. */
const calibrated = (referenceMs: number | null): Machine =>
  machineWith(referenceMs, { ms: BASIS, provisional: false });

describe("judging the opens beside a calibrated reference (#8516)", () => {
  it("holds main's run 46782893409, whose every open was slower, once its machine ran the reference as much slower", () => {
    expect(judgeOpens(opensOf(SLOW_RUNNER_OPENS)).state).toBe("failed");
    expect(judgeOpens(opensOf(SLOW_RUNNER_OPENS), null, calibrated(BASIS * 1.5)).state).toBe(
      "held",
    );
  });

  it("holds the basis run's opens on a machine uniformly half again slower", () => {
    const judged = judgeOpens(opensOf(scaled(BASIS_OPENS, 1.5)), null, calibrated(BASIS * 1.5));
    expect(judged.state).toBe("held");
  });

  it("fails a start 30% slower than the basis run on a machine as quick as the basis", () => {
    const judged = judgeOpens(opensOf(scaled(BASIS_OPENS, 1.3)), null, calibrated(BASIS));
    expect(judged.state).toBe("failed");
    expect(judged.said).toContain("a start is slower than it was");
  });

  it("fails a start 30% slower on a machine 40% slower, which the machine explains only in part", () => {
    const judged = judgeOpens(
      opensOf(scaled(BASIS_OPENS, 1.4 * 1.3)),
      null,
      calibrated(BASIS * 1.4),
    );
    expect(judged.state).toBe("failed");
  });

  it("never tightens the limits on a machine quicker than the basis", () => {
    expect(machineScale(calibrated(BASIS / 2))).toBe(1);
    expect(judgeOpens(opensOf(BASIS_OPENS), null, calibrated(BASIS / 2)).state).toBe("held");
  });

  it("keeps the limits absolute off GitHub's hosted runners: a self-hosted runner, a local Mac, Linux, or no reference", () => {
    expect(referenceBasis("darwin", "self-hosted")).toBeNull();
    expect(referenceBasis("darwin", undefined)).toBeNull();
    expect(referenceBasis("linux", "github-hosted")).toBeNull();
    expect(referenceBasis("darwin", "github-hosted")).toEqual({ ms: 100, provisional: true });
    const fixed: Machine = { ...calibrated(BASIS * 1.5), basis: null };
    expect(machineScale(fixed)).toBe(1);
    expect(judgeOpens(opensOf(SLOW_RUNNER_OPENS), null, fixed).state).toBe("failed");
    expect(machineScale(calibrated(null))).toBe(1);
  });

  it("says nothing about speed on a machine more than twice as slow as the basis, but still fails a hang", () => {
    const crawling = calibrated(BASIS * (REFERENCE_MAX_SCALE + 0.1));
    const judged = judgeOpens(opensOf(scaled(BASIS_OPENS, 2.5)), null, crawling);
    expect(judged.state).toBe("inconclusive");
    expect(judged.said).toContain("too slow to judge a start by");
    const hung = opensOf(BASIS_OPENS);
    hung[3] = open(OPEN_HANG_MS + 1, 0);
    expect(judgeOpens(hung, null, crawling).state).toBe("failed");
  });

  it("names the runner, its image, the reference and the limits it scaled in a failure, an inconclusive run and evidence", () => {
    const regressed = opensOf(scaled(BASIS_OPENS, 1.3));
    const failed = judgeOpens(regressed, null, calibrated(BASIS * 1.05));
    const swapping = judgeOpens(
      run(OPEN_MEDIAN_MS + 500, SWAP_GROWTH_MB + 1),
      null,
      calibrated(BASIS * 1.05),
    );
    const evidence = judgeOpens(regressed, null, hosted(BASIS * 1.05));
    expect([failed.state, swapping.state, evidence.state]).toEqual([
      "failed",
      "inconclusive",
      "evidence",
    ]);
    for (const { said } of [failed, swapping, evidence]) {
      expect(said).toContain("GitHub Actions 1000123456");
      expect(said).toContain("macos-26-arm64 20261123.0526.1");
      expect(said).toContain(`reference ${Math.round(BASIS * 1.05)} ms`);
      expect(said).toContain(`limit ${Math.round(OPEN_MEDIAN_MS * 1.05)}`);
    }
  });
});

describe("on GitHub-hosted macOS, while its basis is provisional: evidence only (#8615)", () => {
  it("warns, and does not fail, on a slow machine whose opens break the absolute limits", () => {
    const judged = judgeOpens(opensOf(SLOW_RUNNER_OPENS), null, hosted(BASIS * 1.5));
    expect(judged.state).toBe("evidence");
    expect(judged.said).toContain("would-be verdict held");
    expect(judged.said).toContain("absolute limits: FAIL");
    expect(judged.said).toContain("reference 150 ms");
    expect(judged.said).toContain("limits x1.5");
  });

  it("warns on a start 30% slower, and its would-be verdict says FAIL", () => {
    const judged = judgeOpens(opensOf(scaled(BASIS_OPENS, 1.3)), null, hosted(BASIS));
    expect(judged.state).toBe("evidence");
    expect(judged.said).toContain("would-be verdict FAIL");
    expect(judged.said).toContain("a start is slower than it was");
  });

  it("says the would-be verdict is inconclusive on a machine more than twice as slow", () => {
    const judged = judgeOpens(opensOf(scaled(BASIS_OPENS, 2.5)), null, hosted(BASIS * 2.5));
    expect(judged.state).toBe("evidence");
    expect(judged.said).toContain("would-be verdict inconclusive");
    expect(judged.said).toContain("too slow to judge a start by");
  });

  it("holds a run that both the scaled and the absolute limits hold, and names the basis provisional", () => {
    const machine = hosted(BASIS);
    expect(judgeOpens(opensOf(BASIS_OPENS), null, machine).state).toBe("held");
    expect(machineSummary(machine)).toContain("basis 100 ms, provisional: evidence only (#8615)");
  });

  it("still fails a hang, which no basis scales, and an opening that timed nothing", () => {
    const hung = opensOf(BASIS_OPENS);
    hung[3] = open(OPEN_HANG_MS + 1, 0);
    expect(judgeOpens(hung, null, hosted(BASIS)).state).toBe("failed");
    expect(judgeOpens([], null, hosted(BASIS)).state).toBe("failed");
  });
});

describe("off GitHub's hosted runners the limits are absolute and gate", () => {
  const regressed = opensOf(scaled(BASIS_OPENS, 1.3));
  const at = (environment: string | undefined, platform: NodeJS.Platform): Machine =>
    machineWith(BASIS, referenceBasis(platform, environment));

  it("fails a start 30% slower on hosted Linux", () => {
    expect(judgeOpens(regressed, null, at("github-hosted", "linux")).state).toBe("failed");
  });

  it("fails a start 30% slower on a self-hosted Mac", () => {
    expect(judgeOpens(regressed, null, at("self-hosted", "darwin")).state).toBe("failed");
  });

  it("fails a start 30% slower on a local Mac, where RUNNER_ENVIRONMENT is unset, however slow its reference", () => {
    const local = machineWith(BASIS * 1.5, referenceBasis("darwin", undefined));
    expect(judgeOpens(regressed, null, local).state).toBe("failed");
    expect(machineSummary(local)).toContain("no basis, limits absolute");
  });
});

describe("the machine's reference, timed before and after the opens", () => {
  it("is read by the quicker of the two, and both are printed", () => {
    const machine: Machine = { ...calibrated(150), referenceAfterMs: 120 };
    expect(machineScale(machine)).toBe(1.2);
    expect(machineSummary(machine)).toContain("reference 120 ms (before 150 ms, after 120 ms;");
    const later: Machine = { ...calibrated(120), referenceAfterMs: 150 };
    expect(machineScale(later)).toBe(1.2);
  });

  it("is read by the one that was timed when the other could not be", () => {
    expect(machineScale({ ...calibrated(null), referenceAfterMs: 150 })).toBe(1.5);
    expect(machineSummary(calibrated(150))).toContain("(before 150 ms, after not timed;");
    expect(machineScale({ ...calibrated(null), referenceAfterMs: null })).toBe(1);
  });
});
