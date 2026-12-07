// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The word cut** (#8116; design D8.8, C81): a name drawn whole while it fits, else as many
 * whole words as fit and "…", over a measurer that needs no font (`cutWords.testkit.ts`).
 */
import { describe, expect, it } from "vitest";
import { A_VERY_LONG_BRANCH_NAME, NAMES, SEVEN_A_CHARACTER } from "./cutWords.testkit";
import { ELLIPSIS, giveWay, wordCut, type RowParts } from "./wordCut";

const FONT = "14px test";
const cut = (name: string, room: number) => wordCut(name, room, SEVEN_A_CHARACTER, FONT);

/** The characters a cut never ends on before "…" (spec, "Names and values this spec fixes"). */
/** The punctuation trimmed: Latin, the dashes, CJK and fullwidth, and "…" itself. */
const PUNCTUATION = ",;:.–—、。，；：！？…";
const TRIMMED = new RegExp(`[${PUNCTUATION}\\s]$`, "u");
const TRAILING_PUNCTUATION = new RegExp(`[${PUNCTUATION}]+$`, "u");

/** Whether `drawn` is `name` cut at a word: the whole name, its first word alone, or whole
 *  words of it then "…", never ending on trimmed punctuation; or, where its first word is wider
 *  than `room` at seven a character, that word cut by characters then "…" (D28.30). Says what is
 *  wrong, or nothing. */
function wrongWith(name: string, drawn: string, room: number): string | undefined {
  const words = name.split(/\s+/);
  if (drawn === name || drawn === words[0]) return undefined;
  if (!drawn.endsWith(ELLIPSIS)) return `"${drawn}" is cut with no "…"`;
  const kept = drawn.slice(0, -ELLIPSIS.length);
  if (words[0].length * 7 > room && words[0].startsWith(kept) && kept !== words[0])
    return kept === "" ? `"${drawn}" keeps nothing of "${words[0]}"` : undefined;
  if (TRIMMED.test(kept)) return `"${drawn}" ends on punctuation`;
  const keptWords = kept.split(" ");
  const last = keptWords.length - 1;
  const whole = keptWords.every((word, i) =>
    i < last ? word === words[i] : words[i]?.replace(TRAILING_PUNCTUATION, "") === word,
  );
  return whole ? undefined : `"${drawn}" ends inside a word`;
}

describe("the word cut", () => {
  it("a_very_long_branch_name_is_cut_at_whole_words (R-338, R-449, R-458)", () => {
    expect(cut(A_VERY_LONG_BRANCH_NAME, 120).drawn).toBe("when a person…");
    expect(cut(A_VERY_LONG_BRANCH_NAME, 200).drawn).toBe("when a person clicks a…");
    expect(cut(A_VERY_LONG_BRANCH_NAME, 276).drawn).toBe("when a person clicks a branch in the…");
    // 118 characters, at seven pixels each: drawn whole once its box holds them.
    expect(cut(A_VERY_LONG_BRANCH_NAME, 826)).toEqual({
      drawn: A_VERY_LONG_BRANCH_NAME,
      cut: false,
      clipped: false,
      width: 826,
    });
    expect(cut(A_VERY_LONG_BRANCH_NAME, 825).cut).toBe(true);
  });

  it("trims a cut's trailing punctuation before its …", () => {
    // "Guard," fits with "…" in 49 px; it is drawn "Guard…", never "Guard,…".
    expect(cut("Guard, a path is no program", 56).drawn).toBe("Guard…");
    expect(cut("Settings; the proxy page", 80).drawn).toBe("Settings…");
    expect(cut("Theme specimen — dark contrast floors", 130).drawn).toBe("Theme specimen…");
  });

  it("trims CJK and fullwidth punctuation, and a word's own …, before its …", () => {
    // "設定…" is 21 px and "設定、 プロキシ…" 63: in 60 px the cut keeps one word, its 、 trimmed.
    expect(cut("設定、 プロキシ 画面", 60).drawn).toBe("設定…");
    expect(cut("確認。 次 の 手順", 30).drawn).toBe("確認…");
    expect(cut("Ready？ Start the run", 60).drawn).toBe("Ready…");
    // Never "wait……": the word's own … is trimmed before the cut's.
    expect(cut("wait… then go on", 50).drawn).toBe("wait…");
  });

  it("draws a first word that fits, with no room for its …, whole and says it is cut", () => {
    // "Chat" is 28 px and "Chat…" 35: in 30 px the first word is drawn, not clipped, and the
    // name is cut, so its row says it whole in its tooltip as a reader hears it.
    expect(cut("Chat pane band rows", 30)).toEqual({
      drawn: "Chat",
      cut: true,
      clipped: false,
      width: 28,
    });
  });

  it("cuts a first word wider than its box by characters, and ends it with … (D28.30)", () => {
    // 40 px holds "Supe…" (35 px), never the word clipped to nothing at the box's edge.
    expect(cut("Supercalifragilisticexpialidocious-and-then-some is one word", 40)).toEqual({
      drawn: "Supe…",
      cut: true,
      clipped: false,
      width: 35,
    });
    expect(cut("Guard, a path is no program", 20)).toEqual({
      drawn: "G…",
      cut: true,
      clipped: false,
      width: 14,
    });
  });

  it("a_one_word_name_in_a_narrow_box_draws_its_start_and_an_ellipsis (D28.30, R-471)", () => {
    // The narrowed head's name at twice the text: one word, with no white space to cut at.
    expect(cut("narrow-the-explorer", 50).drawn).toBe("narrow…");
    // However narrow the box, the name is never drawn empty: its first character and "…",
    // clipped at the box's edge only when even they do not fit.
    expect(cut("narrow-the-explorer", 0)).toEqual({
      drawn: "n…",
      cut: true,
      clipped: true,
      width: 14,
    });
    // A character is a grapheme: an emoji with its modifier is never split.
    expect(cut("👍🏽approved-by-review", 20).drawn).toBe("👍🏽…");
  });

  it("no_name_ends_inside_a_word_or_on_punctuation (R-592), at every width from 40 to 400 px", () => {
    const wrong: string[] = [];
    for (const name of NAMES)
      for (let room = 40; room <= 400; room += 4) {
        const { drawn, width, clipped } = cut(name, room);
        const fault = wrongWith(name, drawn, room);
        if (fault !== undefined) wrong.push(`${room} px: ${fault}`);
        if (!clipped && width > room) wrong.push(`${room} px: "${drawn}" takes ${width} px`);
      }
    expect(wrong).toEqual([]);
  });
});

/** A row's parts at `room` px, given way as C81 says. */
const ROW: RowParts = {
  name: "Guard, a path is no program at all",
  number: "#42",
  trail: ["3 behind", "dormant in 4d"],
  tag: "site",
  age: "2d",
  size: "4.1 GB",
  gap: 8,
};

describe("giving way", () => {
  it("parts_give_way_in_c81_s_order (R-503): trail words, the repo tag, the age, then the name", () => {
    const seen = [];
    for (let room = 600; room >= 40; room -= 4) {
      const given = giveWay(ROW, room, SEVEN_A_CHARACTER, FONT);
      // The pull request's number and the size never give way.
      expect(given.number, `${room} px`).toBe("#42");
      expect(given.size, `${room} px`).toBe("4.1 GB");
      seen.push(given);
    }
    // Wide: everything, the name whole.
    expect(seen[0]).toMatchObject({
      name: { drawn: ROW.name, cut: false },
      trail: ROW.trail,
      tag: "site",
      age: "2d",
    });
    // The narrowest: the name down to its first word, or below it the start of that word, cut by
    // characters, and "…" (D28.30).
    const narrowest = seen.at(-1);
    expect(narrowest?.trail).toEqual([]);
    expect(narrowest?.tag).toBeUndefined();
    expect(narrowest?.age).toBeUndefined();
    expect(narrowest?.name.drawn).toMatch(/^(Guard(…)?,?|G(u(a(r)?)?)?…)$/u);
    expect(seen.some((one) => one.name.drawn === "Guard…")).toBe(true);
    for (const one of seen) {
      const at = JSON.stringify(one);
      // Each part goes only once the one before it in C81's order has gone.
      if (one.tag === undefined) expect(one.trail, at).toEqual([]);
      if (one.age === undefined) expect(one.tag, at).toBeUndefined();
      if (one.name.cut) expect(one.age, at).toBeUndefined();
      // The trail's words go from its end.
      expect(ROW.trail.slice(0, one.trail.length), at).toEqual(one.trail);
    }
    // Every step is taken on the way down: one trail word, both, the tag, the age.
    const steps = new Set(
      seen.map((one) => `${one.trail.length}/${one.tag ?? "-"}/${one.age ?? "-"}`),
    );
    expect([...steps]).toEqual(["2/site/2d", "1/site/2d", "0/site/2d", "0/-/2d", "0/-/-"]);
  });

  it("measures the parts other than the name in their own font", () => {
    // A trail drawn twice as wide as the name's font: its words go sooner.
    const wide = (text: string, font: string) =>
      SEVEN_A_CHARACTER(text, font) * (font === "trail" ? 2 : 1);
    const parts = { ...ROW, partFont: "trail" };
    expect(giveWay(ROW, 552, SEVEN_A_CHARACTER, FONT).trail).toEqual(ROW.trail);
    expect(giveWay(parts, 552, wide, FONT).trail).toEqual([]);
  });

  it("holds a row with no trail, tag or age to its name, number and size", () => {
    const given = giveWay(
      { name: "Chat pane band rows", number: "#1", trail: [], size: "1 GB", gap: 8 },
      100,
      SEVEN_A_CHARACTER,
      FONT,
    );
    // 100 - "#1" (14) - "1 GB" (28) - two gaps (16) leaves 42 px: "Chat…" is 35.
    expect(given).toMatchObject({ name: { drawn: "Chat…" }, number: "#1", size: "1 GB" });
  });
});
