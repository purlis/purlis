// PROTOTYPE (#10907), throwaway: never merged. What the closed card of an ask says, for every kind in
// the same few places: what happens, to what, the one thing that is grave, and what is folded.
import type { Ask, FileChange } from "./cards";
import { lies, linesOf, raw, withheldSays } from "./raw";

/** Its own backticks are not ours. */

export type Face = {
  /** The act as purlis knows it, in one sentence: verb, thing, place. A command in it is in backticks. */
  line: string;
  /** What happens, in one line. */
  title: string;
  /** To what: a branch, a host, a command. */
  what?: string;
  /** `what` is a machine's own words. */
  code?: boolean;
  /** The gravest thing, alone, in words. */
  grave?: string;
  /** The same, short, for where the count stands after it. */
  short?: string;
  /** So many more changes are to be looked at. */
  more?: number;
  /** The only one more, by its name. */
  one?: string;
  /** The other warnings, each a line of its own: a number beside a yes says nothing (180). */
  also?: readonly string[];
  /** The chat's own sentence, only where it says more than the act does. */
  why?: string;
  /** The one quiet row: what is behind it. */
  fold?: string;
  /** It has to be opened, in place, before its yes: what the first answer says until then. */
  first?: string;
};
export const ago = (since: number) => { const m = Math.round((Date.now() - since) / 60_000); return m < 1 ? "now" : m < 60 ? `${m} min` : `${Math.floor(m / 60)} h`; };
/** A change this short is read in its card. */
export const isSmall = (ask: Ask) => ask.files !== undefined && (ask.others?.length ?? 0) === 0 && ask.files.reduce((sum, one) => sum + one.lines.length, 0) <= 6;

/** The gravest first: what gives something away, then what runs at another time, then what got tighter.
 * The last of each is short enough to stand whole before "and 2 more". */
const GRAVE: [RegExp, (name: string) => string, string][] = [
  [/^Publishes on every/, (name) => `${name} publishes on every v* tag`, "v* tags now publish"],
  [/^May sign in elsewhere/, (name) => `${name} may sign in elsewhere as this repo`, "It may sign in elsewhere"],
  [/^Decides who reviews/, () => "Anyone in acme may review now", "Anyone may review now"],
  [/^Runs on weekdays/, (name) => `${name} runs on weekdays only now`, "Runs on weekdays only"],
  [/^May only read/, (name) => `${name} may only read the repo now`, "Runs may only read"],
];
const gravest = (files: readonly FileChange[]) => {
  for (const [is, says, short] of GRAVE) for (const one of files) if (one.says.some((two) => is.test(two))) return { grave: says(one.path.split("/").at(-1)!), short };
  return undefined;
};
const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
/** Longer than this, a command is not read at a glance: its yes waits until it was opened. */
const LONG = 90;

/** What of a command can do harm, the gravest first, in its own letters. */
const HARM: [RegExp, (part: string, all: string) => string][] = [
  [/\brm\s+(?:-\S+\s+)*[^\s;|&-][^\s;|&]*|\bgit\s+(?:clean\s+-\w*f\w*|reset\s+--hard|branch\s+-D\s+\S+)|\s-delete\b/, (part) => `It deletes: \`${part.trim()}\``],
  [/\|\s*(?:sudo\s+)?(?:ba|z)?sh\b/, (part) => `It runs what it downloads: \`${part}\``],
  [/--force\b(?!-with-lease)|\bsudo\b/, (part) => `It has \`${part}\``],
  [/\$[A-Z][A-Z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD)\b/, (part, all) => { const host = /https?:\/\/([^/\s"']+)/.exec(all)?.[1]; return host ? `It sends \`${part}\` to \`${host}\`` : `It uses \`${part}\``; }],
  [/-X\s+(?:POST|PUT|DELETE)\b/, (part) => `It changes something there: \`${part}\``],
];
const harmIn = (command: string) => { const all = HARM.flatMap(([is, says]) => { const part = is.exec(command)?.[0]; return part ? [says(part, command)] : []; }); return all.length ? { grave: all[0], short: all[0], also: all.slice(1) } : {}; };

/** The gravest thing a command says of itself, at any length: it stands on its card and puts it among the grave ones (150). */
export const harmOf = (ask: Ask) => (ask.kind === "permission" && ask.command && !/^Approve /.test(ask.short) ? harmIn(raw(ask.command)).grave : undefined);

/** What of a yes asks a second time, by the classes of today's app (askrisk.rs): a delete, a protected push, a production host, a
 *  write outside the project, and every stored key or password that is handed over. Never offered as a rule (180). */
const RISKS: [RegExp, (hit: RegExpExecArray) => string][] = [
  [/(?:^|[;&|(`]|\bsudo |\bxargs )\s*(?:rm|rmdir|unlink|git rm(?! --cached))\s+((?:-\S+\s+)*)([^\s;|&`]+)/m, (hit) => `Allow deleting \`${hit[2]}\`?`],
  [/\bfind\b.*\s-delete\b/, () => "Allow deleting what find matches?"],
  [/\bgit\s+branch\s+(?:-\w*[dD]\w*|--delete)\s+(\S+)/, (hit) => `Allow deleting \`${hit[1]}\`?`],
  [/\bgit\s+push\b.*(?:\s--delete\s+|\s:)(\S+)/, (hit) => `Allow deleting \`${hit[1]}\` on the host?`],
  [/\bgit\s+push\b.*\s(?:--all|--mirror)\b/, () => "Allow a push of every branch?"],
  [/\bgit\s+push\b.*[\s:](main|master|release\/\S+)(?:\s|$)/, (hit) => `Allow a push to \`${hit[1]}\`?`],
  [/\b((?:[\w-]+\.)*(?:[\w-]+-)?(?:prod|production)(?:-[\w-]+)?(?:\.[\w-]+)+)\b/, (hit) => `Allow reaching \`${hit[1]}\`?`],
  [/(?:>\s*|\btee\s+(?:-a\s+)?|\b(?:cp|mv)\s+\S+\s+)((?:~|\/(?!dev\/null)|\.\.\/)\S*)/, () => "Allow a write outside the project?"],
];
export function riskOf(ask: Ask): string | undefined {
  if (ask.kind === "login") return `Give the password to ${raw(ask.q.split("`")[1] ?? "this site")}?`;
  if (ask.kind === "run") return ask.yes?.again;
  if (ask.kind !== "permission" && ask.kind !== "reach") return undefined;
  const said = ask.kind === "reach" ? ask.q.split("`")[1] ?? "" : ask.command ?? "";
  for (const [is, asks] of RISKS) { const hit = is.exec(said); if (hit) return ask.yes?.again ?? raw(asks(hit)).replaceAll("\uE000", "`"); }
  return undefined;
}

/** Two rows at most: a place too long for them says its repo in the details. */
const inRepo = (says: string, ask: Ask) => { const whole = `${says} of ${ask.where?.split("/").at(-1)}`; return whole.length > 66 ? says : whole; };

/** What git wrote by itself says nothing that the act does not. */
const says = (quote: string | undefined) => (quote && !/^Merge \S+ into /.test(quote) ? quote : undefined);

/** Every text of an ask that a chat can write. */
const saidIn = (ask: Ask) => [ask.q, ask.short.replaceAll("⏎", " "), ask.quote, ask.words, ...(ask.brief ?? []), ...(ask.rules ?? []).flat(), ...(ask.details ?? []).flat()];
export const liesIn = (ask: Ask) => lies([ask.command, ...saidIn(ask)]);
/** Why this ask has no Allow at all, in one line; nothing where it may be allowed. */
export const withheldOf = (ask: Ask) => withheldSays(ask.command, saidIn(ask));
/** Its name on one line, each end of a line drawn. */
export const onOneLine = (ask: Ask) => (ask.command !== undefined && ask.kind === "permission" && linesOf(ask.command).length > 1 ? `Run ${linesOf(ask.command).join(" ⏎ ")}` : ask.short);
const LIES = { hidden: "It holds characters nobody can see, so it can't be allowed", address: "This address has a letter that is not a plain one" };
export function faceOf(ask: Ask): Face {
  const is = { why: says(ask.quote), ...face(ask) }, lie = liesIn(ask);
  // No Allow: the command stands whole at once, its harm stays, and the reason is a line of its own.
  if (withheldOf(ask)) return { ...is, ...(ask.command && ask.kind === "permission" ? { title: "Run a command", what: raw(ask.command), code: true } : {}), first: undefined, fold: undefined };
  return lie ? { ...is, grave: LIES[lie], short: LIES[lie], more: 0, also: [...(is.grave ? [is.grave] : []), ...(is.also ?? [])] } : is;
}
function face(ask: Ask): Face {
  const files = ask.files ?? [], others = ask.others ?? [];
  const all = files.length + others.length;
  const to = ask.q.split("`").at(-2) ?? "";
  const host = ask.q.split("`")[1] ?? "";
  const long = (ask.command?.length ?? 0) > LONG;
  switch (ask.kind) {
    case "push": {
      const only = files.length === 1 && others.length === 0 ? files[0].path.split("/").at(-1)! : undefined;
      const more = files.filter((one) => one.says.length > 0).length - 1;
      return {
        line: inRepo(`Push ${count(all, "file")} to ${to === "CODEOWNERS" ? "main" : to}`, ask),
        title: only ? `Push ${only}` : all === files.length ? `Push ${count(all, "CI file")}` : `Push ${count(all, "file")}, ${files.length} for CI`, what: to,
        short: ask.signIn ? "It needs another sign-in" : gravest(files)?.short,
        grave: ask.signIn ? "It needs a sign-in that allows CI files" : gravest(files)?.grave ?? `Changes ${count(files.length, "CI file")}`,
        more: Math.max(0, ask.signIn ? more + 1 : more),
        one: !ask.signIn && more === 1 ? files.filter((one) => one.says.length > 0 && !gravest([one])?.short.startsWith(gravest(files)?.short ?? "-"))[0]?.path.split("/").at(-1) : undefined,
        fold: isSmall(ask) ? `Its ${files[0].lines.length} lines` : more > 0 ? `${more} more to look at` : "Its files", first: isSmall(ask) ? "View changes" : undefined,
      };
    }
    case "merge": return { line: inRepo(ask.short, ask), title: ask.short, what: `${raw(others[0]?.path.split("/").at(-1) ?? "")} and ${others.length - 1} more files`, grave: "lint failed. It is not a required check", fold: count(all, "file") };
    case "tag": return { line: inRepo(`${ask.short} on main`, ask), title: ask.short, what: `main, as of ${ask.commit}`, grave: "release.yml publishes on this tag", fold: "Its commit" };
    case "release": return { line: inRepo("Publish release v2.4.0", ask), title: ask.short, what: "acme/web-shop, for everyone", grave: "Whoever watches it gets a mail", fold: "Its notes" };
    case "permission": return /^Approve /.test(ask.short) ? { line: `${ask.short}: \`${raw(ask.command!)}\``, title: ask.short, what: raw(ask.command!), code: true } : ask.risk
      ? { line: `Run \`${raw(ask.command!)}\``, title: "Push to main", what: raw(ask.command!), code: true, grave: "main is protected. There is no undo" }
      : { line: long ? "Run a long command" : `Run \`${raw(ask.command!)}\``, title: "Run a command", what: long ? undefined : raw(ask.command!), code: true, fold: long ? "The whole command" : undefined, first: long ? "Read it" : undefined, ...harmIn(raw(ask.command!)) };
    case "reach": return { line: `Reach ${raw(host)} until this chat ends`, title: `Reach ${raw(host)}`, what: "Until this chat ends" };
    case "run": return { line: "Let curl use API_KEY for api.example.com", title: ask.short, what: "For api.example.com, from vault team", grave: "It is ./bin/curl, not the usual curl", fold: "The whole command", first: "Read it" };
    case "login": return { line: `${raw(ask.short)} as bot`, title: raw(ask.short), what: `${raw(ask.details?.find(([one]) => one === "Address")?.[1].replace("https://", "") ?? "")}, with its password from vault team`, grave: "First time on this site", fold: "Its address" };
    case "policy": return { line: "Loosen 9 rules for every chat on this machine", title: "Loosen 9 rules", what: "On this machine, for every chat", grave: "Secrets go out without asking you", fold: "8 more to look at", first: "Read them" };
    case "dispatch": return { line: `${ask.short} on this Mac`, title: ask.short, what: "On this Mac, with reviewer's tools and access", fold: `Its brief, ${ask.brief!.length} lines` };
    case "elsewhere": return { line: ask.q, title: ask.q, what: ask.facts?.[0]?.says };
    case "secret": return { line: ask.q, title: ask.q, what: ask.facts?.[0]?.says };
    case "question": return { line: raw(ask.q), title: raw(ask.q), what: ask.words };
    // Two things under one yes: they are read before it.
    case "settings": return ask.rules
      ? { line: "Allow two things on this machine", title: "Allow two things on this machine", what: "This project expects them", fold: "What they are", first: "Read them" }
      : { line: ask.q.replace(/\?$/, ""), title: ask.short, what: `One was added: ${raw(ask.command ?? "")}` };
    case "save": return { line: ask.q, title: ask.q, what: "The forge refused it. Your changes are safe on this machine" };
    case "runner": return { line: ask.q, title: ask.q, what: "No answer since 11:20" };
    default: return { line: ask.q, title: ask.q, what: ask.facts?.[0]?.says };
  }
}
