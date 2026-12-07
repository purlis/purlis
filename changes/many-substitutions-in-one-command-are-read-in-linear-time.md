### Fixed

- A command that holds many substitutions, each with a heredoc in it (`x=$( cat <<A ; cat <<A )` repeated), no longer makes the guards read it in the square of its length. They read all the words before each substitution again to ask whether the command runs what it is handed; each is now read once, with the same verdicts (#8861).
