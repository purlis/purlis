# The window asks its session host whether a prompt is empty, 2026-12-30

Amends
[A prompt is known to be empty by proof](2026-12-29-a-prompt-is-known-to-be-empty-by-proof.md) and
[When a prompt is known again](2026-12-29-when-a-prompt-is-known-again.md), for #10601.

Until now a phone's message was typed by the window's own copy of what a prompt holds. A window that
came back after a crash had not seen the keys typed before, so it refused every message until the
person sent a line at that chat. The session host had seen them, and nothing asked it.

## Who decides

**The window keeps its own rule. The host's word is added to it:**

| The window says | The host says | The message |
|---|---|---|
| Empty | Empty, or not known | is typed |
| Empty | Something is there | is not typed |
| Not known, and it did not follow the chat from its start | Empty | is typed |
| Not known, and it did not follow the chat from its start | Anything else | is not typed |
| Anything else | Not asked | is not typed |

- **The host says *empty* only if it saw every key since the chat's program started.** One key it
  missed, or a chat it took back from the last host, and it never says so again in that run.
- **It says *something is there* only when it is sure**: words were typed at the prompt, or purlis put
  a prompt there. Its *not known* never holds a message back that the window would have sent.
- **A terminal or a second link may type into a chat too.** The window's copy misses those keys and
  the host's does not, which is why the host may overrule a window that says *empty*.
- **The host looks and types in one step**, under the lock it types every key with, so no key can come
  in between.
- **Where the host can't be asked, the window's rule stands alone**, as before: a chat on a runner, or
  a host older than session protocol 1.138.
- **The window waits three seconds for the host's word**, and no answer is *not known*: the phone is
  answered within 30 seconds, and the host is asked more than once in them. An answer lost once the
  line was sent is different: the line may have been typed, and is never said not to have been.

Only the window's own link that holds the project may ask, or type this way. A phone, a hook, a chat,
a linked device and a runner may not. The phone is told what it was told before, and never that
somebody typed in another place.

**This is the steward's ruling, and the person may overturn it**: a phone's message may go through
after the window crashed and came back, if the host saw every key and knows the prompt to be empty. If
it missed any, the message is not typed.

## Words put aside

These rules now hold for the window's copy and the host's alike. After a Ctrl+S, the second line
counts only if **every key of it** was typed after the first line's turn was over, and only the
harness's word that it sits idle says that it was. In a Claude Code chat, a quiet minute does not
count as that word.

**Codex and opencode never say that they sit idle, so for them a quiet minute at rest still counts.**
This rests on one thing: neither has been seen to put words aside with Ctrl+S. A harness found to do
it gets the strict rule. Where the harness is not known, the strict rule holds.

## A letter taken back

After an Escape, the person's or purlis's own to stop a turn, a prompt whose last letter was taken
back is not known to be empty until the person sends a line. This holds for the rest of the chat's
run.

## What proves a prompt empty, more exactly

- **A run's first report counts**, and so does the first after `/clear`. The host hears both before
  its board does.
- **Lines not yet reported are let go of once the harness says that it sits idle.** Built-in commands
  are never reported, and would otherwise fill the 32 places. Past 32, nothing is proven until then,
  and no longer for the rest of the run. For Codex, a quiet minute at rest stands for that word here
  too.
- **A line that could not be followed whole is known by its turn**, where it was the only line that
  waited for one. It proves nothing itself, and is in no later line's way.

## When the words being typed are held

The amendment of 2026-12-29 said that they are never held while the harness may show a question. That
was too strong. **What holds is this:**

- None are held from the moment a hook says that the harness asks something until the chat's own turn
  ends with none of its work out, or its session starts anew. A prompt reported in between changes
  nothing: it may be a line sent before the question.
- None are held after a line that starts with `/`, or that was not followed whole, until that very line
  or a later one is reported, or the session starts anew. Another prompt's report changes nothing.
- **A dialog that no hook tells of, and that no line of the person's opened, is not known to the
  host.** What is typed there is held as a line would be, in memory alone, until Enter.
