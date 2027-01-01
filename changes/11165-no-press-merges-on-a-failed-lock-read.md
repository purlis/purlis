### Security

- **Merge does nothing while purlis can't read the rules that protect the base branch.** If the row
  already said purlis could not tell whether the base is protected, and the forge failed to give the
  rules again when you pressed Merge, purlis merged on the required checks alone. It now does
  nothing, says why the forge did not give them, and keeps your answer for the next press (#11165).
