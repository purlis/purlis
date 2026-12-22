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
  one, under a name with the time. The new one takes its name in one step where the file system has
  second names for a file. This holds for a file that is not its shape, is not text, or that this
  user may not read. Any other failure to read, such as the disk's, still writes nothing.
- **The new file says one was set aside** (`answers_set_aside`). The mark is in the file itself, so
  it follows the file where a project moves.
- **Every line and every host list waits** until the person answers it here again.
- **No desktop's word is taken for a line with no answer here** while the file does not read or the
  mark is there (`local::answers_unread`). A line answered again here is as answered.
- **The window says so** in the project's view and in Settings › Sandbox, with Open Sandbox
  settings, while a persona still waits. The Notice grants nothing.

## The mark stays

Which lines were refused is not known, and one of them may be a line the project does not list now.
So the mark is not taken out once the lines listed today are answered: a line listed later with no
answer waits here too. A machine that arms by desktops' words alone therefore arms no unanswered
line after its file was damaged. The person there answers the lines, or deletes this machine's file
for the project, which gives up every other answer in it.

## What stays

- The vault grants that read are carried over (#5906), and nothing else is.
- purlis never reads a file set aside. It is there for the person.
