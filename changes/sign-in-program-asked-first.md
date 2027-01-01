### Security

- **purlis asks before Pool setup, Add a cluster pool or a pool's settings run the program a
  Kubernetes context signs in with.** It shows the program, what it is handed, and the
  server, proxy and certificate it is used with, and waits for **Run this program**. It says when a
  cluster is reached without encryption. It asks again,
  naming what changed, when any of that changes. A value that may be a credential says so and is
  shown only when you press **Show**. In a terminal, `purlis pool setup` shows the same with a short
  code, and `--run-program <path> --as-shown <code>` says yes to exactly that. A cluster pool you
  already have goes on working, and is asked about when you next open its setup or settings.
- **purlis reads only a kubeconfig that nobody else on the computer can change** when it sets a
  cluster pool up or points a chat's kubectl at a cluster, and says how to put one right. It doesn't
  use a context whose sign-in program has a line break in its name, one that names its program the
  old way (`auth-provider`), or one whose server or proxy address can't be read.
