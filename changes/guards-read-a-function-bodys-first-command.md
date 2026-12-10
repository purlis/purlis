### Security

- **The git and dispatch guards read the first command of a function's body.** A shell reader
  hands a function's definition over as one command whose first word is the function's name, so
  the guards of project git, branch-folder git, a reset of the plane's root, a clone's update
  and purlis's own alone-in-its-call commands read the name and never the body's first command.
  Each now reads it, wherever the function is defined, and a move that opens a body is followed
  where the body's next commands run. The plane-root branch guard reads a body as run from where
  the line is, as well as from anywhere. The read-only reading of a substitution's commands
  holds only where every git on the line is spelled out, past a function's definition and its
  wrappers, and no git there has an operand the shell fills in. `git branch` given a name counts
  as making that branch whatever it is sorted or printed by (part of #7056).
