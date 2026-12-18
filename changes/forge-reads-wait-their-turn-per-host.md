### Fixed

- Chats put back together after a relaunch no longer crowd a slow forge: purlis asks one host about at most 8 repos at once across every chat, asks once more about a repo the host answered 429 (after the pause it asks for, up to 3 seconds) or timed out on while its other reads answered, and stops waiting on a host that does not answer at all. The doctor's forge route row names any repo left out of a chat's route, and why.
