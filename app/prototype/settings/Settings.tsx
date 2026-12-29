// PROTOTYPE (#10906), throwaway: never merged. Settings over the window: the list of pages, the
// search, and a page. Under it the title bar and the rail go on as they are.
import { useEffect, useRef, useState } from "react";
import { PanelLeft, Search, X } from "lucide-react";
import { Button, IconButton, ToggleButton } from "../../src/ui/button/Button";
import { Segment, SegmentedControl } from "../../src/ui/choice/Radio";
import { TextField } from "../../src/ui/field/Field";
import { List, ListRow, ListRowSection } from "../../src/ui/list/List";
import { RowLabel, RowTrail } from "../../src/ui/list/Row";
import { Shape } from "../calm/Shape";
import { More } from "../whole/ui";
import { BlockIn } from "./blocks";
import { LEVEL_SAYS, LISTED, pageOf, PAGES, SETTINGS, type Level, type Listed } from "./data";
import { Help, SettingRow, useAim, useDrawn } from "./parts";
import { found, goTo, isSet, put, useSettings } from "./state";

export function Settings() {
  const s = useSettings();
  const { v, choices } = useDrawn();
  const root = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const [list, setList] = useState(false);
  const finding = s.words.trim() !== "" || s.setHere;
  useAim(s.page);
  // The keyboard starts on Settings, and Esc leaves it once nothing on it takes Esc for itself.
  useEffect(() => {
    if (s.aimed === null) root.current?.querySelector<HTMLElement>(".sf-page h1")?.focus({ preventScroll: true });
    const down = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        if (matchMedia("(max-width: 960px)").matches) setList(true);
        // At once, so nothing typed is lost; again next frame, when a folded list has opened.
        search.current?.focus();
        requestAnimationFrame(() => search.current?.focus());
      }
    };
    addEventListener("keydown", down);
    return () => removeEventListener("keydown", down);
  }, []);
  useEffect(() => { root.current?.querySelector(".sf-scroll")?.scrollTo(0, 0); }, [s.page, finding]);
  const pick = (id: string) => { goTo(id); setList(false); };
  return (
    <div
      className="sf-settings" ref={root} role="region" aria-label="Settings" data-v={v} data-list={list || undefined}
      data-selects={choices.selects} data-cells={choices.cells} data-pages={choices.list}
      onKeyDown={(event) => {
        // A menu of a control is drawn elsewhere, and its Esc is its own.
        if (event.key !== "Escape" || event.defaultPrevented || !root.current?.contains(event.target as Node)) return;
        if (list) setList(false);
        else if (finding) put({ words: "", setHere: false });
        else put({ open: false });
      }}
    >
      <nav className="sf-side" aria-label="Pages of Settings">
        <header><span className="calm-title">Settings</span></header>
        <div className="sf-find">
          <TextField
            type="search" aria-label="Search Settings" placeholder="Search" icon={<Search aria-hidden="true" />} value={s.words} inputRef={search}
            onChange={(words) => put({ words })}
            onKeyDown={(event: React.KeyboardEvent) => {
              if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); put(s.words !== "" ? { words: "" } : list ? {} : { open: false }); if (s.words === "") setList(false); }
              if (event.key === "Enter") { event.preventDefault(); root.current?.querySelector<HTMLElement>(".sf-page .sf-control :is(button, input)")?.focus(); }
            }}
          />
        </div>
        <Pages onPick={pick} />
        <footer>
          <ToggleButton size="sm" variant="ghost" isSelected={s.setHere} onChange={(setHere: boolean) => put({ setHere })}>Only what is set here</ToggleButton>
        </footer>
      </nav>
      {list && <div className="sf-behind" onClick={() => setList(false)} />}
      <main className="sf-page">
        <div className="sf-scroll">
          <div className="sf-in">
            <Head finding={finding} onList={() => { setList(!list); requestAnimationFrame(() => search.current?.focus()); }} />
            {finding ? <Results /> : <PageIn />}
          </div>
        </div>
      </main>
      <div role="status" className="sf-heard">{s.said}</div>
    </div>
  );
}

function Head({ finding, onList }: { finding: boolean; onList: () => void }) {
  const s = useSettings();
  const page = pageOf(s.page);
  const listed = LISTED.find((one) => one.id === s.page)!;
  const n = found(s).length;
  return (
    <header className="sf-head">
      <span className="sf-list-button"><IconButton variant="ghost" aria-label="Pages of Settings" icon={<PanelLeft aria-hidden="true" />} onPress={onList} /></span>
      <div>
        <h1 className="calm-title" tabIndex={-1}>{finding ? (n === 1 ? "1 setting" : `${n} settings`) : listed.label}</h1>
        <p>{finding ? (s.setHere ? "Set here, and not left to its default" : `With “${s.words.trim()}” in its words`) : `${LEVEL_SAYS[listed.level].whose}. ${listed.level === "project" ? "For everyone who opens it" : listed.level === "you" ? "On this machine, in every project" : "For its chats alone"}.`}</p>
      </div>
      {!finding && page && <More label={`More for ${page.label}`} groups={[{ rows: [
        { id: "toml", says: "Edit as TOML", act: () => put({ said: "Editing as TOML is not drawn here" }) },
        { id: "vault", says: "Open vault…", act: () => put({ said: "The vault is not drawn here" }) },
      ] }]} />}
      <IconButton variant="ghost" aria-label="Close Settings" icon={<X aria-hidden="true" />} onPress={() => put({ open: false })} />
    </header>
  );
}

function PageIn() {
  const s = useSettings();
  const page = pageOf(s.page);
  if (page === undefined)
    return <div className="sf-empty"><p>This page is not drawn in the prototype.</p><div>{PAGES.map((one) => <Button key={one.id} onPress={() => goTo(one.id)}>{one.label}</Button>)}</div></div>;
  return (
    <>
      {page.sections.map((one) => (
        <section key={one.title} className="sf-group" aria-label={one.title}>
          <div className="sf-group-head"><h2 className="calm-heading">{one.title}</h2><Help says={one.says} about={one.title} /></div>
          <div className="sf-rows">{one.blocks.map((block, at) => <BlockIn key={at} block={block} />)}</div>
        </section>
      ))}
    </>
  );
}

/** What was found: the settings themselves, to change here, under the page each is on. */
function Results() {
  const s = useSettings();
  const ids = found(s);
  const words = s.words.trim();
  if (ids.length === 0)
    return (
      <div className="sf-empty">
        <p>{words ? `No setting on the three pages drawn here has “${words}” in its words.` : "Nothing is set here."}</p>
        <Button onPress={() => put({ words: "", setHere: false })}>Clear</Button>
      </div>
    );
  return (
    <>
      {PAGES.map((page) => {
        const here = page.sections.flatMap((one) => one.blocks).flatMap((one) => (one.kind === "setting" && ids.includes(one.id) ? [one.id] : []));
        return here.length === 0 ? null : (
          <section key={page.id} className="sf-group" aria-label={page.label}>
            <div className="sf-group-head sf-on-page"><h2 className="calm-heading">{page.label}</h2><Button size="sm" variant="ghost" onPress={() => goTo(page.id, here[0])}>Go to page</Button></div>
            <div className="sf-rows">{here.map((id) => <SettingRow key={id} id={id} />)}</div>
          </section>
        );
      })}
    </>
  );
}

// ---- The list of pages ------------------------------------------------------------------------------
function Pages({ onPick }: { onPick: (id: string) => void }) {
  const s = useSettings();
  const { choices } = useDrawn();
  const at = LISTED.find((one) => one.id === s.page)!;
  const [level, setLevel] = useState<Level>(at.level);
  useEffect(() => setLevel(at.level), [s.page]);
  useEffect(() => {
    // Once the list has drawn its rows.
    const later = setTimeout(() => document.querySelector(".sf-pages [aria-current=true]")?.scrollIntoView({ block: "nearest" }), 50);
    return () => clearTimeout(later);
  }, [s.page, choices.list]);
  const words = s.words.trim().toLowerCase();
  const all = choices.list === "all" || words !== "";
  const fits = (one: Listed) => [one.label, ...one.also].join(" ").toLowerCase().includes(words);
  // A sub-page shows under its own page alone, or when it is looked for.
  const near = (one: Listed) => !one.sub || words !== "" || s.page === one.id || s.page.startsWith(`${one.id.split(".").slice(0, 2).join(".")}.`) || one.id.startsWith(`${s.page}.`);
  const row = (one: Listed) => {
    const waits = one.id === "project.sandbox" && s.expects === "waits";
    const n = SETTINGS.filter((each) => s.setHere && isSet(s, each.id) && pageOf(one.id)?.sections.some((x) => x.blocks.some((b) => b.kind === "setting" && b.id === each.id))).length;
    return (
      <ListRow key={one.id} id={one.id} textValue={`${one.label}${waits ? ", needs you" : ""}`} current={s.page === one.id && words === "" ? "true" : undefined} onAction={() => onPick(one.id)} data-sub={one.sub || undefined} data-undrawn={pageOf(one.id) === undefined || undefined}>
        <RowLabel>{one.label}</RowLabel>
        {(waits || n > 0) && <RowTrail>{waits ? <Shape state="needs" alone /> : n}</RowTrail>}
      </ListRow>
    );
  };
  const levels = (["you", "project", "workspace"] as const).filter((one) => all || one === level);
  const shown = levels.map((one) => [one, LISTED.filter((each) => each.level === one && near(each) && (words === "" || fits(each)))] as const).filter(([, rows]) => rows.length > 0);
  return (
    <>
      {!all && (
        <div className="sf-levels">
          <SegmentedControl aria-label="Whose settings" value={level} onChange={(to: string) => setLevel(to as Level)}>
            {(["you", "project", "workspace"] as const).map((one) => <Segment key={one} value={one}>{LEVEL_SAYS[one].name}</Segment>)}
          </SegmentedControl>
        </div>
      )}
      <div className="sf-pages">
        {shown.length === 0 ? <p className="sf-no-page">No page has that name.</p> : (
          <List aria-label="Pages">
            {all ? shown.map(([one, rows]) => <ListRowSection key={one} id={`level-${one}`} title={LEVEL_SAYS[one].whose}>{rows.map(row)}</ListRowSection>) : shown[0][1].map(row)}
          </List>
        )}
      </div>
    </>
  );
}
