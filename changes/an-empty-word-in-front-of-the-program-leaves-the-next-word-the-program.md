### Security

- A command whose first word is an expansion that is empty where its variable is unset
  (`$a cat <vault>`, `${a}`, `$a$b`, `"$a"cat`, `$a ${x:-git} commit --no-verify`) is now read
  by every guard as the command the words after it make, as the shell runs it. Before, the
  expansion was read as the program and the vault read, the forbidden flag or the merge behind
  it passed.
