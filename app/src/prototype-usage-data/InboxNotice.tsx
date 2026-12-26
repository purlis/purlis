// PROTOTYPE (#10705), surface 2: the one-time Notice for people who already answered about reports.
import { useState } from "react";
import { Notice, NoticeList } from "../Notice";
import { SettingRow } from "../settings/components";
import { Dialog } from "../ui/dialog/Dialog";
import { PanelSectionTitle } from "../ui/panel/Panel";
import { NEVER_SENT, USAGE_SAYS } from "./content";
import { Settings } from "./Settings";
import {
  PrivacyDialog,
  ReadMore,
  readingProps,
  SampleDialog,
  UsageChoice,
  useReading,
  type Answer,
} from "./shared";

const DISMISS_SAYS =
  "This counts as Don't send, and purlis will not ask again. Settings › You › Usage data still turns it on.";
const SHORT =
  "purlis can send usage data, if you say so. Nothing is sent now, and your answers about reports stay as they are.";

function Ask({ onSave, onClose }: { onSave: (yes: boolean) => void; onClose: () => void }) {
  const [value, setValue] = useState<Answer>(null);
  const at = useReading();
  if (at.reading) return <Dialog {...readingProps(at, "Back to your choice")} />;
  return (
    <Dialog
      title="Choose whether purlis may send usage data"
      description="You can change it later in Settings › You › Usage data."
      onClose={onClose}
      initialFocus="dialog"
      cancel={{ children: "Not now" }}
      main={{
        children: "Save",
        variant: "secondary",
        byReturn: false,
        isDisabled: value === null,
        tooltip: value === null ? "Choose Send or Don't send first." : undefined,
        onPress: () => value !== null && onSave(value),
      }}
    >
      <SettingRow
        label="Usage data"
        help={USAGE_SAYS}
        grouped
        control={(ids) => <UsageChoice ids={ids} value={value} onChange={setValue} />}
      />
      <div className="proto-more">
        <p className="ui-text-secondary">{NEVER_SENT}</p>
        <ReadMore at={at} />
      </div>
    </Dialog>
  );
}

export function InboxNotice({ variant }: { variant: string }) {
  const [said, setSaid] = useState<string>();
  const [open, setOpen] = useState<"sample" | "privacy" | "ask" | "settings">();
  const close = () => setOpen(undefined);
  const answer = (yes: boolean) => {
    close();
    setSaid(yes ? "Usage data is on." : "Usage data is off. purlis will not ask again.");
  };
  if (open === "settings") return <Settings variant="a" state="unanswered" />;
  const usage =
    said !== undefined ? (
      <Notice
        key="said"
        cause="usage-data-said"
        link={{ label: "Open Usage data settings", onPress: () => setOpen("settings") }}
        onDismiss={() => undefined}
      >
        {said}
      </Notice>
    ) : variant === "a" ? (
      <Notice
        key="a"
        cause="usage-data"
        title="May purlis send usage data?"
        consent
        fixes={[
          { label: "Send", onPress: () => answer(true) },
          { label: "Don't send", onPress: () => answer(false) },
          {
            label: "See what's sent…",
            opens: { id: "proto-sample", open: open === "sample" },
            onPress: () => setOpen("sample"),
          },
          {
            label: "Privacy notice…",
            opens: { id: "proto-privacy", open: open === "privacy" },
            onPress: () => setOpen("privacy"),
          },
        ]}
        onDismiss={() => answer(false)}
        dismissSays={DISMISS_SAYS}
      >
        {USAGE_SAYS} {NEVER_SENT}
      </Notice>
    ) : variant === "b" ? (
      <Notice
        key="b"
        cause="usage-data"
        fixes={[{ label: "Choose…", onPress: () => setOpen("ask") }]}
        onDismiss={() => answer(false)}
        dismissSays={DISMISS_SAYS}
      >
        {SHORT}
      </Notice>
    ) : (
      <Notice
        key="c"
        cause="usage-data"
        link={{ label: "Open Usage data settings", onPress: () => setOpen("settings") }}
        onDismiss={() => answer(false)}
        dismissSays={DISMISS_SAYS}
      >
        {SHORT}
      </Notice>
    );
  return (
    <main className="proto-window proto-beside">
      <aside className="proto-inbox" aria-label="Inbox">
        <h2 className="ui-text-heading">Inbox</h2>
        <section className="inbox-notices" aria-label="Notices">
          <PanelSectionTitle level={3}>Notices</PanelSectionTitle>
          <NoticeList>
            {usage}
            <Notice
              cause="stale-clone:docs"
              fixes={[{ label: "Switch to main", onPress: () => undefined }]}
              onDismiss={() => undefined}
            >
              docs is on spike/search, not main.
            </Notice>
          </NoticeList>
        </section>
      </aside>
      {open === "sample" && <SampleDialog onClose={close} />}
      {open === "privacy" && <PrivacyDialog onClose={close} />}
      {open === "ask" && <Ask onSave={answer} onClose={close} />}
    </main>
  );
}
