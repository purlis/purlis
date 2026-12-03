### Fixed

- **A browser login refused for its vault now raises that vault's Allow.** A chat whose persona
  names a login's vault only in its own file was told to have you press Allow on a vault notice
  that was never shown. purlis now raises that notice itself, once per chat and vault, and tells
  the chat it is waiting in the window, for a chat on a pool's runner too. Press Allow and the
  chat's next `browser_login` goes ahead. Where policy forbids Allow, the chat is told the notice
  offers none. A Secret ask into a vault the chat's persona may not use now offers that same Allow,
  never a fill you can only decline. A task whose question is still open is told what closes it,
  so a second question is no longer a dead end.
