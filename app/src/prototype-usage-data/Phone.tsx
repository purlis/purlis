// PROTOTYPE (#10705), surface 4: the iPhone's own question, after pairing, and its settings.
import { useState, type ReactNode } from "react";
import { PhonePage } from "../phone/Page";
import { PhoneSettings } from "../phone/Settings";
import { Button } from "../ui/button/Button";
import { Card, CardTitle } from "../ui/card/Card";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Dialog } from "../ui/dialog/Dialog";
import { Disclosure } from "../ui/disclosure/Disclosure";
import { List, ListRow } from "../ui/list/List";
import { RowDescription, RowLabel } from "../ui/list/Row";
import { SettingRow } from "../settings/components";
import { IP_SAYS, NEVER_SENT, PHONE_SAMPLE, SENT, USAGE_SAYS, WAITING, type Send } from "./content";
import {
  DeleteDialog,
  DeleteFacts,
  PrivacyDialog,
  PrivacyText,
  SampleDialog,
  readingProps,
  Sends,
  UsageChoice,
  useReading,
  type Answer,
} from "./shared";

const QUESTION = "May this iPhone send usage data?";
const OWN = "This answer is for this iPhone alone. Your computer has its own.";
const none = () => undefined;

const forPhone = (sends: readonly Send[]) =>
  sends
    .filter((one) => one.title.startsWith("Summary"))
    .map((one) => ({
      ...one,
      bytes: one.bytes.replace('"computer"', '"phone"').replace("macOS 26", "iOS 26"),
    }));

const Frame = ({ children }: { children: ReactNode }) => (
  <div className="proto-phone">
    <main className="phone">{children}</main>
  </div>
);

const InboxRows = () => (
  <List aria-label="Inbox">
    <ListRow id="order" textValue="Order page">
      <RowLabel>Order page</RowLabel>
      <RowDescription>Asks to run npm install · 2 min ago</RowDescription>
    </ListRow>
    <ListRow id="hours" textValue="Opening hours">
      <RowLabel>Opening hours</RowLabel>
      <RowDescription>Finished · 1 h ago</RowDescription>
    </ListRow>
  </List>
);

/** Send and Don't send, the same size and look, side by side under a thumb. */
const Answers = ({ onAnswer }: { onAnswer: (yes: boolean) => void }) => (
  <div className="proto-answers">
    <Button size="touch" onPress={() => onAnswer(false)}>
      Don't send
    </Button>
    <Button size="touch" onPress={() => onAnswer(true)}>
      Send
    </Button>
  </div>
);

const Links = ({ onSample, onPrivacy }: { onSample: () => void; onPrivacy: () => void }) => (
  <div className="proto-links">
    <Button size="touch" variant="ghost" onPress={onSample}>
      See exactly what's sent
    </Button>
    <Button size="touch" variant="ghost" onPress={onPrivacy}>
      Privacy notice
    </Button>
  </div>
);

const SamplePage = ({ back }: { back: () => void }) => (
  <PhonePage title="What is sent" back={{ to: "Back", go: back }}>
    <p>{NEVER_SENT}</p>
    <p>{IP_SAYS}</p>
    <CodeBlock label="A day of use, with made-up values" text={PHONE_SAMPLE} />
  </PhonePage>
);
const PrivacyPage = ({ back }: { back: () => void }) => (
  <PhonePage title="Privacy notice" back={{ to: "Back", go: back }}>
    <PrivacyText />
  </PhonePage>
);

export function PhoneQuestion({ variant }: { variant: string }) {
  const [answer, setAnswer] = useState<Answer>(null);
  const [open, setOpen] = useState<"sample" | "privacy">();
  const close = () => setOpen(undefined);
  const sheet = useReading();
  const links = (
    <Links
      onSample={() => (variant === "c" ? sheet.open("sample") : setOpen("sample"))}
      onPrivacy={() => (variant === "c" ? sheet.open("privacy") : setOpen("privacy"))}
    />
  );
  if (variant === "a" && open === "sample")
    return (
      <Frame>
        <SamplePage back={close} />
      </Frame>
    );
  if (variant === "a" && open === "privacy")
    return (
      <Frame>
        <PrivacyPage back={close} />
      </Frame>
    );
  if (variant === "a" && answer === null)
    return (
      <Frame>
        <PhonePage title="Paired with Studio Mac" foot={<Answers onAnswer={setAnswer} />}>
          <h3 className="ui-text-title">{QUESTION}</h3>
          <p>{USAGE_SAYS}</p>
          <p>{NEVER_SENT}</p>
          <p className="ui-text-secondary">{OWN} You can change it later in Settings.</p>
          {links}
        </PhonePage>
      </Frame>
    );
  return (
    <Frame>
      <PhonePage title="Inbox" large>
        {answer !== null && (
          <p className="ui-text-secondary" role="status">
            {answer ? "Usage data is on for this iPhone." : "Usage data is off for this iPhone."}
          </p>
        )}
        {variant === "b" && answer === null && (
          <Card>
            <CardTitle as="h3">{QUESTION}</CardTitle>
            <p>{USAGE_SAYS}</p>
            <p className="ui-text-secondary">
              {NEVER_SENT} {OWN}
            </p>
            {links}
            <Answers onAnswer={setAnswer} />
          </Card>
        )}
        <InboxRows />
      </PhonePage>
      {variant === "c" && answer === null && sheet.reading !== undefined && (
        <Dialog key="sheet" size="sheet" {...readingProps(sheet, "Back", PHONE_SAMPLE)} />
      )}
      {variant === "c" && answer === null && sheet.reading === undefined && (
        <Dialog
          key="sheet"
          title={QUESTION}
          size="sheet"
          onClose={() => setAnswer(false)}
          initialFocus="dialog"
          cancel={{ children: "Don't send" }}
          main={{
            children: "Send",
            variant: "secondary",
            byReturn: false,
            onPress: () => setAnswer(true),
          }}
        >
          <p>{USAGE_SAYS}</p>
          <p className="ui-text-secondary">
            {NEVER_SENT} {OWN}
          </p>
          {links}
        </Dialog>
      )}
      {open === "sample" && <SampleDialog sheet onClose={close} text={PHONE_SAMPLE} />}
      {open === "privacy" && <PrivacyDialog sheet onClose={close} />}
    </Frame>
  );
}

type At = "settings" | "usage" | "sample" | "privacy" | "sends" | "bytes";

export function PhoneSettingsScreen({ variant, state }: { variant: string; state: string }) {
  const [answer, setAnswer] = useState<Answer>(
    state === "unanswered" ? null : state === "on" ? true : false,
  );
  const [asking, setAsking] = useState(state === "off");
  const [stack, setStack] = useState<readonly At[]>(["settings"]);
  const [one, setOne] = useState<Send>();
  const [deleting, setDeleting] = useState(false);
  const push = (to: At) => setStack((was) => [...was, to]);
  const back = () => setStack((was) => was.slice(0, -1));
  const at = stack[stack.length - 1];
  const sent = state === "unanswered" ? [] : forPhone(SENT);
  const waiting = state === "on" && answer === true ? forPhone(WAITING) : [];
  const hasId = sent.length > 0 && (answer === true || asking);
  const openBytes = (it: Send) => {
    setOne(it);
    push("bytes");
  };

  const choice = (
    <SettingRow
      label="Usage data"
      help={USAGE_SAYS}
      grouped
      control={(ids) => (
        <UsageChoice
          ids={ids}
          value={answer}
          onChange={(send) => {
            setAsking(!send && answer === true && sent.length > 0);
            setAnswer(send);
          }}
        />
      )}
    />
  );
  const offer = asking && (
    <Card>
      <CardTitle as="h3">Usage data is off. Delete what was already sent too?</CardTitle>
      <p>
        Nothing more is sent, and what was waiting is deleted. purlis keeps your ID until you answer
        here, for this and nothing else.
      </p>
      <DeleteFacts />
      <div className="proto-links">
        <Button size="touch" onPress={() => setAsking(false)}>
          Write to have it deleted…
        </Button>
        <Button size="touch" onPress={() => setAsking(false)}>
          Keep what was sent
        </Button>
      </div>
    </Card>
  );
  const lists = (
    <>
      <section>
        <h3 className="phone-group-name ui-text-label">Waiting to be sent</h3>
        <Sends
          label="Waiting"
          of={waiting}
          none="Nothing is waiting to be sent."
          onOpen={openBytes}
        />
      </section>
      <section>
        <h3 className="phone-group-name ui-text-label">Sent from this iPhone</h3>
        <Sends
          label="Sent"
          of={sent}
          none="Nothing has been sent from this iPhone."
          onOpen={openBytes}
        />
      </section>
    </>
  );
  const remove = (
    <Button size="touch" isDisabled={!hasId} onPress={() => setDeleting(true)}>
      Delete my data…
    </Button>
  );
  const links = <Links onSample={() => push("sample")} onPrivacy={() => push("privacy")} />;

  const page =
    at === "sample" ? (
      <SamplePage back={back} />
    ) : at === "privacy" ? (
      <PrivacyPage back={back} />
    ) : at === "sends" ? (
      <PhonePage title="Waiting and sent" back={{ to: "Settings", go: back }}>
        {lists}
      </PhonePage>
    ) : at === "bytes" && one !== undefined ? (
      <PhonePage title={one.title} back={{ to: "Back", go: back }}>
        <p className="ui-text-secondary">{one.when}</p>
        <CodeBlock label="Its exact bytes" text={one.bytes} />
      </PhonePage>
    ) : at === "usage" ? (
      <PhonePage title="Usage data" back={{ to: "Settings", go: back }}>
        <Card>{choice}</Card>
        {offer}
        <p className="ui-text-secondary">
          {OWN} {NEVER_SENT}
        </p>
        {links}
        {lists}
        {remove}
      </PhonePage>
    ) : (
      <PhonePage title="Settings" back={{ to: "Inbox", go: none }}>
        <PhoneSettings
          computers={[
            {
              id: "studio",
              name: "Studio Mac",
              address: "192.168.8.23",
              standing: { is: "reached" },
            },
          ]}
          onRemove={none}
          onAdd={none}
          look="phone"
          onLook={none}
        />
        <section aria-labelledby="proto-usage">
          <h3 id="proto-usage" className="phone-group-name ui-text-label">
            What this iPhone sends
          </h3>
          {variant === "b" ? (
            <List aria-label="What this iPhone sends" onAction={() => push("usage")}>
              <ListRow id="usage" textValue="Usage data">
                <RowLabel>Usage data</RowLabel>
                <RowDescription>
                  {answer === null
                    ? "Not answered, so nothing is sent"
                    : answer
                      ? "On · last sent 24 Dec"
                      : "Off"}
                </RowDescription>
              </ListRow>
            </List>
          ) : (
            <div className="phone-group">
              <Card>{choice}</Card>
              {offer}
              {variant === "a" ? (
                <>
                  {links}
                  <Button size="touch" onPress={() => push("sends")}>
                    Waiting and sent
                  </Button>
                  {remove}
                </>
              ) : (
                <>
                  <Disclosure label="What is sent">
                    <p>
                      {NEVER_SENT} {IP_SAYS}
                    </p>
                    <CodeBlock label="A day of use, with made-up values" text={PHONE_SAMPLE} />
                  </Disclosure>
                  <Disclosure label="Privacy notice">
                    <PrivacyText />
                  </Disclosure>
                  <Disclosure label={`Waiting and sent · ${waiting.length + sent.length}`}>
                    {lists}
                  </Disclosure>
                  {remove}
                </>
              )}
            </div>
          )}
        </section>
      </PhonePage>
    );
  return (
    <Frame>
      {page}
      {deleting && <DeleteDialog sheet onClose={() => setDeleting(false)} />}
    </Frame>
  );
}
