# Amended 2026-11-28: the IDEs, editors, notebook runners, query consoles, file managers, shells and interpreters of #8055 are refused a Run grant

Decided under the operator's standing order to take the recommended path (#8055), recorded here
as delegated decisions (delegated: recommended path). It follows *the editors, file managers,
shells, interpreters, sharers and guest tools of #8047 are refused a Run grant* (2026-11-28,
#8056), whose closing filed these names as #8055, and whose review added the names in #8055's
comment. Each comparison below names a row that was on `main` before this, #8047's among them.

This is the last round of the series (delegated: recommended path). What lies past #8055 is
niche, by the judgement of the round before it, and the leads left are filed together in one
issue, #8060, not as further families.

## What was read in source, and what was not

The machine that did this has 1,750 program names on its search path (`/usr/bin`, `/bin`,
`/usr/sbin`, `/sbin`, `/usr/local/bin`, `/opt/homebrew/bin`, `~/.cargo/bin` and the rest of its
`PATH`). Of #8055's names, five are on it:

- **`idle3`** (Homebrew's Python 3.14, with `idle3.12` and `idle3.14` beside it) is a Python
  script, so it was read in source (`idlelib/pyshell.py`). Its `main` takes `-c cmd`, which runs
  the command in its shell, and `-r file`, which runs a script; each implies a shell window, and
  `main` runs the command with `execsource` and the script with `execfile`. The rest of IDLE is an
  editor and a shell in a Tk window.
- **`broot` 1.56.2** is a compiled binary, judged by its `--help`. Its `--conf` names the
  configuration files whose verbs it runs, shell commands among them, and its `-c`/`--cmd` runs
  verbs.
- **`dc` 7.0.3**, macOS's, is Gavin Howard's. It refuses a `!` (`dc -e '!echo x'` answers
  "Parse error: bad character '!'"), so it runs no shell command. GNU's `dc`, by its manual,
  runs the rest of a line after `!` as a shell command.
- **`jconsole`**, in `/usr/bin`, is Apple's stub for Java's JMX console, not J's. Java's
  `jconsole`, by the JDK's manual, loads the plugins its `-pluginpath` names, which are Java code.
- **`rvim`** is a link to `vim` there, and so a run of it was refused before this by its link
  (#8037's amendment). The PATH probe below judges a name alone, not where it leads, so it counts
  `rvim` among the names newly refused.

Every other upstream source was out of reach: from the sandbox that did this, `gh` reaches only
`purlis/purlis`, and a plain fetch of any other host is refused. So every other name is refused
whole, on `NOT_FOR_A_RUN_GRANT`, because of what the tool is for as its manual or documentation
describes it, not because of a line of its source. That is the conservative side (delegated:
recommended path). A refusal only takes away an Allow on a run's notice, and a persona can still
declare any of these tools in a reviewed line. Reading each in source, to cite its lines or give
an Allow back, is #7825.

Before any row went in, a probe of `not_for_a_run_grant` checked every name #8055 and its comment
list, with #8047's rows (#8056) applied. The probe was a unit test over `name_forms`,
`NOT_FOR_A_RUN_GRANT`, `REFUSED_NAMES` and `REFUSED_PREFIXES`. Every name was still offered. None
was refused already by another row's form. JetBrains' `phpstorm` and `rubymine`, which #8055 says
are refused already, are refused by `REFUSED_PREFIXES`' `php` and `ruby`, not by a row of their
own.

## Beyond the list

Four rows are not on #8055's list or comment (delegated: recommended path), as #8056 refused
`rifle` beside `ranger`:

- **`tjs`**, txiki.js's own program; #8055 names the project, `txiki`.
- **`apl`**, GNU APL's own program; #8055 names the project, `gnu-apl`.
- **`tpl`**, Trealla Prolog's own program; #8055 names the project, `trealla`.
- **`spark-submit`**, which runs the application it is handed, beside the Spark consoles
  `spark-shell`, `pyspark` and `sparkR`. It is the Spark program most often handed a key.

A row for the project alone would leave the program offered by the name it is run by. Each row
for a project's name is kept as well, as #8055 lists it.

## A refusal of the whole tool, not a row of `command_flags`

A narrower `command_flags` row is preferred to a whole refusal wherever source in reach proves
one. Only IDLE was in reach in source, and it gets none (delegated: recommended path). A row
refusing `-c`, `-r`, `-s` and `-` could be written from `main` above. What it would leave offered
is IDLE's editor and shell windows, which need a display and a person, and `-h`. None of those is a
reason to hand a run a key. A `command_flags` row exists to keep a program offered that is the
usual reason a chat is handed a key, as `ssh` and `psql` are (D-5619-7). IDLE is not one.

The query consoles are the names most often handed a key here, and they were weighed for such a
row first (delegated: recommended path):

- **`duckdb`**: every way it is handed SQL runs dot commands too, `.shell` and `.system` among
  them: its `-c`, its `-f`, its `-init`, and the SQL after its database's name. A row could leave
  only `--version` and `--help`, and no source was in reach to prove even that.
- **`beeline`** and **`hive`**: the same holds for their `-e`, `-f` and `-i`, which run `!sh` and
  `!` lines. Neither's source was in reach.
- **`spark-shell`**, **`pyspark`**, **`sparkR`** and **`spark-submit`**: each runs the code or the
  application it is handed. There is no form of them that does not.

`sqlite3`, which runs a shell command by `.shell` and `.system` as `duckdb` does, is refused whole
already, and these follow it.

## What a refusal by name costs, for the common words and short rows

#8055 asks that `studio`, `rider`, `amp`, `lem`, `qe` and `fff` be weighed before they are refused
by those names, and its comment adds `q`, `gp`, `9`, `dc`, `win`, `oh` and `xs`. These were
weighed too, with the other common words and short rows this amendment adds. Three questions were
put to each: whether the name is a word other tools use, whether it is on the machine that did
this, and whether a narrower `command_flags` row could be proved from source in reach (only
IDLE's could be read, above). As for #8037 and #8047, one fact answers part of the first question
for every IDE, editor and file manager here. A Run grant is a run handed a vault's key, with no
stdin and a home of its own. Editing a file or browsing a folder at a keyboard never happens inside
one, so taking the Allow away breaks no everyday use of these programs. What a refusal can cost is
another program that shares the name.

- **`studio`**, **`rider`**, **`charm`**, **`aqua`** and **`gateway`** (delegated: recommended
  path: refused whole). JetBrains' commands by these names start an IDE with a terminal, run
  configurations and plugins: PyCharm by `charm`, and Android Studio, Rider, Aqua and Gateway by
  their own names. They are common words, and none is on the machine. charmbracelet's
  `charm`, a command line for its key-value store and file store, shares a name with PyCharm's
  command and loses its Allow. aquaproj's `aqua` shares one with JetBrains Aqua's, and it installs
  and runs the tools it is handed (`aqua exec`), so that reach costs nothing. By their first and
  last parts the rows reach every `studio-<word>`, `<word>-studio`, `<word>-gateway` and the rest:
  any program named for a studio or a gateway that way, an API gateway's command line among them,
  loses its Allow. None of those is on the machine either.
- **`amp`** (delegated: recommended path: refused whole). A common word. The editor's own
  documentation was not in reach, and it is refused on #8055's reading and on the conservative
  side. Sourcegraph's coding agent `amp` shares the name, and it runs shell commands, so that reach
  costs nothing. Neither is on the machine.
- **`lem`** and **`howl`** (delegated: recommended path: refused whole). Common words. `lem` runs
  Common Lisp and `howl` runs Lua and MoonScript. No other program of these names was found, and
  neither is on the machine.
- **`qe`** (delegated: recommended path: refused whole). A short row, qemacs's own program, which
  runs a shell command by its `shell-command`. Not on the machine.
- **`fff`** and **`spf`** (delegated: recommended path: refused whole). Short rows, the file
  managers fff and superfile. Neither is on the machine.
- **`hive`** and **`pig`** (delegated: recommended path: refused whole). Common words, Apache
  Hive's and Apache Pig's command lines, which run a shell command by `!` and `sh`. Neither is on
  the machine, and no other program of these names was found.
- **`oh`**, **`xs`**, **`brush`** and **`rash`** (delegated: recommended path: refused whole). The
  two-letter shells and two common words. None is on the machine. By its first part the `oh` row
  reaches `oh-my-posh`, which #8047's `posh` row reaches already and which runs a shell command by
  its `command` segment, so that reach costs nothing.
- **`9`** and **`win`** (delegated: recommended path: refused whole). plan9port's `9` runs the
  command it is handed, as `env` does, and its `win` runs a shell in an `acme` window. A
  one-letter row and a common word; neither is on the machine. The `9` row reaches `9`,
  `9-<word>`, its stem before a `.`, its versions after a `-` or a `_` (`9-1`, `9_1`), and its `g`
  and `gnu` forms. A bare `9<digits>` is not reached: its version taken off would leave nothing,
  so the forms keep the name whole.
- **`q`** (delegated: recommended path: refused whole). A one-letter row, kdb+'s interpreter.
  harelba's `q`, which runs SQL over text files, shares the name and loses its Allow. Neither is on
  the machine. The row reaches `q-<word>`, `<word>-q`, `gq` and the versioned `q2` and `q3`.
- **`gp`** and **`gap`** (delegated: recommended path: refused whole). PARI/GP and GAP, each of
  which runs a shell command by its own (`system`, `Exec`). Short rows, not on the machine (the
  names there are a shell's aliases, not programs).
- **`m2`** (delegated: recommended path: refused whole). Macaulay2's `M2`, lowercased as every
  row is, as the forms lowercase the name they judge. By its `g` form the row reaches GCC's
  Modula-2 compiler `gm2`, which loads the plugins its `-fplugin` names as `gcc` does, and `gcc`
  is refused already, so that reach costs nothing.
- **`dc`** (delegated: recommended path: refused whole). A two-letter row. macOS's `dc`, read
  above, runs no shell command, and it loses its Allow with the row, as macOS's `vis` filter lost
  its with #8037's `vis`. A key is not a reason to run a desk calculator, so this costs little.
  GNU's `dc` runs one by `!`, and a row can only match a name, so it cannot tell the two apart. By
  its `g` form the row also reaches GCC's D compiler `gdc`, which loads the plugins its `-fplugin`
  names as `gcc` does, and `gcc` is refused already, so that reach costs nothing.
- **`seed`**, **`idle`** and **`yap`** (delegated: recommended path: refused whole). Common words,
  and each is an interpreter that runs the code it is handed. Only IDLE is on the machine. The
  `idle` row reaches `idle3`, which keeps a row of its own (a unit test pins it), and every
  versioned IDLE (`idle3.12`, `idle3.14`), each of which runs code. Debian's `idle-python3.11` is
  reached too, and was refused already by `REFUSED_PREFIXES`' `python`, by its last part.
- **`sash`**, **`vile`**, **`voila`**, **`beeline`** and **`moar`** (delegated: recommended path:
  refused whole). Common words. Each is the program the row comment names, and no other program of
  these names was found; none is on the machine. Beeline is also a telecom brand, with no program
  of that name known.
- **`gjs`**, **`cjs`**, **`nqp`** and **`bqn`** (delegated: recommended path: refused whole).
  Three-letter rows: GNOME's and Cinnamon's JavaScript, Raku's compiler and BQN. None is on the
  machine. Each reaches its `<name>-<word>`, `<word>-<name>`, `g<name>`, `gnu<name>` and versioned
  forms, as every short row does.
- **`apl`**, **`tpl`** and **`tjs`** (delegated: recommended path: refused whole). Short rows,
  each the program of a project #8055 names (above). The `apl` row reaches `gnu-apl` by its last
  part, and `gnu-apl` keeps a row of its own (a unit test pins it). Other tools called `tpl`, for
  rendering templates, share the name and lose their Allow. None is on the machine.
- **`jconsole`** (delegated: recommended path: refused whole). J's console shares the name with
  Java's JMX console, which is on the machine and loses its Allow. Java's loads plugins as code, so
  that costs nothing a refusal should not.

No name here was left offered (delegated: recommended path). For none of them would a refusal
break an everyday use a key is for, except where the name is also another program's:
charmbracelet's `charm`, harelba's `q`, the `tpl` template tools and macOS's `dc`, weighed above.
Each of those can still be declared.

## On `NOT_FOR_A_RUN_GRANT`, not `REFUSED_NAMES`

The shells, interpreters and maths systems here run the code they are handed, as
`REFUSED_NAMES`' do. They are refused on `NOT_FOR_A_RUN_GRANT` all the same (delegated:
recommended path), as #7964's, #7988's, #8017's, #8037's and #8047's were. That takes away a run's
Allow, which is what #8055 asks for, and leaves a persona able to declare one in a reviewed line.
Moving one to `REFUSED_NAMES` is its own decision.

## What is refused

- **JetBrains' other IDEs**, as `idea` is: `pycharm`, `goland`, `clion`, `rider`, `rustrover`,
  `datagrip`, `webstorm` and Android Studio's `studio`, and PyCharm's command `charm`, `dataspell`,
  `aqua` and `gateway`, which starts an IDE's backend on a remote host.
- **Editors**, as `vim`, `code` and `subl` are:
  - `vscodium`, the name Flatpak and the AUR give VSCodium. No form of it reaches the `codium` row.
  - The agent IDEs `antigravity`, `qoder` and `pearai`, VS Code forks with its terminal and
    extensions.
  - LunarVim's `lvim` and the Neovim front-ends `fvim` and `nvui`, which start `nvim`.
  - vim's `evim`, `vimx`, `eview` and `rvim`, each refused before only where it is a link to
    `vim`. `rvim` is vim's restricted mode, which turns off its shell commands, and it is refused
    on the conservative side all the same (delegated: recommended path), as #8047 refused JOE's
    restricted `rjoe`: a restricted mode read in no source is not one to hand a key to.
  - `vile` and `xvile`, which run a shell command by `:!` and filter through one.
  - `lem`, which runs Common Lisp, `howl`, which runs Lua and MoonScript, `amp`, and qemacs's
    own program `qe`.
  - The IDEs `spyder`, `thonny` and `rstudio`, each with a console that runs the code it is
    handed.
- **Notebook runners**, as `jupyter` is: `papermill`, which runs every cell of a notebook,
  `voila`, which serves one with a kernel, and `marimo`, which runs its notebooks.
- **Query consoles**, as `sqlite3` is: `duckdb`, Hive's `beeline` and `hive`, Pig's `pig`, and
  Spark's `spark-shell`, `pyspark` and `sparkR` (the row is `sparkr`), with `spark-submit` beyond
  the list.
- **File managers with a shell**, as `mc` and `ranger` are: Midnight Commander's `mcview` and
  `mcdiff`, which no form of the `mc` row reaches, as the forms split a name only at a `-`;
  `xplr`; `broot`, read above; `joshuto`, `clifm`, `fff`, `far2l` and superfile's `spf`.
- **Shells**: `sash`, `brush`, `mrsh`, `oh`, Clojure's `closh`, Racket's `rash` and `xs`.
- **plan9port's programs**, as Plan 9's `acme` and `sam` are: `9`, `9term` and `win`.
- **Interpreters**: `rexx`, Regina's and ooRexx's other name; Raku's `raku`, `rakudo`, `moar`
  and `nqp`; Python's `idle` and `idle3`, read above; bpython's debugger `bpdb`; Maxima's
  `xmaxima` and `rmaxima`; the JavaScript runtimes `gjs`, `seed`, `cjs`, txiki.js's `txiki` and
  `tjs`, and `llrt`; `luvit`, which runs Lua; and Mono's `csharp`.
- **Array languages, Prologs and Forth**: GNU APL's `gnu-apl` and `apl`, `dyalog`, J's
  `jconsole`, `bqn` and `cbqn`, kdb+'s `q`, `gprolog`, `yap`, `scryer-prolog`, Trealla's
  `trealla` and `tpl`, and `pforth`.
- **Maths systems**, as `octave` and `maxima` are: PARI/GP's `gp`, `gap`, Macaulay2's `M2` (the
  row is `m2`), `wolframscript`, `matlab`, `gnuplot`, whose `system` and `!` run a shell command,
  and `dc`, weighed above.

## Left offered

No program #8055 or its comment names is left offered. Programs of the same kinds that #8055
does not name stay offered until they are checked. They are filed together as #8060, and this
series ends here (delegated: recommended path).

## A chance reach, by a row of its own

As the amendments before this one ruled, a row that another row reaches by a form keeps a row of
its own and a unit test, so a give-back of the forms (#7825) does not take it with them. A probe of
`name_forms` over every row, with #8047's (#8056) applied, before and after these rows, found two
new reaches, each between two of this amendment's rows. Each is pinned in `sandbox::tools::tests`:

- `idle3` is reached by the `idle` row as its version.
- `gnu-apl` is reached by the `apl` row by its last part.

No new row reaches a row that was there before, and no row that was there before reaches a new
one.

## What the name forms cost

These rows refuse more than they name, through their first and last parts and the rest of
`name_forms` (delegated: recommended path). The extra cost is an Allow and nothing else. A probe of
`not_for_a_run_grant` over the machine's 1,750 program names, before and after the rows went in
(with #8056's applied), found seven newly refused: `broot`, `dc`, `jconsole`, `rvim` and `idle3`,
each a row itself, and `idle3.12` and `idle3.14`, IDLE by its versions. Of those, only macOS's
`dc` and Java's `jconsole` are other programs than the row's, weighed above. Elsewhere, the common
words and short rows weighed above cost the most. A row with a dash in it (`spark-shell`,
`spark-submit`, `gnu-apl`, `scryer-prolog`) is reached only by its own name, its stem before a
`.`, its versions, and its name with a `g` or `gnu` in front.

Which of these to give back, and how to do it without giving back the ones that run code, is part
of #7825.
