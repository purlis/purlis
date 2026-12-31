### Security

- **purlis asks before it runs the program a Kubernetes context signs in with.** Pick such a context
  on **Where**, in **Add a cluster pool** or in a pool's settings, and purlis shows the program, its
  arguments and variables, and the server, proxy and certificate it is used with. Values that may be
  a credential are left out until you press **Show**. Nothing runs on that context until you press
  **Run this program**, and purlis asks again, naming what changed, when any of it changes. In a
  terminal, `purlis pool setup --run-program <path>` says yes to the program you name by its whole
  path. A cluster pool you already have goes on working, and is asked about when you next open its
  setup or settings.
- **purlis reads only a kubeconfig that nobody else on the computer can change** when it sets a
  cluster pool up or points a chat's kubectl at a cluster, and says how to put one right. It doesn't
  use a context whose sign-in program has a line break in its name, or one that names its program
  the old way (`auth-provider`).
