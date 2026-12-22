### Changed

- **A persona's one Allow is of the lines it showed.** The Allow on its Notice, in Asks and in
  Settings › Sandbox carries the hosts and tool lines that waited as it was shown, and allows
  those alone. Always allows the line it wrote, and Undo takes back that line's Allow and leaves
  every other line as you answered it.
- **A chat started from another machine decides each of a persona's tools by its line.** A line you
  allowed or refused on this machine keeps that answer. One you have not answered here follows the
  machine that started the chat. A line you refused stays refused while the file does not list it.

### Fixed

- **Your answer to a persona's tool line can be taken back while the line is not listed**, such as
  while the project's file does not list the persona. The Allowed list shows it by the tool's name,
  with Remove.
- **Allowing a persona's tools while a policy locks its hosts keeps your Allow of the hosts**, so
  they do not ask again when the policy lifts (#10208).
