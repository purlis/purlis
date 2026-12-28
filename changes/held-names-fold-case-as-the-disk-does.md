### Security

- **The names a sandboxed chat may not write are matched as the Mac's disk matches them**, by
  Unicode's case folding and not only ASCII's: `.vſcode`, with a long s, is held as `.vscode` is
  (#10736).
- **A sandboxed chat can no longer write `mise.lock`**, which says where mise downloads each tool
  from. It is held as `mise.toml` is, and you can update it in your own terminal (#10736).
