### Security

- **purlis asks before it runs the program a Kubernetes context signs in with.** Pick such a context
  on **Where** and purlis shows the program, its arguments and variables, and the server, proxy and
  certificate file it is used with. Nothing runs on that context until you press **Run this
  program**, and purlis asks again, naming what changed, when any of it changes. In a terminal,
  `purlis pool setup --run-program <path>` says yes to the program you name by its whole path. A
  cluster pool you already have goes on working, and is asked about when you next open its setup or
  settings.
- **Pool setup reads only a kubeconfig that nobody else on the computer can change**, and says how to
  put one right.
