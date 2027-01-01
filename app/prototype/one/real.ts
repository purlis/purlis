// PROTOTYPE (#10909), throwaway: never merged. A dialog speaks of what was pressed (177 M1): its names and numbers come from the chat,
// the branch, the workspace or the project it was opened on, never from the sample its words were written with.
import { saveSays, standOf } from "./stands";
import { hearTurns, aheadOf, commitsOf, cannotMerge, doubtsOf, keptSays, looseSays, pieceOn, truthOf } from "../whole/finished";
import { isFolder } from "../whole/folder";
import type { Answer, Listed, Modal } from "./mends";
import { CLOSES, headOf, isNothing, lossLists, lossOf, QUEUES, unreadSays } from "./loss";
import { BRANCHES, branchNamed, branchOf, worksOn, type Chat } from "../whole/data";
import { get, left, under, workspacesOf, wsOf } from "../whole/store";
import { endsOf, notInMain, onlyHere } from "./onlyhere";
import { changedIn } from "../whole/pages";
import { PERSONAS, PROJECTS } from "../world";
import { factsOf } from "../settings/data";

/** What the question to publish says at this moment: its yes writes exactly that down. */
export const going = { on: "GitHub", open: false, at: "" };
export type Of = { name?: string; chat?: string };
const SAYS: Record<string, string> = { working: "working", needs: "needs you", stuck: "stuck?", waiting: "waiting for a chat", idle: "idle", ended: "finished", failed: "failed", hibernated: "hibernated", "cant-tell": "state not known" };
const many = (n: number, one: string, more = `${one}s`) => `${n} ${n === 1 ? one : more}`;
const list = (names: string[]) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);
const nameOf = (chat: Chat) => chat.name.trim() || "No name";
const people = () => { const s = get(); return Object.values(s.chats).filter((one) => one.project === s.project && !one.id.startsWith("page:") && s.order.includes(one.id)); };
const row = (chat: Chat) => ({ text: nameOf(chat), says: SAYS[chat.state] ?? chat.state });
const swap = <T,>(what: T, was: string, name: string): T => (typeof what === "string" ? what.replaceAll(was, name) : Array.isArray(what) ? what.map((one) => swap(one, was, name)) : what !== null && typeof what === "object" ? Object.fromEntries(Object.entries(what).map(([key, one]) => [key, swap(one, was, name)])) : what) as T;
const last = (one: Modal, words: string): Answer[] => one.answers.map((each, at) => (at === one.answers.length - 1 ? { ...each, words } : each));
/** Nothing to do here: said, with one way out, and no refusal of something that was not tried. */
const nothing = (one: Modal, title: string, ...lines: string[]): Modal => ({ ...one, shape: "Read only", title, subtitle: undefined, lines, lists: [], fields: [], facts: undefined, after: undefined, turn: undefined, refusal: undefined, secondStep: undefined, answers: [{ words: "Close", kind: "way out" }], startsOn: "Close", escape: "Close" });

/** A branch as the window knows it: its repo, its chat, what is committed on it and what is not. */
function branchIn(name: string) {
  const s = get(), chat = people().find((one) => branchOf(one)?.name === name);
  const repo = Object.keys(BRANCHES).find((one) => BRANCHES[one].some((each) => each.name === name)) ?? chat?.at?.repo ?? s.first?.repo ?? (chat && worksOn(chat)?.[0]) ?? wsOf(s);
  /* What lies outside its folder is on no branch: no merge takes it. */ const files = changedIn(name, s.discarded).filter((one) => one.hard?.is !== "outside").map((one) => one.file), sample = branchNamed(name);
  const made = chat?.edited !== undefined, piece = pieceOn(name);
  if (piece) { const t = truthOf(s, chat!.id, changedIn(name, s.discarded)), all = t.merged === "some" ? t.later : [...files, ...(piece.rest ?? [])]; return { name, chat, repo: t.repo, files: all, loose: t.loose, piece, t, commits: commitsOf(s, chat!.id), pushed: s.fin[chat!.id]?.out === true }; }
  // "3 changed" in Repos is what is not committed there, by the chat that works on it or by nobody.
  const loose = made ? (chat!.committed ? [] : files) : sample?.changed ? files : [], t = chat && !isFolder(s) ? { ...truthOf(s, chat.id, changedIn(name, s.discarded)), loose } : undefined;
  return { name, chat, repo, files: sample && sample.changed === 0 ? [] : files, loose, piece, t, commits: made ? Number(chat!.committed === true) : sample?.changed ? 1 + (sample.changed % 3) + Number(chat?.committed === true) : 0, pushed: sample?.pushed !== undefined || (chat !== undefined && s.fin[chat.id]?.out === true) };
}
/** A branch goes only where every commit of it is held elsewhere and its folder holds nothing; else why not. */
export function keepsBranch(name: string): string | undefined {
  const is = branchIn(name);
  if (is.commits > 0 && !is.pushed) return `${name} holds ${many(is.commits, "commit")} that ${is.commits === 1 ? "is" : "are"} nowhere else. Merge or push it first`;
  return is.loose.length ? `${many(is.loose.length, "file")} on ${name} ${is.loose.length === 1 ? "is" : "are"} not committed. Commit them first, or discard its folder` : undefined;
}
// Who can read what is published: by project, and it is said when it is not known.
const READS = ["public", "private", "internal"];


/** The commits by name, newest first: what goes into main is read, not counted (today's Merge in the Explorer's menu asks the same). */
export const commitNames = (branch: string, n: number, chat?: string): string[] => {
  const first = chat ?? branch.replaceAll("-", " ").replace(/^./, (one) => one.toUpperCase());
  return [first, "Add its test", "Say it in the docs", "Take out what nothing uses", "Use one name for it everywhere", "Handle the empty case"].slice(0, n).concat(Array.from({ length: Math.max(0, n - 6) }, (_, at) => `Small mends ${at + 1}`)).reverse();
};
export function real(one: Modal, of: Of): Modal {
  const s = get(), chat = of.chat === undefined ? undefined : s.chats[of.chat], ws = wsOf(s), project = PROJECTS[s.project];
  // The question that sends everything out names the project that is open (the first hour, S5).
  if (one.row === 16) {
    const stands = standOf(s);
    if (stands.is !== "here") return nothing(one, stands.title, stands.says);
    const turn = one.turn, short = project.toLowerCase().replace(/[^a-z0-9._-]+/g, "-"), n = factsOf.is?.commits ?? 42;
    const goes = isFolder(s) ? "All files in this folder, as they are now. Earlier versions stay on this Mac" : `All ${n} commits of this project, from the first to ${headOf(project).slice(0, 7)}`;
    const mine = <T,>(what: T): T => swap(what, "lantern's", `${project}'s`);
    return { ...mine(one), fields: one.fields.map((each) => (each.label === "Name" ? { ...each, sample: short } : each)), secondStep: undefined, ...(turn ? { turn: (chosen: Record<string, string>) => {
      going.on = chosen["Where it goes"]; going.open = chosen["Who can see it"] === "Public"; going.at = `${going.on.toLowerCase()}.com/${chosen.Owner.split(" ")[0]}/${chosen.Name}`;
      const face = mine(turn(chosen)); return { ...face, ...(isFolder(s) ? { title: `Publish ${project} to ${going.on}?` } : {}), facts: face?.facts?.map(([what, says]): [string, string] => [what, what === "What goes" ? goes : what === "What it does" ? `${says}. Later saves go there too` : says]) };
    } } : {}) };
  }
  if (one.row === 17) {
    const mine = people(), places = [...new Set(mine.map((each) => each.ws))], n = mine.length, open = s.asks.filter((each) => each.project === s.project).length;
    if (n === 0) return { ...one, title: `Close project ${project}?`, lines: ["No chat is open in it. Nothing of it on disk goes."], lists: [], answers: last(one, "Close project") };
    return { ...one, title: `Close project ${project} and end ${many(n, "chat")}?`, lines: [`${many(n, "chat ends", "chats end")} in ${list(places)}. Ending a chat ends the program it runs. There is no undo. Nothing of the project on disk goes.`, ...(open > 0 ? [`${many(open, "ask")} ${open === 1 ? "goes" : "go"} unanswered.`] : [])], lists: [{ label: n === 1 ? "The chat that ends" : `The ${n} chats that end`, rows: mine.map(row) }], answers: last(one, `Close and end ${many(n, "chat")}`) };
  }
  if ([70, 71, 73, 74].includes(one.row)) {
    const name = of.name && ((of.name === "main" && one.row === 73) || branchNamed(of.name) || people().some((each) => branchOf(each)?.name === of.name)) ? of.name : chat && branchOf(chat)?.name;
    if (!name) return nothing(one, "No branch yet", chat ? `${nameOf(chat)} has changed nothing, so it has no branch.` : "Nothing was changed here, so there is no branch.");
    const is = branchIn(name), n = is.loose.length, why = is.t && cannotMerge(is.t), doubts = is.t ? doubtsOf(is.t) : { says: [], short: "" };
    const loose = n ? `${many(n, "changed file")} on it ${n === 1 ? "is" : "are"} not committed. Ask its chat to commit first.` : "";
    const none = [`${name} holds no commit that main does not have.`, loose].filter(Boolean);
    if (one.row === 70 && is.commits > 0 && (why || n)) return nothing(one, `${name} can't be merged yet`, why ? `${why.says.replace(/\.$/, "")}.` : loose, ...(why?.sure && is.chat ? [`Ask ${nameOf(is.chat)} to do that first.`] : []));
    if (one.row === 70) return is.commits === 0 ? nothing(one, "Nothing to merge yet", ...none) : {
      ...one, title: `Merge ${name} into main?`, answers: last(one, doubts.short ? `Merge${doubts.short}` : `Merge ${many(is.commits, "commit")}`),
      facts: [["What goes", `${many(is.commits, "commit")} of ${name}, with ${many(is.files.length, "changed file")}`], ["Where to", `main in ${is.repo}, in the copy purlis keeps on this Mac`], ...doubts.says.map((says): [string, string] => [/files? not shown/.test(says) ? "Not shown" : /secret key/.test(says) ? "A secret" : "Tests", says]), ...(is.t && is.t.behindFiles.length ? [["Stays behind", `${is.t.behindFiles.join(", ")}. The tests ran with ${is.t.behindFiles.length === 1 ? "it" : "them"}, and main will not have ${is.t.behindFiles.length === 1 ? "it" : "them"}`] as [string, string]] : []), ...(is.t && is.t.saidFine.length ? [["A secret", `You said the line in ${is.t.saidFine.map((each) => each.split("/").at(-1)).join(", ")} is fine`] as [string, string]] : []), ...(is.piece?.beside ? [["Beside it", `“${is.piece.beside}” changes the same lines`] as [string, string]] : []), ...(isFolder(s) ? [["Your own folder", "It gets these files. A version of it is kept first"] as [string, string]] : [])],
      lists: [{ label: is.commits === 1 ? "The commit" : "The commits", rows: commitNames(name, is.commits, is.chat && nameOf(is.chat)).map((text) => ({ text })) }],
      lines: ["There is no undo."], details: "purlis only moves main forward. It writes no merge commit and never forces one.",
      refusal: `main has commits ${name} does not have, so it can't move forward. Merge main into ${name} first, then merge again.`,
    };
    if (one.row === 73 && name === "main") return aheadOf(s) === 0 ? nothing(one, "Nothing to push", "main has nothing that its remote does not have.") : {
      ...one, title: `Push ${many(aheadOf(s), "merge")} on main?`, answers: last(one, "Push main"), lines: ["It is pushed as it stands and never forced. Whoever can read the repo sees it. Pull it into your own folder after that."],
      facts: undefined, lists: [{ label: "What is pushed", rows: Object.entries(s.fin).filter(([, each]) => each.merged && !each.pushed).map(([each]) => ({ text: nameOf(s.chats[each]), says: "to origin/main" })) }], secondStep: undefined,
    };
    if (one.row === 73) return is.commits === 0 ? nothing(one, "Nothing to push yet", ...none) : {
      ...one, title: `Push ${name} and open its pull request?`, answers: last(one, `Push ${many(is.commits, "commit")}`),
      lines: ["It is pushed to its own name and never forced. Then its pull request into main is opened, or found.", ...(CLOSES[name] ? [`The pull request says Closes #${CLOSES[name]}: merging it closes that issue.`] : []), ...(n ? [looseSays({ loose: is.loose }, "stays here")] : [])],
      facts: undefined, lists: [{ label: "What is pushed", rows: [{ text: `${is.repo}: ${name}, ${many(is.commits, "commit")}, at ${headOf(name).slice(0, 7)}`, says: `to origin/${name}` }] }],
      // One act, one ending: a receipt in the list, no second dialog (attack 23).
      secondStep: undefined,
    };
    if (one.row === 74) return !is.pushed ? nothing(one, "No pull request yet", `Push ${name} first. purlis opens its pull request then.`) : {
      ...one, title: QUEUES.includes(is.repo) ? `Put the pull request of ${name} in the merge queue?` : `Merge the pull request of ${name} into main?`, answers: last(one, QUEUES.includes(is.repo) ? "Put it in the queue" : "Merge into main"),
      lines: [QUEUES.includes(is.repo) ? `It goes in at ${headOf(name).slice(0, 12)} and no other commit. The forge merges it once the queue's own checks pass.` : `purlis merges it now, at ${headOf(name).slice(0, 12)} and no other commit.`, ...(CLOSES[name] ? [`It closes issue #${CLOSES[name]}.`] : []), "There is no undo."],
      lists: [{ label: "The facts", rows: [{ text: "repo", says: is.repo }, { text: "branch", says: name }, { text: "commits", says: String(is.commits) }, { text: "last commit", says: headOf(name) }] }],
      // One act, one ending: a receipt in the list, no second dialog (attack 23).
      secondStep: undefined,
    };
    // Its folder is not taken away under a chat that writes in it: the same rule as on the page of its work (42.4).
    if (is.chat && ["working", "needs"].includes(is.chat.state)) return nothing(one, "Stop it first", `${nameOf(is.chat)} works in the folder of ${name} now. Stop that chat, then discard.`, "Nothing was discarded.");
    const has = lossOf(s.holds, name, is.loose);
    return {
      ...one, title: `Discard the folder of ${name}?`,
      // What exists nowhere else comes first, by name, and who works there (attack 30).
      lines: [
        ...(n && is.t?.plant !== "loose" ? [looseSays({ loose: is.loose }, "goes for good")] : []),
        `This removes the folder of ${name} in ${is.repo}. Nothing is merged.`, is.commits ? `${name} keeps its ${many(is.commits, "commit")}, so the branch stays.` : `${name} has no commit of its own.`, ...(is.chat && keptSays(s, is.chat.id) ? [keptSays(s, is.chat.id)] : []), ...unreadSays(has), ...(isNothing(has) ? ["Nothing in it is lost."] : [])],
      lists: lossLists(has, n > 3 ? [] : ["loose"]), also: undefined,
    };
  }
  if ([25, 27, 36, 37, 38, 41, 42].includes(one.row) && chat) {
    const mine = nameOf(chat), all = under(s, chat.id).map((id) => s.chats[id]), work = all.filter((each) => ["working", "needs", "stuck"].includes(each.state));
    const from = chat.from === undefined ? undefined : s.chats[chat.from], place = worksOn(chat);
    const goes = (label: string, some: Chat[]): Listed[] => [{ label, rows: some.map(row) }];
    if (one.row === 25) {
      const others = workspacesOf(s).filter((each) => each !== chat.ws), form = swap(one, "Make the basket survive a reload", mine), who: (typeof form.fields)[number] = { label: "Persona", kind: "select", sample: "reviewer", help: "", required: true, choices: PERSONAS.map((each) => ({ label: each })) };
      return { ...form, title: "Ask a persona", fields: [who, ...form.fields], startsOn: "Persona", turn: (values) => ({
        // "Another workspace" asks which one: its list stands right under the choice.
        fields: [who, ...swap(form.fields, "reviewer", values.Persona).flatMap((each) => (each.label === "Where it works" && values[each.label] === "Another workspace" ? [each, { label: "Workspace", kind: "select" as const, sample: others[0], help: "", required: true, choices: others.map((label) => ({ label })) }] : [each]))],
        answers: swap(form.answers, "reviewer", values.Persona),
      }) };
    }
    if (one.row === 42) return swap(one, "Make the basket survive a reload", mine);
    if (one.row === 41) return swap(one, "Rename the column", mine);
    if (one.row === 27) return { ...one, title: `Brief of ${mine}`, lines: [`Sent by ${from ? nameOf(from) : "you"}, to ${chat.who}. It works in ${chat.ws}${place ? `, on ${place[1]} in ${place[0]}` : ""}.`, from ? "The brief, as the chat wrote it. purlis did not write it." : "The brief, as you wrote it."], fields: one.fields.map((each) => ({ ...each, sample: `${mine}. Say what you changed, and what is still open.` })) };
    if (one.row === 36) return { ...one, title: `Stop task '${mine}'?`, lines: [`It is ${SAYS[chat.state] ?? chat.state}.`, ...(work.length ? [`${many(work.length, "task it asked for is", "tasks it asked for are")} still at work: ${list(work.map(nameOf))}.`] : [])], fields: work.length ? swap(one.fields, "Audit every call site of the old formatter", mine) : [] };
    if (one.row === 37) return { ...one, title: `Stop ${mine}${all.length ? " and everything below it" : ""}?`, lines: [all.length ? `${mine} and the ${many(all.length, "chat")} below it stop, deepest first. A chat that another chat started gets one short turn first, to write what it did. Nothing outside them is touched.` : `${mine} stops. The chat stays.`], lists: goes(`What stops, ${many(all.length + 1, "chat")}`, [chat, ...all]), answers: last(one, `Stop ${many(all.length + 1, "chat")}`) };
    return work.length === 0 ? nothing(one, "No task is at work", `Nothing below ${mine} is working, so there is nothing to stop.`) : { ...one, title: `Stop the ${many(work.length, "task")} of ${mine}?`, lines: [`${work.length === 1 ? "The task" : `The ${work.length} tasks`} at work below ${mine} stop${work.length === 1 ? "s" : ""}, deepest first. Each gets one short turn to say what it did, where it can be given one. ${mine} keeps running.`], lists: goes(`Under ${mine}`, work), answers: last(one, `Stop ${many(work.length, "task")}`) };
  }
  if ([32, 50, 51].includes(one.row) && of.name) {
    const next = swap(swap(one, "src/checkout.ts", of.name), "checkout.ts", of.name), busy = people().find((each) => branchOf(each)?.name === "basket-survives-a-reload");
    if (one.row === 32) return { ...next, lists: [{ label: "Chats", rows: people().filter((each) => each.ws === ws).map((each) => ({ text: nameOf(each) })) }] };
    if (one.row === 50 && !busy) return { ...next, title: `Rename ${of.name}?`, lines: ["No chat is working on it now."], also: undefined };
    return busy ? swap(next, "Make the basket survive a reload", nameOf(busy)) : { ...next, also: undefined };
  }
  if (one.row === 55 && of.name) { const files = changedIn(of.name, s.discarded).map((each) => each.file); return { ...one, lines: [`${files.length === 1 ? "This file goes" : `These ${files.length} files go`} back as ${files.length === 1 ? "it was" : "they were"} before the turn. Nothing is committed.`, ...one.lines.slice(1)], lists: [{ label: "Files turn 4 changed", rows: files.map((text) => ({ text })) }] }; }
  if (one.row === 69 && of.name) return swap(one, "storefront", of.name);
  if (one.row === 64) {
    const name = of.name ?? ws, there = people().filter((each) => each.ws === name && each.state !== "ended");
    return { ...swap(one, "checkout-flow", name), lines: there.length ? [`${there.length === 1 ? "This chat" : `These ${there.length} chats`} will start a fresh conversation after the rename: ${list(there.map(nameOf))}. Claude Code keeps its conversation under the folder it ran in, and purlis does not move that folder.`] : [] };
  }
  const open = people().filter((each) => each.ws === (of.name ?? ws) && each.edited);
  // The project the person made or opened themselves has only what is in it.
  if (one.row === 76 && s.first) return { ...one, title: `Save ${project}?`, lines: [`Its settings and what its chats wrote down are ${saveSays(standOf(s))}.`], lists: [], answers: last(one, standOf(s).at ? "Save and push" : "Save") };
  if (one.row === 67 && (s.first || s.made[s.project]?.includes(of.name ?? ws))) {
    const name = of.name ?? ws;
    const risk = open.flatMap((each) => {
      const at = branchOf(each)?.name;
      if (at === undefined || isFolder(s)) return [{ text: `The files ${nameOf(each)} changed` }];
      const is = branchIn(at), has = lossOf(s.holds, at, is.loose), where = `${is.repo}, ${at}`;
      return [...lossLists(has, [], false).map((list) => ({ text: `${where}: ${list.label[0].toLowerCase()}${list.label.slice(1)}` })), ...(is.commits && !is.pushed ? [{ text: `${where}: ${many(is.commits, "commit")} not pushed` }] : []), ...(unreadSays(has).length ? [{ text: `${where}: could not be read whole` }] : [])];
    });
    if (open.length === 0 && s.holds === "unread") risk.push({ text: `${name}: could not be read whole` });
    if (risk.length === 0) return { ...one, title: `Delete workspace ${name}?`, answers: last(one, "Delete workspace"), lists: [], lines: [...one.lines, "purlis read all of it and found nothing that is not committed or not pushed."], refusal: undefined, secondStep: undefined };
    const lists = [{ label: "What is nowhere else, as far as purlis could read", rows: risk }];
    return { ...one, title: `Delete ${name} and the work in it?`, lists, refusal: undefined, secondStep: undefined, answers: last(one, "Delete it and this work") };
  }
  if (one.row === 66) {
    const reads = s.holds === "unread" ? "unknown" : READS[s.project] ?? "private", to = `forge.example.com/${project}/${project}`;
    const who = { public: "Everyone. That repo is public: anyone can read what is pushed to it", private: "Only people with access to that repo. It is private", internal: "Everyone in your organization. That repo is internal", unknown: "purlis could not read who can. Take it as public" }[reads];
    return { ...one, facts: one.facts?.map(([what, says]): [string, string] => [what, what === "Where to" ? to : what === "Who can read it" ? who! : says]) };
  }
  if (one.row === 2 && s.first) { const mine = people(), work = mine.filter((each) => each.state === "working").length; return { ...one, lines: [work ? `${many(work, "chat is", "chats are")} working. What ${work === 1 ? "it does" : "they do"} now is cut off.` : "No chat is working.", "You can reopen them at the next start."], title: `Quit purlis and end ${many(mine.length, "chat")}?`, lists: mine.length ? [{ label: "What ends", rows: mine.map(row) }] : [] }; }
  if ([2, 3, 4].includes(one.row)) {
    const { now, on } = endsOf(s), only = onlyHere(s), n = now.length, rows = (ids: string[]) => ids.map((id) => { const each = s.chats[id]; return { text: nameOf(each), says: each.project === s.project ? each.ws : PROJECTS[each.project] }; });
    return {
      ...one, title: `${one.row === 2 ? "Quit purlis" : "Restart now"}${n ? ` and end ${many(n, "chat")}` : ""}?`,
      lines: [n ? "A turn that is cut off is lost. You can reopen these chats at the next start." : "No chat works on this Mac.", ...(one.row === 4 ? ["purlis starts again with the full desktop integration."] : [])],
      lists: [...(n ? [{ label: `Ends now, ${many(n, "chat")}`, rows: rows(now) }] : []), ...(on.length ? [{ label: `Goes on without this Mac, ${many(on.length, "chat")} on runner-1`, rows: rows(on) }] : []), ...(only.length ? [{ label: "Stays only on this Mac", rows: only }] : [])],
    };
  }
  return one;
}
left.in = notInMain;
hearTurns();
