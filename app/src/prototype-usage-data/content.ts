// PROTOTYPE (#10705). The words and the made-up data every variant shares. Nothing is sent.

/** The ticket's wording, word for word. */
export const USAGE_SAYS =
  "At most once a day, purlis sends which main features you used and roughly how often, where setup got stuck, and your purlis and OS versions. It goes to PostHog in the EU, for EasyDMARC, Inc., under a random ID for this device.";
export const NEVER_SENT =
  "Never sent: your code, your chats, file paths, project or workspace names, or secrets.";
export const IP_SAYS =
  "PostHog sees your IP address when purlis connects. It is not stored, and not used to find where you are.";
export const WEEKLY_SAYS =
  "Once a week, the update check reads a file whose downloads are counted, in place of the usual one. It sends no ID and adds no request.";
export const DNT_SAYS =
  "Nothing is sent: DO_NOT_TRACK is set where purlis was started, and it wins over your answer here. Unset it and start purlis again to use your answer.";

export const ID = "7c1e9b52-4f0a-4d3e-9a68-2b5d7f13c0e4";
/** Not decided yet: the ticket names no address. */
export const WRITE_TO = "address-to-be-decided@example.com";

const day = (date: string, uuid: string, chats: string, tasks: string) =>
  JSON.stringify(
    {
      api_key: "<purlis's project key>",
      batch: [
        {
          event: "daily summary",
          uuid,
          distinct_id: ID,
          timestamp: date,
          properties: {
            format: 1,
            purlis: "0.52.0",
            channel: "stable",
            os: "macOS 26",
            device: "computer",
            agents: ["Claude Code"],
            chats,
            tasks,
            browser: "0",
            skills: "1",
            change_review: "0",
            remote_runners: "0",
            phone: "0",
            $process_person_profile: false,
            $geoip_disable: true,
          },
        },
      ],
    },
    null,
    2,
  );

export type Send = { id: string; title: string; when: string; bytes: string };
export const WAITING: readonly Send[] = [
  {
    id: "w1",
    title: "Summary, 26 Dec",
    when: "Next daily send",
    bytes: day("2026-12-26", "0b7e2f10-93d1-4c55-8a1e-6f2d90ab7c31", "2–5", "1"),
  },
];
export const SENT: readonly Send[] = [
  {
    id: "s1",
    title: "Summary, 23 Dec",
    when: "Sent 24 Dec",
    bytes: day("2026-12-23", "4d20c8aa-1b6f-47e3-b0c9-55e1f7d2a690", "6+", "2–5"),
  },
  {
    id: "s2",
    title: "Summary, 22 Dec",
    when: "Sent 23 Dec",
    bytes: day("2026-12-22", "91fa3c07-e842-4b7d-9d36-0c8b12e4f75a", "2–5", "0"),
  },
  {
    id: "s3",
    title: "First chat answered",
    when: "Sent 21 Dec",
    bytes: day("2026-12-20", "c6b51e93-70d4-4a28-8f0b-e3a97d64120c", "1", "0")
      .replace("daily summary", "milestone")
      .replace(/"agents"[\s\S]*"phone": "0",/, '"milestone": "first chat answered",'),
  },
];
export const USAGE_SAMPLE = SENT[0].bytes;
export const PHONE_SAMPLE = USAGE_SAMPLE.replace('"computer"', '"phone"')
  .replace("macOS 26", "iOS 26")
  .replace('["Claude Code"]', "[]");

export const CRASH_SAMPLE = JSON.stringify(
  {
    event_id: "9f1c2a7b",
    level: "fatal",
    release: "purlis@0.52.0",
    environment: "stable",
    exception: { type: "panic", value: "could not read [path] for [workspace]" },
    culprit: "crates/purlis-core/src/plane.rs:120:9",
  },
  null,
  2,
);
export const DRAFT_SAMPLE = JSON.stringify(
  {
    event_id: "7a2b",
    level: "info",
    tags: { written_by: "agent", reviewed_by_the_person: true, harness: "claude" },
    message: "purlis worktree update refuses a clean branch",
  },
  null,
  2,
);

/** Placeholder text: the real notice is not written yet. */
export const PRIVACY: readonly { head: string; says: string }[] = [
  {
    head: "What this covers",
    says: "Usage data and crash reports, on this device. Each is sent only if you say yes to it.",
  },
  { head: "What usage data is", says: USAGE_SAYS },
  { head: "What is never in it", says: NEVER_SENT },
  { head: "Your IP address", says: IP_SAYS },
  {
    head: "How long it is kept",
    says: "Up to 14 months. The random ID is replaced after 13 months.",
  },
  {
    head: "Stopping, and having it deleted",
    says: "Turn it off in Settings › Usage data at any time. Delete my data there gives you your ID and where to write.",
  },
];
