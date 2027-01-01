// PROTOTYPE (#10906), throwaway: never merged. Settings, round two: B's sheet, 640 wide, with A's row in
// it. One rule for every page: a group is a sheet; a row is a name with its help under it, and one
// control in the column; what is not one control goes under the name; a sheet never holds a sheet.
import { get } from "../../whole/store";
import { standOf } from "../../one/stands";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { ChevronLeft, ListFilter, PanelLeft, Search, X } from "lucide-react";
import { Button, IconButton } from "../../../src/ui/button/Button";
import { Segment, SegmentedControl } from "../../../src/ui/choice/Radio";
import { TextField } from "../../../src/ui/field/Field";
import { List, ListRow, ListRowSection } from "../../../src/ui/list/List";
import { RowLabel, RowTrail } from "../../../src/ui/list/Row";
import { PageTabs } from "../../../src/ui/tabs/PageTabs";
import { Shape } from "../../calm/Shape";
import { More } from "../../whole/ui";
import { LEVEL_SAYS, LISTED, type Level, type Listed } from "../data";
import { Help, useAim, useDrawn } from "../parts";
import { goTo, now, put, useSettings, type S } from "../state";
import { Placed } from "../../one/placed";
import { find, otherOf, type Other } from "./find";
import { drawnOf, pageOfRow, SheetIn, type Place, type Sheet } from "./pages";
import { nameNew, needOf, poolOf, POOLS, poolSheets, tabsOf } from "./pools";
import { Row } from "./rows";
import { groupsOf, IN_SETTINGS, way } from "../../one/ways";
import { PROJECTS } from "../../world";

const media = (query: string) => {
  const seen = matchMedia(query);
  return () => useSyncExternalStore((heard) => (seen.addEventListener("change", heard), () => seen.removeEventListener("change", heard)), () => seen.matches);
};
/** No room beside a sheet of 640 for the pools: they come first, as a page. */
const useOneAtATime = media("(max-width: 1199px)");
/** The first page of a level that is drawn. */
const firstOf = (level: Level) => { const mine = LISTED.filter((one) => one.level === level); return (mine.find((one) => drawnOf(one.id)) ?? mine[0]).id; };
const lost = () => requestAnimationFrame(() => document.querySelector<HTMLElement>(".sf-page h1")?.focus({ preventScroll: true }));

export function Round() {
  const s = useSettings();
  const { choices } = useDrawn();
  const root = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const [list, setList] = useState(false);
  const finding = s.words.trim() !== "" || s.setHere;
  useAim(`${s.page}${s.pool}${s.tab}`);
  useEffect(() => {
    if (s.aimed === null) root.current?.querySelector<HTMLElement>(".sf-page h1")?.focus({ preventScroll: true });
    const down = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        if (matchMedia("(max-width: 960px)").matches) setList(true);
        search.current?.focus();
        requestAnimationFrame(() => search.current?.focus());
      }
    };
    addEventListener("keydown", down);
    return () => removeEventListener("keydown", down);
  }, []);
  useEffect(() => { root.current?.querySelector(".sf-scroll")?.scrollTo(0, 0); }, [s.page, s.pool, s.tab, s.inPool, finding]);
  const pick = (id: string) => { goTo(id); put({ inPool: false }); if (list) { setList(false); lost(); } };
  return (
    <div
      className="sf-settings" ref={root} role="region" aria-label="Settings" data-v="c" data-list={list || undefined}
      data-selects={choices.selects} data-lines={choices.lines} data-pages={choices.list}
      onKeyDown={(event) => {
        // A menu, a list or a dialog is drawn elsewhere, and its Esc is its own.
        if (event.key !== "Escape" || event.defaultPrevented || !root.current?.contains(event.target as Node)) return;
        if (list) { setList(false); lost(); }
        else if (finding) { put({ words: "", setHere: false }); lost(); }
        else put({ open: false });
      }}
    >
      <nav className="sf-side" aria-label="Pages of Settings">
        <header><span className="calm-title">Settings</span></header>
        <div className="sf-levels">
          <SegmentedControl aria-label="Whose settings" value={s.level} onChange={(to: string) => put({ level: to as Level, page: firstOf(to as Level), aimed: null, inPool: false })}>
            {(["you", "project", "workspace"] as const).map((one) => <Segment key={one} value={one}>{LEVEL_SAYS[one].name}</Segment>)}
          </SegmentedControl>
        </div>
        {/* One part: both narrow the same list. What the filter does is said in words that can be taken away. */}
        <div className="r2-search">
          <TextField
            type="search" aria-label="Search Settings" placeholder="Search" icon={<Search aria-hidden="true" />} value={s.words} inputRef={search}
            onChange={(words) => put({ words })}
            onKeyDown={(event: React.KeyboardEvent) => {
              if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); if (s.words !== "") put({ words: "" }); else if (list) { setList(false); lost(); } else if (s.setHere) put({ setHere: false }); else put({ open: false }); }
              if (event.key === "Enter") { event.preventDefault(); setList(false); requestAnimationFrame(() => root.current?.querySelector<HTMLElement>(".sf-page .sf-row :is(.sf-control :is(button, input), h3)")?.focus()); }
            }}
          />
          <IconButton size="sm" variant="ghost" className="r2-filter" aria-label={`Only what is changed for ${LEVEL_SAYS[s.level].whose}`} aria-pressed={s.setHere} icon={<ListFilter aria-hidden="true" />} onPress={() => put({ setHere: !s.setHere })} />
          {s.setHere && (
            <div className="r2-token">
              <span>Changed for {LEVEL_SAYS[s.level].whose}</span>
              <IconButton size="sm" variant="ghost" aria-label="Show every setting" icon={<X aria-hidden="true" />} onPress={() => { put({ setHere: false }); search.current?.focus(); }} />
            </div>
          )}
        </div>
        <Pages onPick={pick} />
      </nav>
      {list && <div className="sf-behind" onClick={() => setList(false)} />}
      <main className="sf-page">
        <div className="sf-scroll">
          <PageIn finding={finding} onList={() => { setList(!list); requestAnimationFrame(() => search.current?.focus()); }} />
        </div>
      </main>
      <div role="status" className="sf-heard">{s.said}</div>
    </div>
  );
}

// ---- The page -------------------------------------------------------------------------------------
const SCOPE: Record<Level, string> = { you: "On this machine, in every project", project: "For everyone who opens it", workspace: "For its chats alone" };
function PageIn({ finding, onList }: { finding: boolean; onList: () => void }) {
  const s = useSettings();
  const one = useOneAtATime();
  const listed = LISTED.find((each) => each.id === s.page)!;
  const page = drawnOf(s.page);
  const pools = s.page === "you.machine.pools" && !finding;
  const pool = pools && s.pool !== "" && (!one || s.inPool) ? poolOf(s.pool) : undefined;
  const says = `${LEVEL_SAYS[listed.level].whose}. ${s.page === "you.allowed" ? "Everything you allowed for longer than once" : SCOPE[listed.level]}.`;
  const head = (title: string, under: string, more: { back?: boolean; to?: () => void; menu?: boolean; pool?: boolean; children?: React.ReactNode } = {}) => (
    <header className="sf-head r2-head">
      <div className="r2-title">
        <span className="sf-list-button"><IconButton variant="ghost" aria-label="Pages of Settings" icon={<PanelLeft aria-hidden="true" />} onPress={onList} /></span>
        {more.back && <IconButton variant="ghost" aria-label="All pools" icon={<ChevronLeft aria-hidden="true" />} onPress={() => { put({ inPool: false }); setTimeout(() => [...document.querySelectorAll<HTMLElement>('.r2-pools [role="row"]')].find((row) => row.textContent?.startsWith(s.pool))?.focus(), 60); }} />}
        {more.to && <IconButton variant="ghost" aria-label="Back to the pools" icon={<ChevronLeft aria-hidden="true" />} onPress={more.to} />}
        <div><h1 className="calm-title" tabIndex={-1}>{title}</h1><p>{under}</p></div>
        {more.pool && <More label={`More for pool ${title}`} groups={groupsOf("pool", { name: title })} />}
        {more.menu && <More label={`More for ${title}`} groups={[{ rows: [
          { id: "toml", says: "Edit as TOML", act: () => way.page("file", ".purlis/settings.toml") },
          { id: "vault", says: "Open vault…", act: () => way.go(90) },
        ] }]} />}
        <IconButton variant="ghost" aria-label="Close Settings" icon={<X aria-hidden="true" />} onPress={() => put({ open: false })} />
      </div>
      {more.children}
    </header>
  );
  if (finding) return <Results head={head} />;
  if (pools && s.adding) return <div className="r2-in"><div className="r2-main">{head("Add a pool", "On this machine; its runner is a container of the image, run on your Docker.", { to: () => put({ adding: false }) })}<NewPool /></div></div>;
  if (pool !== undefined) {
    const tabs = tabsOf(s, pool);
    const tab = tabs.some((each) => each.id === s.tab) ? s.tab : "overview";
    return (
      <div className="r2-in" data-beside={!one || undefined}>
        {!one && <div className="r2-beside"><p className="calm-heading">Pools</p><PoolList /><AddPool /></div>}
        <div className="r2-main">
          {head(pool.name, pool.where, { back: one, pool: true })}
          <PageTabs label={`Pool ${pool.name}`} tabs={tabs} selected={tab} onSelect={(to) => put({ tab: to })}>{() => <Sheets sheets={poolSheets(s, pool.name, tab)} />}</PageTabs>
        </div>
      </div>
    );
  }
  return (
    <div className="r2-in">
      <div className="r2-main">
        {head(listed.label, says, { menu: page !== undefined && !pools })}
        {pools ? <div className="r2-first"><div className="sf-rows"><PoolList /></div><AddPool /></div> : page ? <Sheets sheets={page.sheets(s)} /> : <Undrawn id={s.page} />}
        {IN_SETTINGS[s.page] && <section className="sf-group" aria-label="What can be done here"><div className="sf-group-head"><h2 className="calm-heading">What can be done here</h2></div><div className="sf-rows">{IN_SETTINGS[s.page].map(([row, name, says]): [number, string, string] => (row === 16 && standOf(get()).at ? [row, standOf(get()).says, "Where it is"] : row === 16 ? [row, standOf(get()).says, says] : [row, name, says])).map(([row, name, says]) => <Row key={row} id={`way:${row}`} name={name}><Button aria-label={`${says} ${name}`} onPress={() => way.go(row, row === 16 ? { name: PROJECTS[0] } : undefined)}>{says}</Button></Row>)}</div></section>}
      </div>
    </div>
  );
}
const Sheets = ({ sheets }: { sheets: Sheet[] }) => <>{sheets.map((one) => (
  <section key={one.title} className="sf-group" aria-label={one.title}>
    <div className={one.bare ? "sf-heard" : "sf-group-head"}><h2 className="calm-heading">{one.title}</h2><Help says={one.says} more={one.more} about={one.title} /></div>
    <SheetIn sheet={one} />
  </section>
))}</>;
/** A page nobody has drawn yet: what is on it, by the app's own names, in the same rows. */
function Undrawn({ id }: { id: string }) {
  const other = otherOf(id);
  return (
    <section className="sf-group" aria-label="What is on this page">
      <div className="sf-group-head"><p className="sf-help">What this page holds, by name.</p></div>
      {other && other.rows.length > 0 ? <Names other={other} /> : <div className="sf-rows"><Row id={`other:${id}`} name={other?.label ?? "Nothing to list"} help={other?.help} /></div>}
    </section>
  );
}
const Names = ({ other }: { other: Other }) => <div className="sf-rows">{(other.rows.length ? other.rows : [{ label: other.label, help: other.help }]).map((one, at) => <Row key={at} id={`other:${other.id}:${at}`} name={one.label} help={one.help || undefined} />)}</div>;

/** What was found: the rows themselves, to change here, under the page each is on. */
function Results({ head }: { head: (title: string, under: string) => React.ReactNode }) {
  const s = useSettings();
  const { places, others, n } = find(s);
  const words = s.words.trim();
  // One sheet for each page, and for each tab of a pool.
  const by = new Map<string, (Place & { ids: string[] })[]>();
  for (const one of places) { const at = `${one.page.id}/${one.under?.says ?? ""}`; by.set(at, [...(by.get(at) ?? []), one]); }
  const to = (place: Place & { ids: string[] }) => {
    if (place.under) put({ pool: place.under.pool, tab: place.under.tab, inPool: true });
    goTo(place.page.id, place.ids[0]);
  };
  // In the order of the list beside it, whichever kind of page each is.
  const order = (id: string) => LISTED.findIndex((one) => one.id === id);
  const drawn = [
    ...[...by.entries()].map(([at, some]) => [order(some[0].page.id), (
          <section key={at} className="sf-group" aria-label={some[0].page.label}>
            <div className="sf-group-head sf-on-page">
              <h2 className="calm-heading">{some[0].page.label}</h2><p className="sf-help">{some[0].under?.says ?? LEVEL_SAYS[some[0].page.level].whose}</p>
              <Button size="sm" variant="ghost" aria-label={`Go to page: ${some[0].page.label}${some[0].under ? `, ${some[0].under.says}` : ""}`} onPress={() => to(some[0])}>Go to page</Button>
            </div>
            <SheetIn sheet={{ title: "", rows: some.flatMap((one) => one.sheet.rows) }} only={some.flatMap((one) => one.ids)} />
          </section>
        )] as const),
    ...others.map((one) => [order(one.id), (
          <section key={one.id} className="sf-group" aria-label={one.label}>
            <div className="sf-group-head sf-on-page"><h2 className="calm-heading">{one.label}</h2><p className="sf-help">{LEVEL_SAYS[one.level].whose}</p><Button size="sm" variant="ghost" aria-label={`Go to page: ${one.label}, ${LEVEL_SAYS[one.level].whose}`} onPress={() => goTo(one.id)}>Go to page</Button></div>
            <Names other={one} />
          </section>
        )] as const),
  ].sort((one, other) => one[0] - other[0]);
  return (
    <div className="r2-in">
      <div className="r2-main">
        {head(n === 1 ? "1 setting" : `${n} settings`, s.setHere ? `Changed for ${LEVEL_SAYS[s.level].whose}, and not left as it was${words ? `, with “${words}” in its words` : ""}` : `With “${words}” in its words, or on a page of that name`)}
        {n === 0 && <div className="sf-empty"><p>{words ? `No setting has “${words}” in its words${s.setHere ? ` and is changed for ${LEVEL_SAYS[s.level].whose}` : ""}.` : `Nothing is changed for ${LEVEL_SAYS[s.level].whose}. What you change there is listed here.`}</p><Button onPress={() => { put({ words: "", setHere: false }); lost(); }}>Show every setting</Button></div>}
        {drawn.map(([, one]) => one)}
      </div>
    </div>
  );
}

// ---- The pools ------------------------------------------------------------------------------------
function PoolList() {
  const s = useSettings();
  const one = useOneAtATime();
  return (
    <List aria-label="Your pools" className="r2-pools">
      {POOLS.filter((pool) => !s.removed.includes(pool.name) || (!one && s.pool === pool.name)).map((pool) => {
        const need = needOf(s, pool);
        return (
          <ListRow key={pool.name} id={pool.name} data-two="" textValue={`${pool.name}, ${need.says}`} current={!one && s.pool === pool.name ? "true" : undefined} onAction={() => { put({ pool: pool.name, tab: "overview", inPool: true }); if (one) lost(); }}>
            <RowLabel><span className="r2-two"><span>{pool.name}</span><small data-needs={need.needs || undefined}>{need.says}</small></span></RowLabel>
            {one && <RowTrail>{pool.where}</RowTrail>}
          </ListRow>
        );
      })}
    </List>
  );
}
const AddPool = () => <div className="r2-add"><Button size="sm" onPress={() => put({ adding: true })}>Add a pool</Button></div>;
const wrongName = ({ Name }: Record<string, string>) => (Name !== "" && !/^[a-z0-9][a-z0-9-]*$/.test(Name) ? "Use lower-case letters, digits and dashes." : POOLS.some((one) => one.name === Name && !now().removed.includes(Name)) ? `A pool ${Name} stands already.` : undefined);
/** Where the pool will stand; added, its profiles are signed in on its own tab. */
const NewPool = () => (
  <section className="sf-group" aria-label="Add a pool"><div className="sf-rows"><div className="sf-row pl-pool"><Placed row={98} fresh sample={{ Name: "harbour" }} said="Added" wrongly={wrongName} done={({ Name }) => put((was) => ({ adding: false, removed: was.removed.filter((one) => one !== nameNew(Name)), pool: Name, tab: "profiles", inPool: true, said: "The pool stands. Sign your profiles in on it" }))} /></div></div></section>
);

// ---- The list of pages ----------------------------------------------------------------------------
const waitsOn = (s: S, id: string) => id === "project.sandbox" && (s.expects === "waits" || s.devops === "waits");
function Pages({ onPick }: { onPick: (id: string) => void }) {
  const s = useSettings();
  const { choices } = useDrawn();
  const { level } = s;
  useEffect(() => {
    const later = setTimeout(() => document.querySelector(".sf-pages [aria-current=true]")?.scrollIntoView({ block: "nearest" }), 50);
    return () => clearTimeout(later);
  }, [s.page, choices.list]);
  const words = s.words.trim().toLowerCase();
  const finding = words !== "" || s.setHere;
  const all = choices.list === "all" || finding;
  const found = finding ? find(s) : null;
  const hits = new Map<string, number>();
  for (const one of found?.places ?? []) hits.set(one.page.id, (hits.get(one.page.id) ?? 0) + one.ids.length);
  for (const one of found?.others ?? []) hits.set(one.id, Math.max(1, one.rows.length));
  const refused = new Set(Object.keys(s.refused).map(pageOfRow));
  const over = useRef(false), [stays, setStays] = useState<string[]>([]), group = s.page.split(".").slice(0, 2).join("."), last = useRef(group);
  if (last.current !== group) { const before = last.current; last.current = group; if (over.current && !stays.includes(before)) setStays([...stays, before]); }
  // A sub-page shows under its own page alone, or when it is looked for, or has something to say.
  const near = (one: Listed) => finding ? hits.has(one.id) : !one.sub || refused.has(one.id) || s.page === one.id || s.page.startsWith(`${one.id.split(".").slice(0, 2).join(".")}.`) || one.id.startsWith(`${s.page}.`) || stays.includes(one.id.split(".").slice(0, 2).join("."));
  const row = (one: Listed) => {
    const waits = waitsOn(s, one.id);
    const wrong = refused.has(one.id);
    return (
      <ListRow key={one.id} id={one.id} textValue={`${one.label}${wrong ? ", a value was not saved" : ""}${waits ? ", needs you" : ""}`} current={s.page === one.id && !finding ? "true" : undefined} onAction={() => onPick(one.id)} data-sub={(one.sub && !finding) || undefined}>
        <RowLabel>{one.label}</RowLabel>
        {(waits || wrong || hits.has(one.id)) && <RowTrail>{wrong ? <span className="r2-strong">Not saved</span> : finding ? hits.get(one.id) : null}{waits && <Shape state="needs" alone />}</RowTrail>}
      </ListRow>
    );
  };
  // Words are looked for everywhere, beginning with whose settings are shown.
  const levels = [level, ...(["you", "project", "workspace"] as const).filter((one) => all && !s.setHere && one !== level)];
  const shown = levels.map((one) => [one, LISTED.filter((each) => each.level === one && near(each))] as const).filter(([, rows]) => rows.length > 0);
  return (
    <>
      <div className="sf-pages" onPointerEnter={() => { over.current = true; }} onPointerLeave={() => { over.current = false; setStays((was) => (was.length ? [] : was)); }}>
        {shown.length === 0 ? <p className="sf-no-page">{s.setHere && words === "" ? `Nothing is changed for ${LEVEL_SAYS[level].whose}.` : "No page holds that."}</p> : (
          <List aria-label="Pages">
            {all && !s.setHere ? shown.map(([one, rows]) => <ListRowSection key={one} id={`level-${one}`} title={LEVEL_SAYS[one].whose}>{rows.map(row)}</ListRowSection>) : shown[0][1].map(row)}
          </List>
        )}
      </div>
    </>
  );
}
