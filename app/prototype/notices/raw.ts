// PROTOTYPE (#10909), throwaway. What a chat wrote is drawn as it is: what cannot be seen, or looks like another letter, is
// named where it stands. Which cannot be seen is the app's own table (app/src/invisible.ts).
import { blankOf, flagged, hides, markOf } from "../../src/invisible";

/** Letters and signs that pass for plain ones: other alphabets beside plain letters, a script g, slashes and dots that are none. */
const LIKE = /[\p{Script=Greek}\p{Script=Cyrillic}\p{Script=Armenian}\p{Script=Cherokee}\u0250-\u02AF\u2024\u2044\u2215\u29F8\u2100-\u214F\u{1D400}-\u{1D7FF}\uFF01-\uFF5E]/u;
const OTHER = /[\p{Script=Greek}\p{Script=Cyrillic}]/u;
const HOST = /:\/\/|[^\s.]\.[^\s.]{2,}/u;
/** Looks like a space and is none; the empty Braille cell is not in the app's table. */
const blank = (ch: string) => ch === "\u2800" || blankOf(markOf(ch)) !== undefined;
/** Its own backticks are not ours; they are kept as this until they are drawn. */
const TICK = "\uE000";
/** `strict`: a machine's own words, where every other alphabet and every letter of an address that is not plain is named. */
export function plain(text: string, strict = false): string {
  const all = flagged(text, "kept");
  let out = "", at = 0;
  for (const token of text.split(/([ \n\t]+)/)) {
    const letters = [...token];
    const mixed = /[A-Za-z]/.test(token), host = strict ? HOST.test(token) : token.includes("://");
    letters.forEach((ch, n) => {
      const { hidden } = all[at + n];
      const named = letters[n + 1] === "⟦" && letters[n + 2] === "U";
      if (ch === TICK || ch === " " || ch === "\n" || ch === "\t" || ch === "⟦" || ch === "⟧" || ch === "⏎" || ch === "⇥" || named || ch.codePointAt(0)! < 127) out += hidden && ch.codePointAt(0)! < 32 && !/[\n\t]/.test(ch) ? markOf(ch) : ch;
      else if (hidden || blank(ch)) out += markOf(ch);
      else out += (host && !/\p{Emoji_Presentation}/u.test(ch)) || (strict && OTHER.test(ch)) || (mixed && LIKE.test(ch)) ? ch + markOf(ch) : ch;
    });
    at += letters.length;
  }
  return out;
}
export const raw = (text: string) => plain(text, true).replaceAll("\t", "⇥").replaceAll("`", TICK);

/** Why a command gets no Allow, as in today's app (InboxAsks.tsx, #3502, #3202): it runs over several lines, or holds what nobody can
 *  see, which is named. The new window is never looser than the old one (179). */
export const linesOf = (command: string) => command.replace(/\n+$/, "").split("\n");
export function withheldSays(command: string | undefined, said: readonly (string | undefined)[] = []): string | undefined {
  const n = command === undefined ? 1 : linesOf(command).length;
  const all = [command, ...said].filter((one): one is string => one !== undefined).join(" ").replaceAll("\n", " ").replaceAll("\t", " ");
  const mark = /⟦[^⟧]*⟧/.exec([...all].filter((ch) => ch !== " " && (hides(ch, "kept") || blank(ch))).map((ch) => markOf(ch)).join(""))?.[0];
  if (n < 2 && !mark && lies([command, ...said]) !== "hidden") return undefined;
  return `Allow is not offered. ${[n > 1 && `It runs over ${n} lines.`, (mark || n < 2) && `It holds ${mark ?? "characters"}, which nobody can see.`].filter(Boolean).join(" ")}`;
}

/** What an ask's own words hide: nothing, an address with a letter that is not plain, or what nobody can see. */
export function lies(said: readonly (string | undefined)[]): "hidden" | "address" | undefined {
  const all = said.filter((one): one is string => one !== undefined);
  if (all.some((one) => hides(one, "kept") || [...one].some((ch) => ch !== " " && ch !== "\n" && ch !== "\t" && blank(ch)))) return "hidden";
  // eslint-disable-next-line no-control-regex
  return all.some((one) => one.split(/[ \n\t`]+/).some((token) => HOST.test(token) && /[^\u0000-\u007F]/.test(token) && !/^[^\p{L}]*$/u.test(token))) ? "address" : undefined;
}
