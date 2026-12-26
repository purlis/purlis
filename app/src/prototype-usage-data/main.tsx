// PROTOTYPE (#10705), never merged. One page, offline: a bar of switches over a frame that holds
// the surface alone, so its width is a window's or an iPhone's own. The frame is this same file
// with `?frame` in its address; the bar tells it what to draw.
import "./setup";
import "../styles.css";
import "./prototype.css";
import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { themes } from "virtual:purlis-handed";
import { drawIn, fetchFacesWith, type Theme } from "../theme/theme";
import { Segment, SegmentedControl } from "../ui/choice/Radio";
import { InboxNotice } from "./InboxNotice";
import { PhoneQuestion, PhoneSettingsScreen } from "./Phone";
import { Question } from "./Question";
import { Settings, type State } from "./Settings";
import { SURFACES, STATES, type Drawn } from "./variants";

fetchFacesWith(async (asset) => {
  const { default: faces } = await import("virtual:purlis-faces");
  const text = faces[asset];
  if (text === undefined) return undefined;
  return Uint8Array.from(atob(text), (char) => char.charCodeAt(0)).buffer;
});

const FIRST: Drawn = {
  surface: "question",
  variant: "a",
  state: "unanswered",
  look: matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark",
  width: "full",
};

/** What the address asks for: every switch is in it, so a view can be linked to. */
function asked(from: string): Drawn {
  const said = Object.fromEntries(new URLSearchParams(from));
  const drawn = { ...FIRST, ...said } as Drawn;
  return SURFACES.some((one) => one.id === drawn.surface) ? drawn : FIRST;
}

const draw = (look: string) => {
  drawIn(themes.purlis[look] as Theme);
  document.documentElement.style.colorScheme = look;
};

function Surface({ drawn }: { drawn: Drawn }) {
  switch (drawn.surface) {
    case "question":
      return <Question variant={drawn.variant} />;
    case "notice":
      return <InboxNotice variant={drawn.variant} />;
    case "settings":
      return <Settings variant={drawn.variant} state={drawn.state as State} />;
    case "phone-question":
      return <PhoneQuestion variant={drawn.variant} />;
    default:
      return <PhoneSettingsScreen variant={drawn.variant} state={drawn.state} />;
  }
}

function Frame() {
  const [drawn, setDrawn] = useState(() => asked(location.search));
  useEffect(() => {
    const hear = (event: MessageEvent) => {
      const said = event.data as { prototype?: Drawn } | null;
      if (said?.prototype) setDrawn(said.prototype);
    };
    addEventListener("message", hear);
    return () => removeEventListener("message", hear);
  }, []);
  const phone = drawn.surface.startsWith("phone");
  useEffect(() => {
    draw(drawn.look);
    // The body role at 17 px, as the iPhone draws it (`ios/web/phone.css`).
    document.documentElement.style.fontSize = phone ? `${(17 * 14) / 13}px` : "";
  }, [drawn.look, phone]);
  // Light or dark keeps what was chosen; any other switch starts the surface again.
  return <Surface key={`${drawn.surface} ${drawn.variant} ${drawn.state}`} drawn={drawn} />;
}

function Pick({
  label,
  value,
  of,
  onPick,
}: {
  label: string;
  value: string;
  of: readonly { id: string; label: string }[];
  onPick: (to: string) => void;
}) {
  return (
    <SegmentedControl size="sm" aria-label={label} value={value} onChange={onPick}>
      {of.map((one) => (
        <Segment key={one.id} value={one.id}>
          {one.label}
        </Segment>
      ))}
    </SegmentedControl>
  );
}

function Shell() {
  const [drawn, setDrawn] = useState(() => asked(location.hash.slice(1)));
  const frame = useRef<HTMLIFrameElement>(null);
  const [src] = useState(() => `?frame&${new URLSearchParams(drawn).toString()}`);
  const surface = SURFACES.find((one) => one.id === drawn.surface) ?? SURFACES[0];
  const variant = surface.variants.find((one) => one.id === drawn.variant) ?? surface.variants[0];
  useEffect(() => {
    draw(drawn.look);
    history.replaceState(null, "", `#${new URLSearchParams(drawn).toString()}`);
    frame.current?.contentWindow?.postMessage({ prototype: drawn }, "*");
  }, [drawn]);
  const go = (change: Partial<Drawn>) => setDrawn((was) => ({ ...was, ...change }));
  return (
    <div className="proto-shell">
      <header className="proto-bar">
        <strong>Prototype #10705</strong>
        <Pick
          label="Surface"
          value={surface.id}
          of={SURFACES}
          onPick={(id) => {
            const to = SURFACES.find((one) => one.id === id) ?? SURFACES[0];
            const state = to.states?.includes(drawn.state) ? drawn.state : to.states?.[0];
            go({ surface: id, variant: "a", state: state ?? "unanswered" });
          }}
        />
        <Pick
          label="Variant"
          value={variant.id}
          of={surface.variants}
          onPick={(id) => go({ variant: id })}
        />
        {surface.states && (
          <Pick
            label="State"
            value={drawn.state}
            of={STATES.filter((one) => surface.states?.includes(one.id))}
            onPick={(state) => go({ state })}
          />
        )}
        <Pick
          label="Appearance"
          value={drawn.look}
          of={[
            { id: "light", label: "Light" },
            { id: "dark", label: "Dark" },
          ]}
          onPick={(look) => go({ look })}
        />
        {!surface.id.startsWith("phone") && (
          <Pick
            label="Width"
            value={drawn.width}
            of={[
              { id: "full", label: "Full" },
              { id: "narrow", label: "Narrow" },
            ]}
            onPick={(width) => go({ width })}
          />
        )}
        <p>
          <b>{variant.recommended ? "Recommended. " : ""}</b>
          {variant.why}
        </p>
      </header>
      <iframe
        ref={frame}
        title="The surface"
        src={src}
        data-width={surface.id.startsWith("phone") ? "phone" : drawn.width}
        onLoad={() => frame.current?.contentWindow?.postMessage({ prototype: drawn }, "*")}
      />
    </div>
  );
}

const framed = new URLSearchParams(location.search).has("frame");
draw(asked(framed ? location.search : location.hash.slice(1)).look);
createRoot(document.getElementById("root") as HTMLElement).render(framed ? <Frame /> : <Shell />);
