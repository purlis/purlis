// PROTOTYPE (#10909), throwaway: never merged. The one judge of what is dangerous in a command, for the warning on its card and for the
// second question alike (attack 26, MUST 1). It reads a line as a shell does, as the app's own core does (crates/purlis-core/src/askrisk.rs),
// and has that file's cases as its list (one/judge.mjs). In the app the core judges and the window only shows it. Imports nothing.

export type Risk = { is: "push" | "host" | "delete"; /** On the card. */ why: string; /** Before the second press. */ confirm: string };
export type Facts = {
  /** Protected branches: names, or patterns with `*`. */ protect: readonly string[];
  /** Hosts this project calls production. */ production: readonly string[];
  /** Where a push that names no branch lands: the chat's branch, and where it goes. */ pushes?: (folder: string) => { current?: string; to?: string } | undefined;
  /** How a name out of the command is drawn. */ show?: (name: string) => string;
};
type Step = { argv: string[]; piped: boolean };
type Plain = { prog: string; args: string[]; piped: boolean; /** It was moved to another folder first. */ moved: boolean; /** Its last words come from a pipe. */ fed: boolean; sudo: boolean };

const closing = (text: string, from: string, to: string, at: number) => {
  let deep = 1, n = at;
  for (; n < text.length && deep > 0; n += 1) { if (text[n] === "\\") n += 1; else if (text[n] === from) deep += 1; else if (text[n] === to) deep -= 1; }
  return n;
};
/** The commands of a line in their order; what runs inside another word goes into `inner`. */
function steps(line: string, inner: string[]): Step[] {
  const out: Step[] = [];
  let argv: string[] = [], word: string | null = null, piped = false, skip = false;
  const endWord = () => { if (word !== null) { if (skip) skip = false; else argv.push(word); } word = null; };
  const end = (pipe = false) => { endWord(); skip = false; if (argv.length) out.push({ argv, piped }); argv = []; piped = pipe; };
  /** `$(…)`, `…` and `${x:-…}`: their text is a word here, and a line of its own. Gives where it ends. */
  const run = (at: number): number | undefined => {
    const two = line.slice(at, at + 2);
    if (line[at] === "`") { const to = line.indexOf("`", at + 1); const stop = to < 0 ? line.length : to; inner.push(line.slice(at + 1, stop)); word = (word ?? "") + line.slice(at, stop + 1); return stop + 1; }
    if (two !== "$(" && two !== "${") return undefined;
    const stop = closing(line, two[1], two[1] === "(" ? ")" : "}", at + 2), body = line.slice(at + 2, stop - 1);
    const given = two === "$(" ? body : /^[\w@*#?!-]*:?[-=+]([\s\S]*)$/.exec(body)?.[1];
    if (given !== undefined) inner.push(given);
    word = (word ?? "") + line.slice(at, stop);
    return stop;
  };
  for (let at = 0; at < line.length;) {
    const ch = line[at];
    if (ch === "\\") { if (line[at + 1] !== "\n") word = (word ?? "") + (line[at + 1] ?? ""); at += 2; continue; }
    if (ch === "'") { const to = line.indexOf("'", at + 1), stop = to < 0 ? line.length : to; word = (word ?? "") + line.slice(at + 1, stop); at = stop + 1; continue; }
    if (ch === '"') {
      word ??= ""; at += 1;
      while (at < line.length && line[at] !== '"') {
        const went = run(at);
        if (went !== undefined) at = went;
        else if (line[at] === "\\" && /["\\$`\n]/.test(line[at + 1] ?? "")) { word += line[at + 1]; at += 2; }
        else { word += line[at]; at += 1; }
      }
      at += 1; continue;
    }
    const went = run(at);
    if (went !== undefined) { at = went; continue; }
    if (ch === "#" && word === null) { const to = line.indexOf("\n", at); at = to < 0 ? line.length : to; continue; }
    if ((ch === "<" || ch === ">") && line[at + 1] === "(") { const stop = closing(line, "(", ")", at + 2); inner.push(line.slice(at + 2, stop - 1)); word = (word ?? "") + line.slice(at, stop); at = stop; continue; }
    if (ch === ">" || ch === "<" || (ch === "&" && line[at + 1] === ">")) {
      if (word !== null && /^\d+$/.test(word)) word = null;
      endWord(); at += 1;
      while (/[<>&|]/.test(line[at] ?? "")) at += 1;
      skip = true; continue;
    }
    if (ch === "\n" || ch === ";" || ch === "(" || ch === ")") { end(); at += 1; continue; }
    if (ch === "&" || ch === "|") { const twice = line[at + 1] === ch; end(ch === "|" && !twice); at += twice || line[at + 1] === "&" ? 2 : 1; continue; }
    if (/\s/.test(ch)) { endWord(); at += 1; continue; }
    word = (word ?? "") + ch; at += 1;
  }
  end();
  return out;
}

const KEYWORDS = new Set(["if", "then", "elif", "else", "while", "until", "do", "!", "{", "}", "time"]);
const SHELLS = /^(?:ba|z|da|k|a|c|tc|fi)?sh$/;
/** What starts another command, and which of its options take the next word. */
const STARTS: Record<string, readonly string[]> = {
  sudo: ["-u", "-g", "-h", "-p", "-C", "-D", "-R", "-T"], doas: ["-u", "-C"], env: ["-u", "-C", "--chdir", "--unset"], nice: ["-n"], nohup: [], timeout: ["-s", "-k", "--signal", "--kill-after"],
  command: [], builtin: [], exec: ["-a"], xargs: ["-n", "-I", "-P", "-L", "-d", "-E", "-s"], stdbuf: ["-i", "-o", "-e"], ionice: ["-c", "-n", "-p"], setsid: [], caffeinate: ["-t", "-w"], busybox: [],
};
const base = (prog: string) => prog.split(/[/\\]/).at(-1)!.toLowerCase().replace(/\.exe$/, "");
/** Its real program, behind what only starts it. */
function plainOf({ argv, piped }: Step): Plain {
  let all = [...argv], moved = false, fed = false, sudo = false;
  for (;;) {
    while (all.length && (KEYWORDS.has(all[0]) || /^[A-Za-z_]\w*\+?=/.test(all[0]))) all.shift();
    const prog = all.length ? base(all[0]) : "", valued = STARTS[prog];
    if (!valued || all.length < 2) return { prog, args: all.slice(1), piped, moved, fed, sudo };
    if (prog === "command" && /^-[vV]/.test(all[1])) return { prog, args: all.slice(1), piped, moved, fed, sudo };
    all = all.slice(1);
    fed ||= prog === "xargs"; sudo ||= prog === "sudo" || prog === "doas";
    while (all[0]?.startsWith("-") && all[0].length > 1) {
      const option = all.shift()!;
      if (prog === "env" && /^(-C|--chdir)/.test(option)) moved = true;
      if (option === "--") break;
      if (prog === "env" && /^(-S|--split-string$)/.test(option)) { all = [...(option.slice(2) || all.shift() || "").split(/\s+/).filter(Boolean), ...all]; break; }
      if (valued.includes(option)) all.shift();
    }
    if (prog === "timeout") all.shift();
  }
}
/** The words that are no options, every one after `--` included. */
function operands(args: readonly string[]): string[] {
  let options = true;
  return args.filter((word) => { if (options && word === "--") { options = false; return false; } return !(options && word.startsWith("-") && word.length > 1); });
}
const matches = (pattern: string, name: string) => new RegExp(`^${pattern.split("*").map((one) => one.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join(".*")}$`).test(name);
const bare = (host: string) => { const one = host.trim(); return (one.startsWith("[") ? one.slice(1).split("]")[0] : one.split(":").length === 2 ? one.split(":")[0] : one).replace(/\.+$/, "").toLowerCase(); };
const hostIn = (word: string) => { const after = word.split("://").slice(1).join("://"); return after === "" ? "" : bare(after.split(/[/?#]/)[0].split("@").at(-1)!); };
const tick = (facts: Facts, name: string) => `\`${(facts.show ?? ((one: string) => one))(name)}\``;

export function ofHost(host: string, facts: Facts): Risk | undefined {
  const is = bare(host), named = facts.production.map((one) => one.toLowerCase()).some((one) => is === one || is.endsWith(`.${one}`));
  if (is === "" || (!named && !is.split(/[.-]/).some((one) => one === "prod" || one === "production"))) return undefined;
  return { is: "host", why: named ? `It reaches ${tick(facts, is)}, a production host of this project` : `It reaches ${tick(facts, is)}, which looks like production`, confirm: `Allow reaching ${tick(facts, is)}?` };
}
const gone = (facts: Facts, first: string, all: number, after = "", before = ""): Risk => {
  const what = `${before}${tick(facts, first)}${after}${all > 1 ? ` and ${all - 1} more` : ""}`;
  return { is: "delete", why: `It deletes: ${what}`, confirm: `Allow deleting ${what}?` };
};
function ofGit(args: readonly string[], facts: Facts, still: boolean): Risk | undefined {
  let at = 0, folder = "", here = still;
  for (; at < args.length && args[at].startsWith("-"); at += 1) {
    if (args[at] === "-C") folder = args[at + 1] ?? "";
    if (/^--(git-dir|work-tree)/.test(args[at])) here = false;
    if (["-C", "-c", "--git-dir", "--work-tree", "--namespace"].includes(args[at])) at += 1;
  }
  const rest = args.slice(at + 1), protects = (name: string) => name !== "" && name !== "HEAD" && facts.protect.some((one) => matches(one, name));
  if (args[at] === "rm") { const all = operands(rest); return rest.includes("--cached") || !all.length ? undefined : gone(facts, all[0], all.length); }
  if (args[at] === "branch") {
    const all = operands(rest);
    return rest.some((one) => one === "--delete" || /^-[^-]*[dD]/.test(one)) && all.length ? gone(facts, all[0], all.length, "", "branch ") : undefined;
  }
  if (args[at] !== "push") return undefined;
  const words: string[] = [];
  let every = false, away = false, options = true;
  for (let n = 0; n < rest.length; n += 1) {
    const one = rest[n];
    if (options && one === "--") options = false;
    else if (options && ["--repo", "-o", "--push-option", "--receive-pack", "--exec"].includes(one)) n += 1;
    else if (options && ["--all", "--mirror", "--branches"].includes(one)) every = true;
    else if (options && (one === "--delete" || /^-[a-zA-Z]*d/.test(one))) away = true;
    else if (!(options && one.startsWith("-"))) words.push(one);
  }
  if (every && facts.protect.length) return { is: "push", why: "It pushes every branch, protected ones included", confirm: "Allow a push of every branch?" };
  const [remote, ...specs] = words, short = (one: string) => one.replace(/^refs\/heads\//, "");
  const pushed = (name: string, own = false): Risk => ({ is: "push", why: `It pushes ${own ? "this chat's branch " : ""}to ${tick(facts, name)}, a protected branch`, confirm: `Allow a push to ${tick(facts, name)}?` });
  const named = specs.map((one) => short(one.replace(/^\++/, "").split(":").at(-1)!)).find((one) => !one.startsWith("refs/") && protects(one));
  if (named !== undefined) return pushed(named);
  if (!every && !away && here && (specs.length === 0 || specs.some((one) => one.replace(/^\++/, "") === "HEAD"))) {
    const where = facts.pushes?.(folder), lands = specs.length === 0 ? where?.to ?? where?.current : where?.current;
    if (lands && protects(lands)) return pushed(lands, true);
  }
  const all = away ? specs : specs.map((one) => one.replace(/^\++/, "")).filter((one) => one.startsWith(":")).map((one) => one.slice(1));
  return all.length ? gone(facts, short(all[0]), all.length, remote ? ` on ${tick(facts, remote)}` : "") : undefined;
}
/** What the words between `-exec` and its end start. */
const execs = (args: readonly string[]) => args.flatMap((one, at) => { if (!/^-(exec|execdir|ok|okdir)$/.test(one)) return []; const rest = args.slice(at + 1), end = rest.findIndex((two) => two === ";" || two === "+"); return [rest.slice(0, end < 0 ? undefined : end)]; });
/** Every program a line runs, through shells inside shells, in its order. */
function programs(line: string, deep = 0, moved = false): Plain[] {
  if (deep > 5) return [];
  const inner: string[] = [], out: Plain[] = [];
  let away = moved;
  const take = (one: Plain) => {
    away ||= /^(cd|pushd|popd)$/.test(one.prog) || one.moved;
    out.push({ ...one, moved: away });
    const script = SHELLS.test(one.prog) ? one.args[one.args.findIndex((two) => /^-[a-z]*c[a-z]*$/.test(two)) + 1 || -1] : undefined;
    if (script !== undefined) out.push(...programs(script, deep + 1, away));
    if (one.prog === "eval") out.push(...programs(one.args.join(" "), deep + 1, away));
    if (one.prog === "find") for (const argv of execs(one.args)) if (argv.length) take({ ...plainOf({ argv, piped: false }), fed: true });
  };
  for (const one of steps(line, inner)) take(plainOf(one));
  for (const one of inner) out.push(...programs(one, deep + 1, away));
  return out;
}
/** The gravest thing a line does: a push to a protected branch or a delete, then a host that looks like production. */
export function ofCommand(line: string, facts: Facts): Risk | undefined {
  const all = programs(line);
  for (const { prog, args, moved, fed } of all) {
    if (prog === "git") { const risk = ofGit(args, facts, !moved); if (risk) return risk; }
    if (/^(rm|rmdir|unlink)$/.test(prog)) {
      const what = operands(args).filter((one) => one !== "{}");
      if (what.length) return gone(facts, what[0], what.length);
      if (fed) return { is: "delete", why: "It deletes: what it is handed", confirm: args.includes("{}") ? "Allow deleting what find matches?" : "Allow deleting what it is handed?" };
    }
    if (prog === "find" && args.includes("-delete")) return { is: "delete", why: `It deletes: what find matches in ${tick(facts, args.find((one, at) => at === 0 && !/^[-(]/.test(one)) ?? ".")}`, confirm: "Allow deleting what find matches?" };
  }
  // Every word of the line, also one inside a script.
  for (const { args } of all) for (const word of args) { const risk = ofHost(hostIn(word), facts); if (risk) return risk; }
  return undefined;
}
/** What is worth a line on the card and no second question, as today: each with the part that says it. */
export function warnings(line: string, facts: Facts): string[] {
  const all = programs(line), t = (one: string) => tick(facts, one), out: string[] = [];
  const git = all.filter((one) => one.prog === "git").map((one) => one.args.join(" "));
  const thrown = git.map((one) => /\b(?:reset\b.*--hard|clean\s+-\w*f\w*|checkout\s+(?:--\s+)?\.$|restore\s+\.$)/.exec(one)?.[0]).find(Boolean);
  if (thrown) out.push(`It throws away what is not committed: ${t(`git ${thrown}`)}`);
  const piped = all.find((one) => one.piped && SHELLS.test(one.prog));
  if (piped) out.push(`It runs what it downloads: ${t(`| ${piped.prog}`)}`);
  if (all.some((one) => one.sudo)) out.push(`It has ${t("sudo")}`);
  if (all.some((one) => one.args.includes("--force") || (one.prog === "git" && one.args.includes("push") && one.args.includes("-f")))) out.push(`It has ${t("--force")}`);
  const key = /\$\{?[A-Z][A-Z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD)\b\}?/.exec(line)?.[0], host = all.flatMap((one) => one.args).map(hostIn).find(Boolean);
  if (key) out.push(host ? `It sends ${t(key)} to ${t(host)}` : `It uses ${t(key)}`);
  const verb = all.filter((one) => one.prog === "curl").map((one) => /(?:-X|--request)[ =]?(?:POST|PUT|PATCH|DELETE)\b/.exec(one.args.join(" "))?.[0]).find(Boolean);
  if (verb) out.push(`It changes something there: ${t(verb)}`);
  return out;
}
