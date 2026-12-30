# Amendment, 2026-12-29: an active day is one the person did something in (#10711)

Status: **proposed**, for the operator to accept by merging #10711's pull request. It says what the
*Daily summary* of [the list of 2026-12-27](2026-12-27-usage-data-goes-to-posthog-eu-after-a-yes.md)
counts, which that list leaves open. It adds no event and no field to it.

- **A day is UTC's**, as every event's is. A change of time zone therefore changes no day. The cost:
  one evening's work far from UTC can fall on two days.
- **A day is active once the person did something in it**: sent a line to a chat or their own shell,
  answered a harness's prompt with a digit,
  started a chat, answered an ask in the window, opened a browser, sent it somewhere or took it over,
  opened a branch's or a task's changes; or, from their phone, started a chat, wrote to one or
  answered its ask. Agents working
  alone, or purlis left open, make no day active, and neither does a tab that purlis opens with. The cost: a day of only reading is not told.
- **What agents did is counted, and told only for an active day.** A task or a browser is used
  whether the person or their chat reached for it.
- **A count is of different things in the day**, so a restart or a crash counts nothing twice:

  | Count | A thing | Counted as |
  |---|---|---|
  | agents used | an agent | its chat or task starts, or the person sends it a line |
  | chats | a chat that is no task | it starts, or the person sends it a line |
  | tasks | a task | its chat starts |
  | browser | a browser | a chat acts in it, or the person opens it, sends it somewhere or takes it over |
  | skills | a run of a skill | it opens |
  | change review | a branch | the person opens its changes, or those of a task that worked on it, in the window |
  | remote runners | a chat on a runner | it starts, or the person sends it a line |
  | phone | a chat | the person starts it, writes to it or answers its ask from a phone |

  A chat that purlis puts back by itself, at a restart or as it wakes one, is not used by that.
- **The device never keeps more than six of a kind.** A thing is kept as part of a digest of its id,
  until its day is over. The digest is never sent.
- **Where purlis cannot tell, it counts nothing.** Days only go forward: while the clock is behind
  the last day counted, nothing is counted, and a day later the clock is believed.
- **A no keeps one thing more**: the last day that was counted, so that a yes on the same day makes no
  second summary of it. The 2026-12-27 amendment keeps the no, the milestones and the day of the last
  send. This day too stops a repeat, and is never sent.
- **A day that cannot be told in time is lost**, by the rules the 2026-12-27 amendment set: one a
  week old when purlis next opens, or still waiting a week later; and one not yet sent when the ID is
  replaced after 13 months. A clock a week or more ahead, even for one look, loses the day too.
