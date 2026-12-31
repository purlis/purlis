# Amendment, 2026-12-31: a milestone is told on whatever day it first happens (#10957)

Status: **proposed**, for the operator to accept by merging #10957's pull request. It replaces one
limit of [the list of 2026-12-27](2026-12-27-usage-data-goes-to-posthog-eu-after-a-yes.md), the first
answer that came after a reopening on a later day and was never told, and the cost that
[the blocked steps' amendment](2026-12-29-a-blocked-setup-step-is-told-until-the-first-answer.md)
took from it. It adds no event and no field.

Usage data asks where new people stop. *Never got there* and *got there on day two* must not look the
same.

- **What may have happened unrecorded is judged at the yes, and again only after a time purlis was
  not recording.** It is no longer judged each time purlis starts.
- **Any other milestone is told whenever it first happens**, on any later day, while the yes stands.
  So a setup step that is blocked is also told on a later day, until the first answer.
- **purlis was not recording** while `DO_NOT_TRACK` was set, the answer was a no or none, the yes was
  to other terms, the kept state could not be read or written, or a build ran that has no recipient or
  does not know that milestone. After one, what may have happened is noted as passed, by the rule
  that stood before.
- **Where purlis cannot tell, it still counts the milestone as passed.** A missing number is better
  than a wrong new person.

## How a time of not recording is noticed

A purlis that does not record often cannot write that down: it may be older than this, or unable to
read the state. So the proof is the other way round.

- **A file says that nothing went unrecorded** (the watch), with the milestones the build that records
  knows. Where it is missing or does not read, there was a gap. Any build from this one on that runs
  and does not record deletes it. That needs neither a state it can
  read nor room on the disk. Where the folder refuses the delete, the file is emptied, which reads
  as none.
- **A build that records writes the milestones it knows, and no others.** A newer build then finds its
  own milestone missing, and judges that one alone.
- **An older build leaves a mark without knowing it.** Every build writes when it opened a project
  into the machine's own list of projects. Only pairing a phone is reached without opening one, and
  leaves a file of its own for good, which purlis looks for whether there was a gap or not. The watch keeps the times it has seen. One that is not
  there, and that the running purlis did not write, is another build's, and counts as a gap. purlis
  notes the times it finds in the same act that writes over them.
- State kept by a build from before this has no watch, so it is judged cautiously once.

The watch and its times stay on the device. A no deletes them.

## What this still misses

- **An older build that opened its projects before, and stays open beside a newer one**, leaves no new
  mark when a milestone is reached in it. On a device more than a day old everything but the phone
  was passed as its first mark was found.
- **An older build that opens a project, reaches a milestone in it and takes it off the list** before
  this one runs again leaves no mark at all, or only one that was there before.
- **A milestone purlis was told of and did not keep**, because it was killed at that moment or the
  clock was behind, is told the next time it happens. The same is so of a chat that answers while no
  window is open. The person was new, and the day is late.
- **A gap purlis only suspects costs numbers**: a project opened just before a crash, or before purlis
  is quit during a send, or by one of two purlises that both record, may be taken for one.

## What was rejected

- **A note of each run in the kept state.** An older build does not write it, and one that cannot read
  the state must not write to it.
- **A time purlis last recorded, held against the times of the project's own files.** purlis writes
  those as it quits, after it last recorded, so every ordinary quit would look like a gap.
