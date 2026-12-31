# Amended 2026-12-22: persona answers that cannot be read are set aside

*For #10239. Amends the two amendments that keep a persona's Allow one tool line at a time
(2026-12-21, 2026-12-22).*

## The problem

This machine's file for a project keeps the person's Allow and Refuse of each persona's hosts and
tool lines. A file that could not be read armed nothing, and the next write, such as a chat start's
count, started it again with the vault grants alone. Every answer was gone, the refusals too, and
nobody was told. From then on the file read, so a desktop's start word could arm a line the person
had refused here.

## What changes

- **The file is set aside, never written over.** The next write keeps it as it was beside the new
  one, under a name with the time. The new one takes its name in one step where the file system can
  give a file a second name or swap two names. Where it can do neither, the file is missing for a
  moment. This holds for a file that is not its shape, is not text, or that this user may not read.
  Any other failure to read, such as the disk's, still writes nothing. The newest five are kept.
- **The new file says one was set aside** (`answers_set_aside`). The mark is in the file itself, so
  it follows the file where a project moves.
- **Every line and every host list waits** until the person answers it here again.
- **No desktop's word is taken for a line with no answer here** while the file does not read, the
  mark is there, or the file is missing with one set aside beside it (`local::answers_unread`). A
  line answered again here is as answered. The runner's log names the file and the ways out, and
  its refusal of such a tool tells the chat why, since the desktop shows the line allowed.
- **The window says so** in the project's view and in Settings › Sandbox, with Open Sandbox
  settings, until everything that waited has been answered once (`answered_again`). A line listed
  after that is new and is asked about as any other. A file damaged later is said again. The
  Notice grants nothing.

## The mark stays

Which lines were refused is not known, and one of them may be a line the project does not list now.
So the mark is not taken out once the lines listed today are answered: a line listed later with no
answer waits here too. A machine that arms by desktops' words alone therefore arms no unanswered
line after its file was damaged. The person there answers the lines, or deletes this machine's file
for the project and every one set aside beside it, which gives up every other answer in it.

## What stays

- The vault grants that read are carried over (#5906), and so are the pairs an older build's file
  says never to dispatch. Nothing else is.
- purlis never reads what a file set aside holds, only that there is one. It is there for the
  person.
