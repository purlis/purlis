### Security

- **A chat's forge route is its own project's, whatever its number.** Each project numbers its
  chats from its own count, but the app kept every open project's forge routes by that number
  alone. With two projects open, a chat could be matched with the route of the other project's
  chat of the same number, and one chat's end could stop the other's route or leave its own
  behind. Routes, sign-in notices and pushes that wait for you are now kept by project and
  number (#10400).

### Fixed

- **A chat that loses its forge route to another chat's end gets it back.** When a chat's number
  had just been another chat's, and that chat's program ended as this one started, purlis stops
  the new chat's forge route to be safe, and said so only in its log. The chat is now owed a
  restart on its conversation, taken at its next pause, which gives it a new route and tells it
  why (#10400).
