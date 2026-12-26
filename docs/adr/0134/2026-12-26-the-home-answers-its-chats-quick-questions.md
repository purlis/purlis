# Amended 2026-12-26: the home answers its chats' quick questions itself

*Amends "Consequences": what the window decides today has to move into the home. This is the first
part of it (#10617, under #10606).*

- **The session host is given a decider**, as it is given what composes, runs, confines and saves:
  `purlis_host::Decide`, by the binary that serves the host. The host knows only the interface. It
  is written once, `purlis_core::decider`, and both the desktop's session host and `purlis serve`
  are given it.
- **It is asked before the window is.** It answers whether a chat is attended, which policy it runs
  under, what the project needs from the person, where everyone works, and which chats there are. A
  question it does not know, and a chat it was not told of, still goes to the window.
- **The home holds its own record of its chats**, in memory. The window tells it what only the
  window knows, whole as it takes the project and then as it changes (`TellHome`, protocol 1.128).
  The record goes when the host lets go of the project. Nothing new is kept on disk.
- **Attendance only goes down.** The home lowers a chat's attendance from the reports it hears, a
  window there or not, and a telling never raises it for the same chat, nor for one
  that a new window puts back only later. It answers the window with
  each chat it holds lower, and the window lowers its own.
- **An accepted policy counts only where the home can verify it.** The desktop's session host is
  purlis's app and reads the seal itself. `purlis serve` is not: it asks a window that is there,
  and with none it enforces every rule, and the refusal says nobody could check the policy.
- **The window answers a runner's chats and a project no host holds** from the same code, over
  what it holds itself. A runner is not a home, so it is told nothing.
