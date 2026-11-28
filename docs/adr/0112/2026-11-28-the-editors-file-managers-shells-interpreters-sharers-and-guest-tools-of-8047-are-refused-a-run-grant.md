# Amended 2026-11-28: the editors, file managers, shells, interpreters, sharers and guest tools of #8047 are refused a Run grant

Decided under the operator's standing order to take the recommended path (#8047), recorded here
as delegated decisions (delegated: recommended path). It follows *the editors, terminal sharers and
recorders, guest's converter and interpreters of #8037 are refused a Run grant* (2026-11-28,
#8049), whose closing filed these families as #8047, and whose review added the names in #8047's
comment. Each comparison below names a row that was on `main` before either, or one of #8037's
(#8049).

## What was read in source, and what was not

The machine that did this has 1,750 program names on its search path (`/usr/bin`, `/bin`,
`/usr/sbin`, `/sbin`, `/usr/local/bin`, `/opt/homebrew/bin`, `~/.cargo/bin` and the rest of its
`PATH`). Of #8047's names, two are on it, `ranger` and `yazi`, and beside them their companions
`rifle` and `ya`:

- **`ranger` 1.9.4** is Python, so it was read in source (`ranger/core/main.py` in Homebrew's
  `libexec`). `main` calls `load_settings` before it checks `sys.stdin.isatty()`, and
  `load_settings` imports `commands.py` and every plugin under the folder its `-r`/`--confdir`
  names. So `ranger -r <folder> --list-unused-keys` runs Python the chat wrote, with no stdin and
  no terminal. Its `--cmd` also runs a ranger command, `shell` among them, once it has a terminal.
- **`rifle`**, ranger's opener, is in the same package (`ranger/ext/rifle.py`). Its `-w` runs the
  program it names on the files after it (`Popen([options.w] + list(positional))`), and its `-c`
  names the file of rules whose commands it runs on them. It is not on #8047's list and is refused
  beside `ranger` (delegated: recommended path), as #8049 refused `lissp` beside `hissp`.
- **`yazi` 26.5.6 and `ya`** are compiled binaries, so each was judged by its `--help`. yazi runs
  Lua plugins and a shell command by its `shell` action. `ya emit` and `ya emit-to` hand a running
  yazi an action to run, `shell` among them, and `ya pkg` fetches plugins. `ya` is not on #8047's
  list and is refused beside `yazi` (delegated: recommended path).

Midnight Commander is not on this machine: there is no `mc` or `mcedit` on the search path or in
Homebrew's Cellar. None of `ipython`, `jupyter`, `bpython` or `ptpython` is installed as a Python
package either (checked in Homebrew's `site-packages` for Python 3.12, 3.13 and 3.14, a Python 3.9
user site, and the Command Line Tools' 3.9). And macOS ships none of #8047's names. Every other
upstream source was out of reach: from the sandbox that did this, `gh` reaches only `purlis/purlis`,
and a plain fetch of any other host is refused. So every other name is refused whole, on
`NOT_FOR_A_RUN_GRANT`, because of what the tool is for as its manual describes it, not because of a
line of its source. That is the conservative side (delegated: recommended path). A refusal only
takes away an Allow on a run's notice, and a persona can still declare any of these tools in a
reviewed line. Reading each in source, to cite its lines or give an Allow back, is #7825.

Before any row went in, a probe of `not_for_a_run_grant` checked every name #8047 and its comment
list, 82 in all. The probe was a unit test over `name_forms`, `NOT_FOR_A_RUN_GRANT`, `REFUSED_NAMES`
and `REFUSED_PREFIXES`, run with #8037's rows (#8049) applied. Every one of the 82 was still
offered. None was refused already by another row's form.

## A refusal of the whole tool, not a row of `command_flags`

A narrower `command_flags` row is preferred to a whole refusal wherever source in reach proves
one. Only `ranger` and `rifle` were in reach, and neither gets one (delegated: recommended path):

- **`ranger`**: a row refusing `-r`, `--confdir` and `--cmd` could be written from the source
  above. What it would leave offered is `--version`, `--copy-config`, `--list-tagged-files` and
  `--list-unused-keys`, and the file browser, which exits at once with "Must run ranger from
  terminal" when it has no stdin. None of those is a reason to hand a run a key. A
  `command_flags` row exists to keep a program offered that is the usual reason a chat is handed
  a key, as `ssh` and `psql` are (D-5619-7). ranger is not one.
- **`rifle`**: every form of it opens files with a program, and `-w` names that program outright.
  There is no form left to offer.

`yazi` and `ya` are binaries with no source in reach. `ipython`, `ipython3` and `jupyter` are
common, but none is on the machine, and each runs code in its everyday use: an IPython session runs
what it is handed, and `jupyter <command>` runs the `jupyter-<command>` it finds on the search path,
a kernel's code among them. No narrower row could be proved for them, and none would leave offered
a use a key is for.

## What a refusal by name costs, for the common words and short rows

#8047 asks that `idea`, `nova`, `mate`, `ne`, `lf` and `mc` be weighed before they are refused by
those names, and its comment adds `void`, `sam`, `pike`, `sage`, `lite` and `posh`. These were
weighed too, with the other common words and short rows this amendment adds. Three questions were
put to each: whether the name is a word other tools use, whether it is on the machine that did
this, and whether a narrower `command_flags` row could be proved from source in reach (only
`ranger`'s and `rifle`'s could be read, above). As for #8037, one fact answers part of the first
question for every editor and file manager here. A Run grant is a run handed a vault's key, with no
stdin and a home of its own. Editing a file or browsing a folder at a keyboard never happens inside
one, so taking the Allow away breaks no everyday use of these programs. What a refusal can cost is
another program that shares the name.

- **`mc`** (delegated: recommended path: refused whole). Midnight Commander runs a shell command
  through its subshell and user menu, and `mcedit` is its editor. `mc` is also the name of MinIO's
  client, an S3 command line that a run might well be handed a key for. MinIO's `mc` loses its
  Allow with this row. Some distributions install MinIO's client as `mcli` to avoid the clash, and
  that name is not reached. Neither `mc` is on the machine, and no source is in reach. A row can
  only match a name, so it cannot tell the two programs apart. A persona that wants MinIO's client
  declares it as a tool, in a reviewed line. Giving it back by where it is found is #7825's to
  decide. The row's forms reach `mc-<word>`, `<word>-mc` and `gmc`, GNOME's old Midnight
  Commander, and telepathy's `mc-tool` with them.
- **`sam`** (delegated: recommended path: refused whole). Plan 9's `sam` runs the commands its text
  names. AWS's Serverless Application Model command line is also called `sam`, and it is handed
  keys often. It runs code too: `sam build` runs the project's build, and `sam local invoke` runs a
  function. Its `sam deploy` loses its Allow with the row. Neither is on the machine.
- **`acme`** (delegated: recommended path: refused whole). Plan 9's `acme` runs the commands its
  text names. Through its stem, the row also reaches `acme.sh`, the ACME client that is often handed
  a DNS provider's key. `acme.sh` also runs the commands its `--reloadcmd`, `--pre-hook`,
  `--post-hook` and `--renew-hook` name, so refusing it costs nothing a refusal should not.
- **`nova`** (delegated: recommended path: refused whole). Panic's Nova has tasks, a terminal and
  extensions. OpenStack's deprecated `nova` command line, superseded by `openstack`, shares the
  name and loses its Allow, as do its `nova-manage`, `nova-status` and `nova-compute` by the
  row's first part. Neither is on the machine.
- **`fleet`** (delegated: recommended path: refused whole). JetBrains' Fleet has a terminal and run
  configurations. Rancher's Fleet command line shares the name and loses its Allow, and so does
  Elastic's `fleet-server`, often handed Elasticsearch's credentials, by the row's first part.
  Neither is on the machine.
- **`mate`** (delegated: recommended path: refused whole). TextMate's `mate` opens a project whose
  bundles run shell commands. By its first part, the row also reaches every `mate-<word>` of the
  MATE desktop, among them `mate-terminal`, a row of #7988's that keeps its own (a unit test pins
  it). None is on the machine.
- **`idea`**, **`cursor`**, **`void`** and **`atom`** (delegated: recommended path: refused whole).
  These are common words. No other program of these names was found, and none is on the machine.
  By its first part the `void` row also reaches Void Linux's `void-installer`, which loses its
  Allow.
  JetBrains' `idea`, the VS Code forks Cursor and Void, and Atom each have a terminal, tasks or
  packages that run code. The `cursor` row also reaches `cursor-agent`, Cursor's agent command
  line, which runs shell commands, so that reach costs nothing.
- **`apm`** and **`ppm`** (delegated: recommended path: refused whole). Atom's and Pulsar's package
  managers run a package's install scripts. `apm` is also Linux's old power-management tool, and
  `ppm` ActiveState's Perl package manager. Both lose their Allow, and so does Elastic's
  `apm-server`, often handed Elasticsearch's credentials, by the `apm` row's first part. netpbm's
  `ppmto<format>` tools are not reached, because the forms split a name only at a `-`.
- **`lite`** (delegated: recommended path: refused whole). rxi's editor runs plugins in Lua. By its
  first part the row reaches `lite-xl`, a row of #8037's (#8049) that keeps its own (a unit test
  pins it), every other `lite-<word>`, and every `<word>-lite`.
- **`ne`**, **`lf`**, **`ya`**, **`ngs`**, **`dte`**, **`mle`**, **`nvi`** and **`hyc`**
  (delegated: recommended path: refused whole). These are short rows. Only `ya` is on the machine,
  and it is yazi's own. Each row reaches its `<name>-<word>`, `<word>-<name>`, `g<name>`,
  `gnu<name>` and versioned forms. The two-letter rows are the likeliest to meet another program's
  name that way.
- **`posh`** (delegated: recommended path: refused whole). Debian's shell. By its last part the
  row reaches `oh-my-posh`, a prompt theme engine whose `command` segment runs a shell command, so
  that reach costs nothing.
- **`pike`**, **`sage`** and **`pry`** (delegated: recommended path: refused whole). These are
  common words, and each is an interpreter that runs the code it is handed. No other program of
  these names was found, and none is on the machine.
- **`rifle`** (delegated: recommended path: refused whole). A common word. It is on the machine, as
  ranger's, read above.
- **`ipython`**, **`ipython3`** and **`jupyter`** (delegated: recommended path: refused whole).
  These are common programs, and none is on the machine. Their everyday use is running code. The
  `jupyter` row reaches every `jupyter-<command>` by its first part (`jupyter-notebook`,
  `jupyter-lab`, `jupyter-nbconvert`, `jupyter-execute`), and each of those runs a kernel's code
  too. The `ipython` row reaches `ipython3` as its version, and `ipython3` keeps a row of its own (a
  unit test pins it).

No name here was left offered (delegated: recommended path). For none of them would a refusal break
an everyday use a key is for, except where the name is also another program's: MinIO's `mc`, AWS's
`sam`, OpenStack's `nova` and Rancher's `fleet`, weighed above. Each of those can still be declared.

## On `NOT_FOR_A_RUN_GRANT`, not `REFUSED_NAMES`

The shells and interpreters here run the code they are handed, as `REFUSED_NAMES`' do. They are
refused on `NOT_FOR_A_RUN_GRANT` all the same (delegated: recommended path), as #7964's, #7988's,
#8017's and #8037's were. That takes away a run's Allow, which is what #8047 asks for, and leaves
a persona able to declare one in a reviewed line. Moving one to `REFUSED_NAMES` is its own
decision.

## What is refused

- **Editors with a shell or an eval**, as `vim`, `emacs` and `kak` are:
  - `emacsclient`, whose `--eval` runs Lisp in the Emacs it reaches. No form of it reaches the
    `emacs` row.
  - `nvi` and `elvis`, which run a shell command by `:!` and the ex commands their `-c` names.
  - `zile`, `qemacs`, `jove`, `uemacs` and `xemacs`, which run one by their own commands.
    `xemacs`'s `-eval` also runs Lisp.
  - `ne`, which pipes a block through one by its `Through`.
  - `dte`, which runs one by commands of its own, and runs the dte commands its `-c` names.
  - JOE's other names, `jmacs`, `jstar`, `jpico` and `rjoe`. Each was refused before only where it
    is a link to `joe`. `rjoe` is JOE's restricted mode: it limits which files it edits, and it is
    refused on the conservative side.
  - `kakoune` and `xjed`, other names of `kak` and `jed`.
  - `mle`, whose `-x` runs a script of its own.
  - Plan 9's `acme` and `sam`, which run the commands their text names.
  - `textadept`, whose `-e` runs Lua, and `lite` and `pragtical`, which run plugins in Lua.
  - The Neovim front-ends `vimr` and `goneovim`, which start `nvim`.
- **Editors with an integrated terminal, tasks or extensions**, as `code` and `subl` are: `kate`,
  `geany` and `ecode`; the VS Code forks `cursor`, `windsurf`, `positron`, `void`, `trae` and
  `kiro`; `openvscode-server`; JetBrains' `idea` and `fleet`; Panic's `nova`; `bbedit`, whose `#!`
  menu runs the script it edits; TextMate's `mate`; Zed's command line under Arch's name, `zeditor`;
  Sublime Text's `sublime_text` and `sublime`; and `atom`. Also their package managers, `apm` and
  `ppm`, which run a package's install scripts.
- **File managers with a shell**: Midnight Commander's `mc` and `mcedit`, `ranger`, `nnn`, `lf`
  (whose `-command` runs an lf command and whose `-remote` hands one to a running lf), `yazi` and
  `vifm`. Beyond #8047's list, also yazi's `ya` and ranger's `rifle`, read above.
- **Shells**: Oils' current names `ysh` and `oils-for-unix` (its `osh` is refused already, and
  #8037 refuses `oil`, #8049), `hilbish`, `ngs`, OpenBSD's ksh as `loksh`, Debian's `posh`, and the
  Scheme shell `scsh`.
- **Interpreters**: `ipython` and `ipython3`, `jupyter`, `bpython`, `ptpython`, `ptipython`, Ruby's
  `pry`, `octave` and `sage`, `maxima`, SWI-Prolog's `swipl`, `gforth`, `pike`, the Rexx interpreter
  `regina`, and Hy's compilers `hyc` and `hy2py`, whose macros run as they compile (#8038 refuses
  `hy`).
- **Terminal sharers and recorders**, as `ttyd` and `asciinema` are: `shellinaboxd`, which serves
  the command its `-s` names; `xpra`, which runs the commands its `--start` and `--start-child`
  name; and `svg-term`, `byzanz-record` and `ttystudio`, which run the shell or the command they
  record.
- **libguestfs's guest tools**, as `virt-customize` and `virt-v2v` are: `virt-v2v-in-place`, whose
  `--run` runs a script in the guest it converts, and which no form of the `virt-v2v` row reaches
  (its forms are `virt` and `place`); and `virt-dib`, which runs the scripts of the
  diskimage-builder elements it is handed.

## Left offered

No program #8047 or its comment names is left offered. Programs of the same kinds that #8047 does
not name stay offered until they are checked. They are filed as #8055.

## A chance reach, by a row of its own

As the amendments before this one ruled, a row that another row reaches by a form keeps a row of its
own and a unit test, so a give-back of the forms (#7825) does not take it with them. A probe of
`name_forms` over every row, with #8037's (#8049) applied, found three such reaches. Each is pinned
in `sandbox::tools::tests`:

- `ipython3`, a new row, is reached by the new `ipython` row as its version.
- `mate-terminal`, #7988's, is reached by the new `mate` row by its first part, only by chance.
- `lite-xl`, #8037's (#8049), is reached by the new `lite` row by its first part.

No other new row reaches a row that was there before, no row that was there before reaches a new
one, and no other new row reaches another new one.

## What the name forms cost

These rows refuse more than they name, through their first and last parts and the rest of
`name_forms` (delegated: recommended path). The extra cost is an Allow and nothing else. A probe of
`not_for_a_run_grant` over the machine's 1,750 program names, before and after the rows went in,
found four newly refused: `ranger`, `rifle`, `yazi` and `ya`. Each is a row itself, and nothing was
reached by a form, so #7825 has nothing from this machine to add. Elsewhere, the common words and
short rows weighed above cost the most, as do the names that are two programs: MinIO's `mc`, AWS's
`sam`, OpenStack's `nova`, Rancher's `fleet`, Linux's `apm` and ActiveState's `ppm`. A row with a
dash in it (`oils-for-unix`, `openvscode-server`, `svg-term`, `byzanz-record`, `virt-v2v-in-place`,
`virt-dib`) is reached only by its own name, its stem before a `.`, its versions, and its name
with a `g` or `gnu` in front. The forms split a name only at a `-`, so `sublime_text` is reached
as a one-word row is, by `sublime_text-<word>` and `<word>-sublime_text` among the rest.

Which of these to give back, and how to do it without giving back the ones that run code, is part
of #7825.
