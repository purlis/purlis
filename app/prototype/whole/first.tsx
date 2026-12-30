// PROTOTYPE (#10909), throwaway: never merged. The way in, as one part: a title, one line, what is chosen or typed, and a foot with
// the way back and one main answer. It stands where the main area will stand, so the first chat opens in the same place.
// "Only on this Mac" is said once in full, when the project is made. After that it stands in the title bar, where "Saved" and
// "Not saved" stand: it is the same question, where is my work kept, and has one place.
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ChevronRight, CloudDownload, FolderOpen, FolderPlus } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { TextField } from "../../src/ui/field/Field";
import { Working } from "../calm/Working";
import { get, say, set, startChat, toTerminal } from "./store";
import { useAll } from "./ui";

export type Way = "launch" | "welcome" | "create" | "clone" | "signin" | "trust" | "empty";
export const wayTo = (way: Way | null) => set({ way });

function Step({ title, says, children, back, main }: { title: string; says?: string; children?: ReactNode; back?: [string, () => void]; main?: ReactNode }) {
  const head = useRef<HTMLHeadingElement>(null);
  // A step with a field has the keyboard in it; any other on its title, never on an answer that lets something run.
  useLayoutEffect(() => { const box = head.current!.closest(".wi-step")!; (box.querySelector<HTMLElement>("input") ?? head.current!).focus(); }, [title]);
  return (
    <section className="wi-step">
      <h1 ref={head} tabIndex={-1}>{title}</h1>
      {says && <p>{says}</p>}
      {children}
      {(back || main) && <footer>{back && <Button variant="ghost" onPress={back[1]}>{back[0]}</Button>}{main}</footer>}
    </section>
  );
}
const Go = ({ icon, name, says, act }: { icon: ReactNode; name: string; says: string; act: () => void }) => (
  <button type="button" className="wi-go" onClick={act}>{icon}<span><b>{name}</b><small>{says}</small></span><ChevronRight aria-hidden="true" /></button>
);

function Launch() {
  const [slow, setSlow] = useState(false);
  useEffect(() => { const a = setTimeout(() => setSlow(true), 300), b = setTimeout(() => wayTo("welcome"), 2400); return () => { clearTimeout(a); clearTimeout(b); }; }, []);
  // The window is there at once; words come only when it takes long.
  return <div className="wi-launch" role="status">{slow && <><Working alone />Opening your projects…</>}</div>;
}
function Create() {
  const [name, setName] = useState("");
  const [error, refuse] = useState<string>();
  const make = () => {
    const to = name.trim();
    if (!to) return refuse("Give it a name.");
    if (to === "harbour") return refuse("There is a folder ~/Projects/harbour already. Open it, or choose another name.");
    set({ local: true, way: "empty" });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); make(); }}>
      <Step title="New project" back={["Back", () => wayTo("welcome")]} main={<Button type="submit" variant="primary">Make it</Button>}>
        <TextField label="Name" value={name} error={error} help={`Its folder: ~/Projects/${name.trim() || "…"}`} spellCheck={false} onChange={(to) => { setName(to); refuse(undefined); }} />
        <p className="wi-quiet">It is only on this Mac until you publish it.</p>
      </Step>
    </form>
  );
}
function Clone() {
  const [from, setFrom] = useState("");
  const [error, refuse] = useState<string>();
  const [works, setWorks] = useState(false);
  const get = () => {
    if (!/^(https:\/\/|git@)?[\w.-]+[/:][\w./-]+$/.test(from.trim())) return refuse("This is no address of a repo. It looks like example.com/team/project.");
    setWorks(true);
    setTimeout(() => wayTo("trust"), 1600);
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); get(); }}>
      <Step title="Clone a project" back={["Back", () => wayTo("welcome")]} main={<Button type="submit" variant="primary" pending={works} pendingSays="Cloning">Clone</Button>}>
        <TextField label="Address" value={from} error={error} placeholder="example.com/team/project" spellCheck={false} onChange={(to) => { setFrom(to); refuse(undefined); }} />
        <p className="wi-quiet">A private project needs a sign-in. <button type="button" className="n-link" onClick={() => wayTo("signin")}>Sign in</button></p>
      </Step>
    </form>
  );
}
function SignIn() {
  const [waits, setWaits] = useState(false);
  useEffect(() => { if (!waits) return undefined; const at = setTimeout(() => { say("Signed in"); wayTo("clone"); }, 3000); return () => clearTimeout(at); }, [waits]);
  return (
    <Step
      title="Sign in to example.com" says="Your browser asks for this code. purlis never sees your password." back={["Back", () => wayTo("clone")]}
      main={<Button variant="primary" pending={waits} pendingSays="Waiting for the browser" onPress={() => setWaits(true)}>Open the browser</Button>}
    >
      <p className="wi-code" aria-label="Code: W D J B, 4 8 2 0">WDJB-4820</p>
    </Step>
  );
}
const Trust = () => (
  <Step
    title="Open lantern?" says="It brings settings of its own. They come into force when you open it."
    back={["Don't open", () => wayTo("welcome")]} main={<Button variant="primary" data-grants="" onPress={() => set({ local: false, way: null })}>Open it</Button>}
  >
    <dl className="pg-sheet">
      {([["Runs by itself", "npm install, when a chat starts"], ["Chats may reach", "registry.example.com and 2 more"], ["Extensions", "None"]]).map(([name, says]) => <div key={name} className="pg-fact"><dt>{name}</dt><dd>{says}</dd></div>)}
    </dl>
    <p className="wi-quiet">From example.com/team/lantern, last changed yesterday</p>
  </Step>
);
function Empty({ begin }: { begin: () => void }) {
  const [name, setName] = useState("");
  const [error, refuse] = useState<string>();
  const make = () => {
    if (!/^[a-z0-9-]+$/.test(name.trim())) return refuse("Use small letters, digits and hyphens.");
    // The project is new, so nothing else is in it.
    const { local } = get();
    begin();
    set({ way: null, local, bad: { how: "empty", at: Date.now() } });
    startChat();
    toTerminal();
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); make(); }}>
      <Step title="What do you work on first?" says="A workspace keeps the chats, memory and repos of one piece of work." main={<Button type="submit" variant="primary">Make it and start a chat</Button>}>
        <TextField label="Name of the workspace" value={name} error={error} placeholder="checkout-flow" spellCheck={false} onChange={(to) => { setName(to); refuse(undefined); }} />
      </Step>
    </form>
  );
}

export function WayIn({ begin }: { begin: () => void }) {
  const { way } = useAll();
  // The window behind it is not there yet, for the keyboard and a reader too.
  useLayoutEffect(() => { const window = document.querySelector<HTMLElement>(".w-window"); if (window) window.inert = way !== null; }, [way]);
  if (!way) return null;
  return (
    <div className="wi" role="region" aria-label="The way in">
      <div className="wi-title" aria-hidden="true">{way === "empty" ? "lantern" : "purlis"}</div>
      <div className="wi-main">
        {way === "launch" ? <Launch /> : way === "create" ? <Create /> : way === "clone" ? <Clone /> : way === "signin" ? <SignIn /> : way === "trust" ? <Trust /> : way === "empty" ? <Empty begin={begin} /> : (
          <Step title="Welcome to purlis" says="A project is a folder that keeps your chats, their memory and their settings.">
            <div className="wi-goes" data-tree="">
              <Go icon={<FolderPlus aria-hidden="true" />} name="New project" says="Starts empty, on this Mac" act={() => wayTo("create")} />
              <Go icon={<CloudDownload aria-hidden="true" />} name="Clone a project" says="One your team has already" act={() => wayTo("clone")} />
              <Go icon={<FolderOpen aria-hidden="true" />} name="Open a folder" says="One that is on this Mac" act={() => wayTo("trust")} />
            </div>
          </Step>
        )}
      </div>
    </div>
  );
}
/** In the title bar, where "Saved" stands. */
export const OnlyHere = () => <Button variant="ghost" tooltip="Nothing of this project is kept anywhere else" onPress={() => { if (get().local) { say("Publishing would ask where to"); } }}>Only on this Mac</Button>;
