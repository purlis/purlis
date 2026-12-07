### Fixed

- A command line made of many unclosed commit-message heredoc openers (`git commit -m "$(cat <<'EOF'` repeated, with no closing line) no longer makes the guards read it in the square of its length: at 64 KB the hook-skip guard took about 10 s and the leak guard over a minute, and both now answer in well under a second, with the same verdicts (#8861).
