// PROTOTYPE (#10705), surface 1: the question about reports, with Usage data as a third choice.
import { useState } from "react";
import {
  AgentDraftsChoice,
  CRASH_SAYS,
  CrashReportsChoice,
  DRAFTS_SAYS,
  ReportConsentDialog,
} from "../ReportConsent";
import { SettingRow } from "../settings/components";
import { Button, ButtonRow } from "../ui/button/Button";
import { Card, CardTitle } from "../ui/card/Card";
import { Segment, SegmentedControl } from "../ui/choice/Radio";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Dialog } from "../ui/dialog/Dialog";
import {
  CRASH_SAMPLE,
  DRAFT_SAMPLE,
  IP_SAYS,
  NEVER_SENT,
  USAGE_SAMPLE,
  USAGE_SAYS,
} from "./content";
import {
  PrivacyText,
  ReadMore,
  readingProps,
  UsageChoice,
  useReading,
  type Answer,
} from "./shared";

const TITLE = "Choose what purlis may send";
const ABOUT = "Each is a choice of its own. You can change them later in Settings › You.";

type Answers = { crash: Answer; drafts: Answer; usage: Answer };
const NONE: Answers = { crash: null, drafts: null, usage: null };
type Done = (said: string) => void;

const one = (name: string, it: Answer, yes: string, no: string) =>
  `${name}: ${it === null ? "not answered, so no" : it ? yes : no}`;
const said = (a: Answers) =>
  [
    one("Crash reports", a.crash, "send", "don't send"),
    one("Agent drafts", a.drafts, "allow", "don't allow"),
    one("Usage data", a.usage, "send", "don't send"),
  ].join(" · ");

function useAnswers() {
  const [a, set] = useState(NONE);
  return {
    a,
    all: Object.values(a).every((it) => it !== null),
    put: (change: Partial<Answers>) => set((was) => ({ ...was, ...change })),
  };
}
type Held = ReturnType<typeof useAnswers>;

const save = (all: boolean, onPress: () => void) =>
  ({
    children: "Save",
    variant: "secondary",
    byReturn: false,
    isDisabled: !all,
    tooltip: all ? undefined : "Choose for all three first.",
    onPress,
  }) as const;

const CrashRow = ({ a, put }: Held) => (
  <SettingRow
    label="Crash reports"
    help={CRASH_SAYS}
    grouped
    control={(ids) => (
      <CrashReportsChoice ids={ids} value={a.crash} onChange={(crash) => put({ crash })} />
    )}
  />
);
const DraftsRow = ({ a, put }: Held) => (
  <SettingRow
    label="Agent drafts"
    help={DRAFTS_SAYS}
    grouped
    control={(ids) => (
      <AgentDraftsChoice ids={ids} value={a.drafts} onChange={(drafts) => put({ drafts })} />
    )}
  />
);
const UsageRow = ({ a, put }: Held) => (
  <SettingRow
    label="Usage data"
    help={USAGE_SAYS}
    grouped
    control={(ids) => (
      <UsageChoice ids={ids} value={a.usage} onChange={(usage) => put({ usage })} />
    )}
  />
);

/** A: today's dialog, one row longer. */
function Rows({ onDone }: { onDone: Done }) {
  const held = useAnswers();
  const at = useReading();
  if (at.reading) return <Dialog {...readingProps(at, "Back to your choices")} />;
  return (
    <Dialog
      title={TITLE}
      description={ABOUT}
      onClose={() => onDone(said(NONE))}
      initialFocus="dialog"
      cancel={{ children: "Not now" }}
      main={save(held.all, () => onDone(said(held.a)))}
    >
      <CrashRow {...held} />
      <DraftsRow {...held} />
      <UsageRow {...held} />
      <div className="proto-more">
        <p className="ui-text-secondary">{NEVER_SENT}</p>
        <ReadMore at={at} />
      </div>
    </Dialog>
  );
}

const SAMPLES = {
  usage: { label: "A day of usage data, with made-up values", text: USAGE_SAMPLE },
  crash: { label: "A crash report, with made-up values", text: CRASH_SAMPLE },
  drafts: { label: "A report draft, with made-up values", text: DRAFT_SAMPLE },
} as const;
type Pane = keyof typeof SAMPLES | "privacy";

/** B: the choices at the start, what they send beside them, in one wide dialog. */
function SideBySide({ onDone }: { onDone: Done }) {
  const held = useAnswers();
  const [pane, setPane] = useState<Pane>("usage");
  return (
    <Dialog
      title={TITLE}
      description={ABOUT}
      size="wide"
      onClose={() => onDone(said(NONE))}
      initialFocus="dialog"
      cancel={{ children: "Not now" }}
      main={save(held.all, () => onDone(said(held.a)))}
    >
      <div className="proto-sides">
        <div className="proto-side">
          <div onFocus={() => setPane("crash")}>
            <CrashRow {...held} />
          </div>
          <div onFocus={() => setPane("drafts")}>
            <DraftsRow {...held} />
          </div>
          <div onFocus={() => setPane("usage")}>
            <UsageRow {...held} />
          </div>
        </div>
        <div className="proto-side">
          <SegmentedControl
            size="sm"
            aria-label="Read before you choose"
            value={pane}
            onChange={(to) => setPane(to as Pane)}
          >
            <Segment value="crash">Crash</Segment>
            <Segment value="drafts">Draft</Segment>
            <Segment value="usage">Usage</Segment>
            <Segment value="privacy">Privacy notice</Segment>
          </SegmentedControl>
          <div className="proto-pane" role="group" aria-label="What is sent" tabIndex={0}>
            {pane === "privacy" ? (
              <PrivacyText />
            ) : (
              <>
                <p className="ui-text-secondary">{NEVER_SENT}</p>
                <CodeBlock label={SAMPLES[pane].label} text={SAMPLES[pane].text} />
              </>
            )}
          </div>
        </div>
      </div>
    </Dialog>
  );
}

const STEPS = [
  { key: "crash", title: "Send crash reports?", says: CRASH_SAYS, yes: "Send", no: "Don't send" },
  {
    key: "drafts",
    title: "Let agents write report drafts?",
    says: DRAFTS_SAYS,
    yes: "Allow",
    no: "Don't allow",
  },
  { key: "usage", title: "Send usage data?", says: USAGE_SAYS, yes: "Send", no: "Don't send" },
] as const;

/** C: one at a time, each answered by its button. */
function OneAtATime({ onDone }: { onDone: Done }) {
  const [a, setA] = useState(NONE);
  const [at, setAt] = useState(0);
  const step = STEPS[at];
  const more = useReading();
  const answer = (yes: boolean) => {
    const next = { ...a, [step.key]: yes };
    setA(next);
    if (at === STEPS.length - 1) onDone(said(next));
    else setAt(at + 1);
  };
  if (more.reading) return <Dialog {...readingProps(more, "Back to the question")} />;
  return (
    <Dialog
      title={step.title}
      subtitle={`${at + 1} of ${STEPS.length}`}
      onClose={() => onDone(said(a))}
      initialFocus="dialog"
      cancel={{ children: "Not now" }}
      alternative={{
        children: step.no,
        variant: "secondary",
        byReturn: false,
        onPress: () => answer(false),
      }}
      main={{
        children: step.yes,
        variant: "secondary",
        byReturn: false,
        onPress: () => answer(true),
      }}
    >
      <div className="proto-step">
        <p>{step.says}</p>
        <p className="ui-text-secondary">{NEVER_SENT}</p>
        {step.key === "usage" && <p className="ui-text-secondary">{IP_SAYS}</p>}
        <ReadMore at={more}>
          {at > 0 && (
            <Button variant="ghost" onPress={() => setAt(at - 1)}>
              Back a question
            </Button>
          )}
        </ReadMore>
      </div>
    </Dialog>
  );
}

export function Question({ variant }: { variant: string }) {
  const [done, setDone] = useState<string>();
  const Asked = { a: Rows, b: SideBySide, c: OneAtATime }[variant];
  return (
    <main className="proto-window">
      {done !== undefined ? (
        <Card>
          <CardTitle>The question is answered</CardTitle>
          <p>{done}</p>
          <ButtonRow>
            <Button onPress={() => setDone(undefined)}>Ask again</Button>
          </ButtonRow>
        </Card>
      ) : Asked === undefined ? (
        <ReportConsentDialog
          onSave={() => setDone("Today's question asks nothing about usage data.")}
          onNotNow={() => setDone("Today's question asks nothing about usage data.")}
        />
      ) : (
        <Asked onDone={setDone} />
      )}
    </main>
  );
}
