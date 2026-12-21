# The snapshot carries what the Chats tab needs, 2026-12-21

Amends [ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) §2, for
#10098: what a snapshot and its changes carry in client protocol 1.4, so the phone's Chats tab
(`docs/phone-app-design.md`, *What the home would send*) can group, order and mark its rows.

- **On each chat:** its workspace (by the name it is filed under, and that name masked), the chat
  that started it (by the id the home lists it by), its kind (`chat` or `task`), its Chat state
  (one of ADR 0121's eight, as the window's mark has it), when it last did something in the
  home's time, the first line of what it said last, its persona and harness, its branch, and how
  many files and lines that branch changed.
- **On each ask:** the chat that asks, by the id the home lists it by, so the phone opens it
  without matching by project and number.
- **In the snapshot:** each project a window of the home shows, with or without a chat now, by
  its id and its masked name; and the computer's name (ADR 0136 as amended today). A change of the
  projects is a change of its own.
- **Every one is optional.** A home sends one only where it knows it, and a client draws only what
  it is sent: no field is made up where the window said nothing.
- **Nothing reaches a phone that the existing rules would not give it.** What is the plane's own
  (a workspace, a persona, a harness, the chat that started another) is given for every listed
  chat, masked as a project's name is. What a chat said or changed (its line, its branch, its
  counts) is given only where a read of the chat would be sent, and its line only where the window
  heard it said since this start, as a finished chat's line is.
- **A client before 1.4 is sent none of it**, and no change of the projects: the home cuts each
  frame to what the client's version has, so a 1.3 phone reads a 1.4 home as it read a 1.3 one,
  and a 1.4 phone reads a 1.3 home with each new field absent.

**What the first version leaves unsaid.** The Chat state and the time of a chat's last move are
derived in the window's page alone (`shownState.ts`, its chat clock), and a branch's counts are
known only by reading its whole change, so the window says none of the three yet. The fields are
in 1.4 so that saying them later needs no new version.
