// PROTOTYPE (#10909), throwaway: never merged. The Theme page. The one page with a choice by picture, so its
// pictures lie across with no ground of their own; everything under them is rows like any other page's.
// A press draws the theme in the whole window at once, with Undo beside it. Nothing is drawn by
// pointing at it, as nothing opens by hover (#10903).
import { useMemo, type CSSProperties } from "react";
import { cssVariables } from "../../../src/theme/theme";
import { Button } from "../../../src/ui/button/Button";
import { OptionCard, OptionCards } from "../../../src/ui/choice/Radio";
import { Select } from "../../../src/ui/select/Select";
import { isLight, themeOf, type Look } from "../../calm/themes";
import { LEVEL_SAYS, type Level } from "../data";
import { put, save, useSettings, type Picked, type S } from "../state";
import type { Page2 } from "./pages";
import { Changed, Row } from "./rows";

type Kind = { id: string; name: string; from: string; looks: readonly [appearance: string, says: string, look: Look][] };
export const THEMES: readonly Kind[] = [
  { id: "purlis", name: "Purlis", from: "Built in", looks: [["dark", "Dark", "dark"], ["light", "Light", "light"], ["dark-high-contrast", "Dark, high contrast", "dark-high-contrast"], ["light-high-contrast", "Light, high contrast", "light-high-contrast"]] },
  { id: "classic", name: "Purlis Classic", from: "Built in", looks: [["dark", "Dark", "classic"], ["light", "Light", "classic-light"]] },
  { id: "ledger", name: "Ledger", from: "Yours, on this machine", looks: [["dark", "Dark", "custom"]] },
];
const DEFAULT: Picked = { id: "purlis", appearance: "system" };
const themeNamed = (id: string) => THEMES.find((one) => one.id === id)!;
/** The nearest level that has chosen decides. */
export const inForce = (s: S): { picked: Picked; from: Level | null } => {
  const from = (["workspace", "project", "you"] as const).find((one) => s.themes[one] !== null) ?? null;
  return { picked: from ? s.themes[from]! : DEFAULT, from };
};
const system = () => (matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");
export const lookOfPicked = ({ id, appearance }: Picked): Look => {
  const { looks } = themeNamed(id);
  const want = appearance === "system" ? system() : appearance;
  // A theme without it draws the nearest it has, and the choice is kept for the next one.
  return (looks.find(([one]) => one === want) ?? looks.find(([one]) => one === want.split("-")[0]) ?? looks[0])[2];
};
export const lookIn = (s: S): Look => lookOfPicked(inForce(s).picked);
/** What the bench's own menu asks for, as a choice of yours. */
export const pickedOf = (look: Look): Picked => {
  const one = THEMES.find((each) => each.looks.some(([, , to]) => to === look))!;
  return { id: one.id, appearance: one.looks.find(([, , to]) => to === look)![0] };
};
const lookNamed = (picked: Picked) => themeNamed(picked.id).looks.find(([, , look]) => look === lookOfPicked(picked))!;
const says = (picked: Picked) => `${themeNamed(picked.id).name}, ${picked.appearance === "system" ? "as your system" : lookNamed(picked)[1].toLowerCase()}`;

/** The window, small, by the same rules as the window: only the theme's own values go in. */
function Picture({ look }: { look: Look }) {
  const style = useMemo(() => {
    const theme = themeOf(look);
    return { ...cssVariables(theme), colorScheme: theme.appearance } as CSSProperties;
  }, [look]);
  return (
    <span className="r2-mini" style={style} data-calm={isLight(look) ? "light" : "dark"} data-own={look === "custom" || undefined}>
      <span className="r2-mini-list"><i data-on="" /><i /><i data-needs="" /><i /></span>
      <span className="r2-mini-pane"><b>Aa</b><i data-is="accent" /><i data-is="new" /><i data-is="gone" /><i /><em /></span>
    </span>
  );
}

const choose = (level: Level, to: Picked | null, was: Picked | null, words: string) =>
  void save({ id: `theme:${level}`, now: (s) => ({ themes: { ...s.themes, [level]: to } }), was: (s) => ({ themes: { ...s.themes, [level]: was } }), says: words });
function Gallery({ level }: { level: Level }) {
  const s = useSettings();
  const mine = s.themes[level];
  const drawn = inForce(s).picked;
  const pick = (id: string) => {
    choose(level, { id, appearance: drawn.appearance }, mine, `${themeNamed(id).name} is drawn`);
  };
  return (
    <OptionCards className="r2-themes" aria-label="Themes" value={mine?.id ?? null} onChange={pick}>
      {THEMES.map((one) => (
        <OptionCard key={one.id} value={one.id} title={one.name} detail={mine === null && drawn.id === one.id ? "Drawn now" : one.from} icon={<Picture look={lookOfPicked({ id: one.id, appearance: drawn.appearance })} />} />
      ))}
    </OptionCards>
  );
}
function Now({ level }: { level: Level }) {
  const s = useSettings();
  const mine = s.themes[level];
  const { picked, from } = inForce(s);
  const over = from !== null && from !== level && mine !== null;
  const help = over ? `${LEVEL_SAYS[from].whose} has chosen its own, which goes before this one.`
    : mine !== null ? "Kept on this machine, never in a project's file."
    : from === null ? "Nothing is chosen, so purlis's own is drawn."
    : `Nothing is chosen here, so ${from === "you" ? "yours" : `the one of ${LEVEL_SAYS[from].whose}`} is drawn.`;
  return (
    <Row
      id={`theme:${level}`} name="Drawn now" help={help}
      whose={mine !== null && <Changed of={`theme:${level}`} label="Theme" back={level === "you" ? "Purlis" : "yours"} act={() => choose(level, null, mine, "Back to what is beneath")} />}
    >
      <span className="sf-said">{says(picked)}</span>
    </Row>
  );
}
function Appearance({ level }: { level: Level }) {
  const s = useSettings();
  const mine = s.themes[level];
  const picked = mine ?? inForce(s).picked;
  const { looks, name } = themeNamed(picked.id);
  const id = `sf-theme-appearance:${level}`;
  return (
    <Row id={`theme-appearance:${level}`} name="Dark or light" labels={`${id}-control`} help={looks.length === 1 ? `${name} is only drawn dark.` : "It can follow your system, by day and by night."}>
      <Select
        id={`${id}-control`} aria-labelledby={id} className="sf-select" value={looks.length > 1 && picked.appearance === "system" ? "system" : lookNamed(picked)[0]}
        options={[...(looks.length > 1 ? [{ value: "system", label: "As your system" }] : []), ...looks.map(([value, label]) => ({ value, label }))]}
        onValueChange={(appearance) => choose(level, { id: picked.id, appearance }, mine, `${name} is drawn`)}
      />
    </Row>
  );
}
const told = (what: string) => put({ said: `${what} is not drawn here` });
const Broken = () => (
  <Row id="theme-broken" name="Paper lantern" help="Its quiet words are 2.9 to 1 on their ground, and 4.5 is the least. Until that is mended it can't be chosen.">
    <Button onPress={() => told("A chat that mends the theme")}>Mend it in a chat…</Button>
  </Row>
);
const page = (level: Level): Page2 => ({
  id: `${level}.theme`, label: "Theme", level,
  sheets: () => [
    { title: "Themes", bare: true, open: true, rows: [{ id: `theme-gallery:${level}`, words: `Themes ${THEMES.map((one) => `${one.name} ${one.from}`).join(" ")}`, draw: () => <Gallery level={level} /> }] },
    { title: "What is drawn", bare: true, rows: [
      { id: `theme:${level}`, words: "Theme drawn now colours", set: (s) => s.themes[level] !== null, draw: () => <Now level={level} /> },
      { id: `theme-appearance:${level}`, words: "Dark or light appearance high contrast system", draw: () => <Appearance level={level} /> },
    ] },
    ...(level === "you" ? [{ title: "Themes of your own", says: "A theme made on Purlis Classic keeps the colours it names, and takes the new shapes.", rows: [
      { id: "theme-make", words: "Make a theme chat colour picture", draw: () => <Row id="theme-make" name="Make a theme" help="A chat makes it with you, from a colour, a picture or another theme."><Button onPress={() => told("A chat that makes a theme")}>Make a theme…</Button></Row> },
      { id: "theme-folder", words: "Themes folder", draw: () => <Row id="theme-folder" name="Its folder" help="What you change in a theme's file is drawn as you save it."><Button onPress={() => told("The folder")}>Open the folder</Button></Row> },
      { id: "theme-broken", words: "Paper lantern can't be chosen contrast", draw: () => <Broken /> },
    ] }] : []),
  ],
});
export const THEME_PAGES: readonly Page2[] = (["you", "project", "workspace"] as const).map(page);
