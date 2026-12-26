// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** Which guides pass each row of a list drawn as a tree (#9915). */
import { describe, expect, it } from "vitest";
import { LIST_STEPS, placesOf } from "./place";
import { placed } from "./Row";

describe("where a list's rows stand", () => {
  it("draws no guide where no row belongs to another", () => {
    expect(placesOf([1, 1])).toEqual([
      { level: 1, through: [], leads: false },
      { level: 1, through: [], leads: false },
    ]);
  });

  it("runs a guide from a row to the last row that belongs to it, past what is deeper", () => {
    expect(placesOf([1, 2, 3, 3, 2, 1])).toEqual([
      { level: 1, through: [], leads: true },
      { level: 2, through: [0], leads: true },
      { level: 3, through: [0, 1], leads: false },
      { level: 3, through: [0], leads: false },
      { level: 2, through: [], leads: false },
      { level: 1, through: [], leads: false },
    ]);
  });

  it("ends every guide at the next row at the list's start", () => {
    expect(placesOf([1, 2, 3, 1, 2]).map((one) => one.through)).toEqual([[], [], [], [], []]);
  });

  it("draws no guide past the last step, and keeps a deeper row on it", () => {
    const deep = LIST_STEPS + 2;
    const places = placesOf([1, 2, 3, 4, 5, deep, deep, 2]);
    expect(places[4]).toEqual({ level: 5, through: [0], leads: false });
    expect(places[5]).toEqual({ level: deep, through: [0], leads: false });
    expect(placed(places[5])).toMatchObject({ "data-step": LIST_STEPS, "data-deep": "" });
    expect(placed(places[4])["data-deep"]).toBeUndefined();
  });

  it("says nothing of a row with no place", () => {
    expect(placed(undefined)).toEqual({});
  });
});
