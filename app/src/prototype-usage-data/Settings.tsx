// PROTOTYPE (#10705), surface 3: Settings › You › Usage data, in four states.
import { useState } from "react";
import { AgentDraftsChoice, CRASH_SAYS, CrashReportsChoice, DRAFTS_SAYS } from "../ReportConsent";
import { Choice, SettingGroup, SettingRow, SettingsLayout } from "../settings/components";
import { Button, ButtonRow } from "../ui/button/Button";
import { Card, CardTitle } from "../ui/card/Card";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Dialog } from "../ui/dialog/Dialog";
import {
  DNT_SAYS,
  IP_SAYS,
  NEVER_SENT,
  SENT,
  USAGE_SAYS,
  WAITING,
  WEEKLY_SAYS,
  type Send,
} from "./content";
import {
  BytesDialog,
  DeleteDialog,
  DeleteFacts,
  PrivacyDialog,
  ReadMore,
  Sends,
  UsageChoice,
  type Answer,
} from "./shared";

export type State = "unanswered" | "on" | "off" | "dnt";

const BADGE = { label: "DO_NOT_TRACK", says: DNT_SAYS };
const HELP = "Which main features you use, if you say so. Nothing is sent before you choose.";
const NO_WAITING = "Nothing is waiting to be sent.";
const NO_SENT = "Nothing has been sent from this computer.";

function useUsage(state: State) {
  const dnt = state === "dnt";
  const [answer, setAnswer] = useState<Answer>(
    state === "unanswered" ? null : state === "on" || dnt,
  );
  const [weekly, setWeekly] = useState(true);
  // The ID is kept, for a deletion alone, until the person has said whether they want one.
  const [asking, setAsking] = useState(state === "off");
  const sent = state === "unanswered" ? [] : SENT;
  const on = answer === true && !dnt;
  return {
    dnt,
    answer,
    on,
    weekly: weekly && !dnt,
    setWeekly,
    asking,
    waiting: state === "on" && on ? WAITING : [],
    sent,
    hasId: sent.length > 0 && (answer === true || asking),
    /** One press stops it. The offer to delete comes after, and never holds the stop up. */
    choose: (send: boolean) => {
      setAnswer(send);
      setAsking(!send && answer === true && sent.length > 0);
    },
    settled: () => setAsking(false),
  };
}
type Usage = ReturnType<typeof useUsage>;

function UsageRow({ usage }: { usage: Usage }) {
  return (
    <SettingRow
      label="Usage data"
      help={USAGE_SAYS}
      grouped
      badge={usage.dnt ? BADGE : undefined}
      control={(ids) => (
        <UsageChoice ids={ids} value={usage.answer} disabled={usage.dnt} onChange={usage.choose} />
      )}
    />
  );
}

/** Why nothing is sent, said in view and not only in a tooltip. */
const HeldByDnt = () => (
  <Card className="proto-held">
    <CardTitle>Usage data and the weekly count are off</CardTitle>
    <p>
      <code className="ui-text-code">DO_NOT_TRACK</code> is set where purlis was started. It wins
      over your answers to both. Unset it and start purlis again to use your answers.
    </p>
  </Card>
);

function WeeklyRow({ usage }: { usage: Usage }) {
  return (
    <SettingRow
      label="Weekly count"
      help={WEEKLY_SAYS}
      badge={usage.dnt ? BADGE : undefined}
      control={(ids) => (
        <Choice
          kind="switch"
          ids={ids}
          checked={usage.weekly}
          disabled={usage.dnt}
          onCheckedChange={usage.setWeekly}
        />
      )}
    />
  );
}

/** Off already, and one thing left to say: A asks it in a dialog. */
function OfferDialog({ usage }: { usage: Usage }) {
  return (
    <Dialog
      title="Usage data is off"
      description="Nothing more is sent, and what was waiting is deleted. Do you also want what was already sent deleted?"
      onClose={usage.settled}
      initialFocus="dialog"
      cancel={{ children: "Keep what was sent" }}
      main={{
        children: "Write to have it deleted…",
        variant: "secondary",
        byReturn: false,
        onPress: usage.settled,
      }}
    >
      <DeleteFacts />
      <p>
        purlis forgets this ID when you close this. Without it, nobody can find what was sent, so
        nobody can delete it.
      </p>
    </Dialog>
  );
}

/** The same offer, standing on the page until it is answered: B and C. */
function OfferHere({ usage }: { usage: Usage }) {
  return (
    <Card className="proto-held">
      <CardTitle>Usage data is off. Delete what was already sent too?</CardTitle>
      <p>
        Nothing more is sent, and what was waiting is deleted. purlis keeps your ID until you answer
        here, for this and nothing else.
      </p>
      <DeleteFacts />
      <ButtonRow>
        <Button onPress={usage.settled}>Write to have it deleted…</Button>
        <Button onPress={usage.settled}>Keep what was sent</Button>
      </ButtonRow>
    </Card>
  );
}

/** A: rows, as every settings page is, under Reports in the nav. */
function RowsPage({ usage }: { usage: Usage }) {
  const [open, setOpen] = useState<Send>();
  const [deleting, setDeleting] = useState(false);
  return (
    <SettingGroup label="Usage data" help={HELP}>
      {usage.dnt && <HeldByDnt />}
      <UsageRow usage={usage} />
      <SettingRow
        label="What is sent"
        help={`${NEVER_SENT} ${IP_SAYS}`}
        grouped
        control={(ids) => (
          <div id={ids.id} role="group" aria-labelledby={ids.labelledBy}>
            <ReadMore />
          </div>
        )}
      />
      <SettingRow
        label="Waiting to be sent"
        help="It goes with the next daily send. Choose Don't send to delete it first."
        grouped
        control={() => (
          <Sends label="Waiting" of={usage.waiting} none={NO_WAITING} onOpen={setOpen} />
        )}
      />
      <SettingRow
        label="Sent from this computer"
        help="Every send, newest first. Open one to see exactly what left."
        grouped
        control={() => <Sends label="Sent" of={usage.sent} none={NO_SENT} onOpen={setOpen} />}
      />
      <SettingRow
        label="Delete my data"
        help="Gives you your ID and where to write, to have what was sent deleted."
        control={(ids) => (
          <Button id={ids.id} isDisabled={!usage.hasId} onPress={() => setDeleting(true)}>
            Delete my data…
          </Button>
        )}
      />
      <SettingGroup level={3} label="Counting users">
        <WeeklyRow usage={usage} />
      </SettingGroup>
      {usage.asking && <OfferDialog usage={usage} />}
      {open && <BytesDialog one={open} onClose={() => setOpen(undefined)} />}
      {deleting && <DeleteDialog onClose={() => setDeleting(false)} />}
    </SettingGroup>
  );
}

/** B: a ledger. The choice, then everything that waits or left with its bytes beside it. */
function LedgerPage({ usage }: { usage: Usage }) {
  const all = [...usage.waiting, ...usage.sent];
  const [at, setAt] = useState<string>();
  const [deleting, setDeleting] = useState(false);
  const shown = all.find((one) => one.id === at) ?? all[0];
  return (
    <SettingGroup label="Usage data" help={HELP}>
      {usage.dnt && <HeldByDnt />}
      <UsageRow usage={usage} />
      {usage.asking && <OfferHere usage={usage} />}
      <div className="proto-ledger-head">
        <p className="ui-text-secondary">
          {NEVER_SENT} {IP_SAYS}
        </p>
        <ReadMore>
          <Button isDisabled={!usage.hasId} onPress={() => setDeleting(true)}>
            Delete my data…
          </Button>
        </ReadMore>
      </div>
      <div className="proto-ledger">
        <div>
          <h3 className="ui-text-label">Waiting to be sent</h3>
          <Sends
            label="Waiting"
            of={usage.waiting}
            none={NO_WAITING}
            onOpen={(one) => setAt(one.id)}
          />
          <h3 className="ui-text-label">Sent from this computer</h3>
          <Sends label="Sent" of={usage.sent} none={NO_SENT} onOpen={(one) => setAt(one.id)} />
        </div>
        {shown !== undefined && (
          <CodeBlock label={`${shown.title}, its exact bytes`} text={shown.bytes} />
        )}
      </div>
      <WeeklyRow usage={usage} />
      {deleting && <DeleteDialog onClose={() => setDeleting(false)} />}
    </SettingGroup>
  );
}

const CRASH_SENT: Send = {
  id: "c1",
  title: "purlis panicked at plane.rs:120:9",
  when: "Crash report · Sent 19 Dec",
  bytes: '{"event_id":"9f1c2a7b","level":"fatal","release":"purlis@0.52.0"}',
};

/** C: one page for everything purlis sends about itself, reports and usage data together. */
function OnePage({ usage }: { usage: Usage }) {
  const [crash, setCrash] = useState<Answer>(true);
  const [drafts, setDrafts] = useState<Answer>(false);
  const [kinds, setKinds] = useState<ReadonlySet<string>>(new Set(["usage", "reports"]));
  const [open, setOpen] = useState<Send>();
  const [more, setMore] = useState<"delete" | "privacy">();
  const list = [
    ...(kinds.has("usage")
      ? [...usage.waiting, ...usage.sent].map((one) => ({
          ...one,
          when: `Usage data · ${one.when}`,
        }))
      : []),
    ...(kinds.has("reports") ? [CRASH_SENT] : []),
  ];
  return (
    <SettingGroup
      label="What purlis sends"
      help="Reports, usage data and the weekly count, each a choice of its own. Never sent in any of them: your code, your chats, file paths, project or workspace names, or secrets."
    >
      {usage.dnt && <HeldByDnt />}
      <UsageRow usage={usage} />
      {usage.asking && <OfferHere usage={usage} />}
      <SettingRow
        label="Crash reports"
        help={CRASH_SAYS}
        grouped
        control={(ids) => <CrashReportsChoice ids={ids} value={crash} onChange={setCrash} />}
      />
      <SettingRow
        label="Agent drafts"
        help={DRAFTS_SAYS}
        grouped
        control={(ids) => <AgentDraftsChoice ids={ids} value={drafts} onChange={setDrafts} />}
      />
      <WeeklyRow usage={usage} />
      <SettingGroup
        level={3}
        label="Waiting and sent"
        help="Everything, newest first. Open one to see its exact bytes."
      >
        <div className="proto-ledger-head">
          <Choice
            kind="chips"
            ids={{ id: "proto-kinds", label: "Kinds shown" }}
            options={[
              { value: "usage", label: "Usage data" },
              { value: "reports", label: "Reports" },
            ]}
            checked={kinds}
            onCheckedChange={(kind, on) =>
              setKinds((was) => {
                const next = new Set(was);
                if (on) next.add(kind);
                else next.delete(kind);
                return next;
              })
            }
          />
          <Sends
            label="Waiting and sent"
            of={list}
            none="Nothing of these kinds."
            onOpen={setOpen}
          />
          <ReadMore>
            <Button isDisabled={!usage.hasId} onPress={() => setMore("delete")}>
              Delete my data…
            </Button>
          </ReadMore>
        </div>
      </SettingGroup>
      {open && <BytesDialog one={open} onClose={() => setOpen(undefined)} />}
      {more === "delete" && <DeleteDialog onClose={() => setMore(undefined)} />}
      {more === "privacy" && <PrivacyDialog onClose={() => setMore(undefined)} />}
    </SettingGroup>
  );
}

const NAV = [
  "Text",
  "Theme",
  "Density and fonts",
  "Motion and contrast",
  "Your colours",
  "Editor",
  "Chats list",
  "Notifications",
];

export function Settings({ variant, state }: { variant: string; state: State }) {
  const usage = useUsage(state);
  const [words, setWords] = useState("");
  const Page = { a: RowsPage, b: LedgerPage, c: OnePage }[variant] ?? RowsPage;
  const labels = [
    ...NAV,
    ...(variant === "c" ? ["What purlis sends"] : ["Reports", "Usage data"]),
    "Diagnostics",
  ];
  return (
    <main className="proto-window proto-settings">
      <div className="view-body">
        <SettingsLayout
          levels={[
            { id: "you", label: "You" },
            { id: "project", label: "Project" },
            { id: "workspace", label: "Workspace" },
          ]}
          level="you"
          onLevelChange={() => undefined}
          about="Yours, on this machine."
          groups={labels.map((label) => ({ id: label, label }))}
          group={variant === "c" ? "What purlis sends" : "Usage data"}
          onGroupChange={() => undefined}
          filter={words}
          onFilterChange={setWords}
        >
          <Page usage={usage} />
        </SettingsLayout>
      </div>
    </main>
  );
}
