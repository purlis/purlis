# Amended 2026-12-29: a stop is carried out in the home

*Amends "Consequences": what the window decides today has to move into the home. This is part of
#2226, under #10606. It follows the record of 2026-12-28, "a report is settled in the home where no
window is there".*

**The person presses in the window, and the home carries the press out.** The home types the last
line, sends Escape, keeps the clocks, ends the program and tells the chat that asked, whether or not
the window is still there. The window draws what the home says. The rules are the ones the window
had (`purlis_core::stops`, `purlis_core::taskreport::comes`), and one piece of code carries them out
on either side.

## A press

- **A press has an id, and names each chat by its lasting id and its program**, deepest first, as
  the question to the person named them. A program's id is new each time a chat starts. A chat that
  is gone, or was started again since, is left out: a late press never stops the new run. The same
  program is the same run, also where the chat had no lasting id yet as it was pressed.
- **It says the way** (ask for a report, or now) **and whose it is**: the person's, a limit the
  person set, or the cancel of the chat that asked.
- **It is told at once**, on its own, and not with the next change of the chats' facts.
- **One side carries out each chat of a press.** The home answers for each chat the press names: it
  took it, or it did not. Those it did not take, and all of them where there is no home that can, the
  window carries out as before. A chat the answer leaves out is asked for again, so none is left to
  nobody and none is done by both. A runner's chats and a home from before this are always the window's.
- **One side carries out all of a press that is new**, so its chats end deepest first: where the home
  cannot finish one of them, all are the window's. A chat the home was stopping already stays the
  home's. Such a press for a report begins nothing more on it, and one for now ends it.
- **What the home cannot finish yet is the window's**: a chat whose program it does not run; a
  hibernated one, and a task that waits on its request, whose stop puts it to sleep, as only the
  window can do that; a handed-off one, as the word of its stop goes on no task's record, which is
  all the home writes; and a cancel, which comes to the home in a step of its own.
- **Whatever is pressed on a chat the home is stopping is the home's**, a cancel too, which it refuses.
  So the two sides never both act on one.
- **A window or a home from before 1.136 changes nothing**: such a window tells no press, and such a
  home answers with no word of stops, so the window carries each stop out. Neither takes a chat as
  stopped for a field it does not know.
- **The same press twice has one effect.** The home answers a press it has with how far it is: no
  second line, no second Escape, no new clock. Another press by the person on a chat that is
  stopping has an id of its own, and ends the chat there and then, as today. A limit's press on such
  a chat does nothing more, as today. A task below it that is not stopping yet gets an
  ordinary stop.
- **What the home said it took is carried out.** Where it can start no thread for it, it does so before
  it answers.

## When the window hears nothing

- **The window asks again by the same id** after 2 seconds, and as soon as it holds the project
  again where its link ended. It does not carry the press out itself meanwhile: the home may have.
- **It is the window's only once a home says that it did not take it, or no home is left.**
- **After 10 seconds with no answer the person is told** that the stop has not been taken yet, and
  that pressing again ends the chat now. The window draws "stopping" only for a stop that was taken.
- **"Now" waits for no answer.** The window sends the end of each program right behind the press, on
  the same link, as it does today. It names the program, never the chat's number, so it ends none
  started since, and ending a program that has ended does nothing. The home has read
  the press first, so it knows whose end it is and says the one word to the chat that asked.

## Who is believed

- **A press comes only over the link of a window that holds the project**, on the frame the window
  tells its chats' facts by. Nothing on the hook socket reads as one, no phone and no linked window
  can send one, and the frame is in no grant.
- **The home checks a cancel itself**, by what the window told it of the chat: it is a task, and the
  chat that asked for it, by number and lasting id, is the one that cancels. A cancel takes that
  task alone, as today. The tasks it started go on.
- **A person's stop takes over a cancel under way**, and no cancel begins on a chat being stopped.

## What the line is typed into

- **The checks are today's.** Nothing is typed into a chat that shows a prompt or has a permission ask
  open, in the window or held in the home, whose harness purlis
  types nothing into, that was not heard from, or that has had a key of the person's since its turn
  last began or ended. The home follows those keys itself. Bytes that do not say whose they are
  count as the person's, and so do the keys of a chat whose earlier ones this home did not see.
- **Where the line may not be typed, the outcome is today's**: a stop ends the chat as it stands,
  and a cancel waits for the turn to end or for its bound.

## Locks

- **The settling lock is held to decide, never to act.** What a press asks for is noted under it and
  carried out after it is let go, so no line is typed, no Escape waited for and no clock run under
  it. A report that comes meanwhile finds the chat stopping, and is its stop's one report.
- **That word is written on disk under the settling lock**, as every report settled at home is. So a
  press may wait for it, and the host reads a press on none of its runtime's own threads: no other
  command waits with it.
- **The word to the chat that asked is left before the program is ended**, and the chat counts as
  stopping until it has ended. So it starts no chat in between, and is told of once.

## When a step is taken

- **A stop goes on once the board has moved, never as the line that moves it comes.** With a window
  there its word that it made the move has the home look, and with none there the host's own board says
  so once it has. A line handed to a window that went before it replied counts as one of the second.
- **A window that takes the project tells its chats a moment later, and no stop is looked at until it
  has.** What the chats did meanwhile is looked at then, a report sent meanwhile waits, and a clock that
  ran out waits too: 10 seconds at most, after which the stop goes on by what the last window told.
  Where that window goes first, the stop goes on at once.

## Restarts

- **The window goes right after the press.** A press the home has read is carried out to the end
  with no window there. One it has not read is nobody's, and the chat runs on, as it does today
  where the window goes before the press is recorded.
- **The window comes back in the middle.** The home tells it each stop under way and how far it is,
  and each that ended meanwhile, by its number and its lasting id, until the window says it knows it.
  The window begins nothing.
- **The home starts again in the middle.** A chat whose program ended with the home has ended, and
  is settled as such. For one whose program ran on, the last home kept the press, how far it was and
  its deadline with what else it keeps of that program for the next: in memory alone, never in a
  file, and before the line was typed. The next home types nothing again, and ends the chat as its
  turn ends or at the same deadline. It ends at once one that was to end now, and takes no second
  report from one that had sent its own. Chats of one press are no longer held to deepest first then: a
  word for a chat that has ended is kept for its workspace. With no window since, it knows of no
  chat whose task it is, so it ends the program and leaves the word owed on the dispatch's record,
  as for any end nobody saw.
- **What is kept of a press is ids, its way, its step and its deadline.** It holds no text of the
  chat, and its debug output prints none of it.
- **Where nothing was kept**, the home says that it does not know how far the press was: the window
  names the home it first told, and this is another. An end now is carried out all the same, as it
  types nothing. The window that pressed for a report then types nothing either: it holds the
  deadline of the first press, and ends the chat as its turn ends or then.
- **Where nothing was kept and that window is gone too, nobody holds the deadline.** The stop is lost
  and the chat runs on. The next window shows it as running with no stop under way, never as
  stopped, and the person presses again. Where a record of the press is to be had, that window says
  once that the stop did not happen. Today only a limit leaves one, on the dispatch's record.

## What the window is told

- **"The home moved" carries nothing.** It has the window ask what the home holds. It is sent at
  most once every 100 ms for a project, and the last change is always followed by one. A window with
  no room for one is passed over and keeps its link.
- **What the home holds is the truth**, so a lost one costs a moment: the window asks every 3
  seconds while a stop is under way.

**Not here:** a stop or a cancel asked for while no window is there. Neither is taken, as today. The
clock of the limits the person set stays with the window.
