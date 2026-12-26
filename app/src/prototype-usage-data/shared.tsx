// PROTOTYPE (#10705). What more than one variant draws: the choice, the sample, the notice.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Choice, type RowIds } from "../settings/components";
import { Button, ButtonRow } from "../ui/button/Button";
import { Fact, Facts } from "../ui/card/Facts";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Dialog } from "../ui/dialog/Dialog";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { List, ListRow } from "../ui/list/List";
import { RowDescription, RowLabel } from "../ui/list/Row";
import { ID, IP_SAYS, NEVER_SENT, PRIVACY, USAGE_SAMPLE, WRITE_TO, type Send } from "./content";

export type Answer = boolean | null;

/** Send or Don't send: nothing chosen until the person chooses. */
export function UsageChoice({
  ids,
  value,
  onChange,
  disabled,
}: {
  ids: RowIds;
  value: Answer;
  onChange: (send: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <Choice
      kind="radio"
      ids={ids}
      disabled={disabled}
      options={[
        { value: "send", label: "Send" },
        { value: "dont", label: "Don't send" },
      ]}
      value={value === null ? undefined : value ? "send" : "dont"}
      onValueChange={(to) => onChange(to === "send")}
    />
  );
}

/** The notice's text, in the app and offline: a placeholder, and it says so. */
export function PrivacyText() {
  return (
    <div className="proto-privacy">
      <p className="ui-text-secondary">
        Draft: placeholder text for this prototype. The real notice is not written yet.
      </p>
      {PRIVACY.map((one) => (
        <section key={one.head}>
          <h3 className="ui-text-heading">{one.head}</h3>
          <p>{one.says}</p>
        </section>
      ))}
    </div>
  );
}

/** Opened over whatever asked for it, which stays as it was: closing it loses no answer. */
export function PrivacyDialog({
  onClose,
  sheet,
  back = "Close",
}: {
  onClose: () => void;
  sheet?: boolean;
  back?: string;
}) {
  return (
    <Dialog
      title="Privacy notice"
      size={sheet ? "sheet" : "standard"}
      onClose={onClose}
      initialFocus="cancel"
      cancel={{ children: back }}
    >
      <PrivacyText />
    </Dialog>
  );
}

export function SampleDialog({
  onClose,
  sheet,
  text = USAGE_SAMPLE,
}: {
  onClose: () => void;
  sheet?: boolean;
  text?: string;
}) {
  return (
    <Dialog
      title="What usage data sends"
      description={`${NEVER_SENT} ${IP_SAYS}`}
      size={sheet ? "sheet" : "wide"}
      onClose={onClose}
      cancel={{ children: "Close" }}
    >
      <CodeBlock label="A day of use, with made-up values" text={text} />
    </Dialog>
  );
}

export type Reads = "sample" | "privacy";

/** Reading inside the dialog that asked, because no dialog opens another. The answers are held
 *  above it, so going back finds them as they were. */
export function useReading() {
  const [reading, setReading] = useState<Reads>();
  const [last, setLast] = useState<Reads>();
  return {
    reading,
    last,
    open: (what: Reads) => {
      setLast(what);
      setReading(what);
    },
    back: () => setReading(undefined),
  };
}
export type Reading = ReturnType<typeof useReading>;

/** Takes the keyboard to what the dialog now shows. */
function Arrive({ children }: { children: ReactNode }) {
  const here = useRef<HTMLDivElement>(null);
  useEffect(() => here.current?.focus(), []);
  return (
    <div ref={here} tabIndex={-1} className="proto-read">
      {children}
    </div>
  );
}

/** What the asking dialog becomes while something is read: spread into the same `Dialog`. */
export function readingProps({ reading, back }: Reading, to: string, sample = USAGE_SAMPLE) {
  return {
    title: reading === "privacy" ? "Privacy notice" : "What usage data sends",
    onClose: back,
    cancel: { children: to },
    children: (
      <Arrive key={reading}>
        {reading === "privacy" ? (
          <PrivacyText />
        ) : (
          <>
            <p className="ui-text-secondary">
              {NEVER_SENT} {IP_SAYS}
            </p>
            <CodeBlock label="A day of use, with made-up values" text={sample} />
          </>
        )}
      </Arrive>
    ),
  };
}

/** The two ways to read more: inside the dialog that holds them (`at`), or over the page. */
export function ReadMore({ at, children }: { at?: Reading; children?: ReactNode }) {
  const [over, setOver] = useState<Reads>();
  const row = useRef<HTMLDivElement>(null);
  const last = at?.last;
  useEffect(() => {
    if (last !== undefined)
      row.current?.querySelectorAll("button")[last === "sample" ? 0 : 1]?.focus();
  }, [last]);
  const open = at?.open ?? setOver;
  const close = () => setOver(undefined);
  return (
    <div ref={row}>
      <ButtonRow>
        <Button onPress={() => open("sample")}>See exactly what's sent…</Button>
        <Button onPress={() => open("privacy")}>Privacy notice…</Button>
        {children}
      </ButtonRow>
      {over === "sample" && <SampleDialog onClose={close} />}
      {over === "privacy" && <PrivacyDialog onClose={close} />}
    </div>
  );
}

export function Sends({
  label,
  of,
  none,
  onOpen,
}: {
  label: string;
  of: readonly Send[];
  none: string;
  onOpen: (one: Send) => void;
}) {
  if (of.length === 0) return <EmptyState variant="panel" headline={none} />;
  return (
    <List
      className="proto-sends"
      aria-label={label}
      onAction={(key) => onOpen(of.find((one) => one.id === key) as Send)}
    >
      {of.map((one) => (
        <ListRow key={one.id} id={one.id} textValue={one.title}>
          <RowLabel>{one.title}</RowLabel>
          <RowDescription>{one.when}</RowDescription>
        </ListRow>
      ))}
    </List>
  );
}

export function BytesDialog({ one, onClose }: { one: Send; onClose: () => void }) {
  return (
    <Dialog
      title={one.title}
      description={one.when}
      size="wide"
      onClose={onClose}
      cancel={{ children: "Close" }}
    >
      <CodeBlock label="Its exact bytes" text={one.bytes} />
    </Dialog>
  );
}

/** What a request to delete needs. */
export function DeleteFacts() {
  return (
    <Facts aria-label="What to write">
      <Fact label="Your ID">
        <code className="ui-text-code">{ID}</code>
      </Fact>
      <Fact label="Write to">{WRITE_TO}</Fact>
    </Facts>
  );
}

/** Delete my data: the ID and where to write. */
export function DeleteDialog({
  onClose,
  off,
  sheet,
}: {
  onClose: () => void;
  off?: boolean;
  sheet?: boolean;
}) {
  return (
    <Dialog
      title="Delete my data"
      description="Write to purlis with this ID to have what was sent under it deleted. The ID is the only thing that finds it."
      size={sheet ? "sheet" : "standard"}
      onClose={onClose}
      initialFocus="dialog"
      cancel={{ children: "Close" }}
      main={{
        children: "Write the email…",
        variant: "secondary",
        byReturn: false,
        onPress: onClose,
      }}
    >
      <DeleteFacts />
      <p>
        {off
          ? "purlis forgets this ID once you close this, so copy it or write the email first."
          : "Usage data stays on until you choose Don't send."}
      </p>
    </Dialog>
  );
}
