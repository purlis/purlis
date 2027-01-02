# Amendment, 2027-01-01: an iPhone asks and sends for itself (#10713, #10714)

Status: **proposed**, for the operator to accept by merging the pull request of #10713 and #10714. It
says how [the Usage data amendment](2026-12-27-usage-data-goes-to-posthog-eu-after-a-yes.md) holds on
the iPhone app, and where a phone differs from a computer. **Nothing a computer sends changes.**

- **The phone is a device of its own.** It asks for itself, makes its own random ID after its own yes,
  and sends for itself. Its answer, its ID and its events never pass through a computer, and it takes
  none of a computer's. So one person's phone and computer cannot be told to be one person's.
- **It works with no computer in reach.** The question comes once a computer is paired.
- **It uses the same crate**, `purlis-usage-data`, through the iPhone app's bridge: the same closed
  list, retention, rotation and one send a day at most. The crate still reaches nothing. iOS's own HTTP
  client carries the request, with no cookies, no cache and no redirect followed.
- **The sent list is the phone's network record**: each send with its day, its recipient and its exact
  bytes. The phone app has no network log.

## What a phone's events hold

A phone tells only what it sees for itself. Its events say `"device":"phone"` and `"os":"ios"`.

| Event | From a phone |
|---|---|
| Milestone | never |
| Setup blocked | never |
| Daily summary | the agents of the chats the person used from it; `chats` and `change_review`; and where the person got stuck in starting a chat, pairing a phone, change review and Settings |

- **`tasks`, `browser`, `skills`, `remote_runners` and `phone` are left out of a phone's summary.**
  A missing field means that a phone does not see it. `0` would say that none was used, which it
  cannot know. `phone` would only say again that this is a phone.
- **An active day is one the person did something in on the phone**: sent a message, started a chat,
  answered, stopped something or opened what a chat changed.

## When a phone sends

- **Only while the app is in front.** It looks as the app comes there, and every ten minutes after.
  Nothing wakes it in the background to send.
- **The first random delay stays**, of up to a day after the day it tells of.
- **The second wait is skipped, for a phone alone.** A computer that was off when its delay ended
  waits again, a short random time, so that a send does not say when it was turned on. A phone's app
  is rarely in front for that long, so with that wait it would seldom send.

## The build

- **One guard holds for both apps.** A build given `PURLIS_USAGE_DATA_KEY` stops while the privacy
  notice has a part to be completed or the address to write to is the placeholder. It moved from the
  core's build script to the crate's, which both apps build.
- **A phone build sends only if it is for a real device, in the Release configuration, with a key.**
  Any other does not ask.

## What this costs

- **A phone never says when it was first used.** With no milestones and no blocked step from it, the
  numbers say how many phones were used on a day, and not how many people got to a first use there, or
  where pairing stopped them before the question.
- **The moment a send arrives says more on a phone.** PostHog can see that moment, as any server can,
  and on a phone it is a moment the app was open, often just as it was opened. The Usage data
  amendment says the random delay keeps a send from saying when purlis was opened. On a phone the
  delay blurs which day's use is told, and blurs the moment of opening less than on a computer. What
  is sent still holds the day and never the time.
- **A phone opened seldom tells less.** What has waited 7 days is dropped, so a day's summary is lost
  when the app is not opened again within a week.
- **A team iPhone is not marked.** A computer of the purlis team is marked by a machine setting. The
  phone has no such setting, so a team phone's events count as anyone's. Adding one would add to what
  a phone sends, and is a decision of its own.
