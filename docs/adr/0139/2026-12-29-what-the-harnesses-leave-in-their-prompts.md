# What the harnesses leave in their prompts, measured 2026-12-29

Beside
[When a prompt is known again](2026-12-29-when-a-prompt-is-known-again.md),
for #10601. It changes no rule. It records what each harness does with its prompt after a key, and
which of its hooks say so.

**Measured on Claude Code 2.1.357 and codex-cli 0.147.0**, on Linux, each on a terminal of its own
with a stand-in model. Every case was run twice and gave the same hooks and the same prompt both
times. After the key, `-after` and Enter were typed: the prompt the next hook reported shows what was
left before it.

"Reported" is a `UserPromptSubmit` hook. No hook of either harness reports an interrupt.

## Claude Code 2.1.357

| When | Key | What the hooks report | The prompt afterwards |
|---|---|---|---|
| A line sent, before the first answer | Escape or Ctrl+C | the line, as it was sent; nothing at the key | **the line sent, put back** |
| During a tool call | Escape or Ctrl+C | nothing | empty |
| After some of the answer's text | Escape or Ctrl+C | nothing | empty |
| A second line sent during the turn, before the first answer or during a tool call | Escape or Ctrl+C | the second line, as it was sent | empty; the second line's turn runs |
| Words typed during the turn and not sent, before the first answer | Escape or Ctrl+C | nothing | **the words** |
| At a question about a tool call | 2, "Yes, and always allow access" to the folder | the tool's end, then `Stop` | empty |
| At a question about a tool call | 3, "Yes, and switch to auto mode" | the tool's end, then `Stop` | empty |
| At a question about a tool call | Escape | nothing | empty |
| At a question about a tool call | Ctrl+C | nothing | not shown, so not known: the question stays open |
| Words typed at rest | Ctrl+S | nothing | empty; **the words were back once the next line's turn had ended** |
| Empty, at rest | Enter | nothing | empty |
| Empty, at rest, vim's normal mode | `k` | nothing | **the last line sent**, still there after one Backspace |
| Words deleted with `dd`, vim's normal mode | `p` | nothing | **the words**, still there after one Backspace |

- The idle notice comes 60 seconds after `Stop`. None came within 100 seconds of an interrupt, before
  the first answer or during a tool call.
- With a background command still running, `Stop` names it in `background_tasks`. The idle notice
  still comes after 60 seconds, and names no work. When the command ends, a prompt nobody typed is
  reported, a task notification, and then a `Stop` that names none.

## codex-cli 0.147.0

| When | Key | What the hooks report | The prompt afterwards |
|---|---|---|---|
| Before the first answer, or during a tool call | Escape or Ctrl+C | nothing | empty |
| After some of the answer's text | Ctrl+C | nothing | empty |
| After some of the answer's text | Escape | nothing | empty; the turn was not interrupted, and the next line was not reported in the 40 seconds it was waited for |
| A second line sent during the turn, before the first answer or during a tool call | Escape | the second line, as it is taken up | empty; the second line's turn runs |
| A second line sent during the turn, before the first answer or during a tool call | Ctrl+C | nothing, the second line included | **the second line, put back** |
| Words typed during the turn and not sent, before the first answer | Escape | nothing | **the words** |
| Words typed during the turn and not sent, before the first answer | Ctrl+C | nothing | empty; the turn goes on |
| Words typed at rest | Ctrl+C | nothing | empty |
| At a question about a tool call | 2, "Yes, and don't ask again" for such commands | the tool's end, then `Stop` | empty |
| At a question about a tool call | 3, "No, and tell Codex what to do differently" | nothing | empty |
| At a question about a tool call | Escape or Ctrl+C | nothing | empty |

- **A line sent during a turn is reported when Codex takes it up**, not when it is sent.

## Not measured, or not proven

- **Voice**: it needs a microphone and a sign-in.
- **A `Stop` that is lost**: nothing was made to lose one.
- **Enter on a suggested prompt**: Claude Code drew no suggestion, so whether Enter sends one is not
  proven.
- **The other options of a question**: 1 and 4 ("No") in Claude Code, 1 in Codex.
- Any other harness, and either of these on macOS or Windows.

## What holds it

CI runs these on Linux, on the versions purlis supports, so a version that behaves otherwise turns it
red. For Claude Code: an interrupt before the first answer, Ctrl+S, and vim's `k`. For Codex: Ctrl+C with a
second line sent during the turn, and Escape with one before the first answer. The rest is measured
by hand:
`what_its_keys_leave_in_a_prompt.rs` and `what_its_keys_leave_in_its_prompt.rs`, under
`crates/purlis-core/tests/it/`, each say how.
