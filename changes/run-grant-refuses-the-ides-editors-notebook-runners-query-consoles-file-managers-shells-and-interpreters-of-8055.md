### Security

- **A run's notice no longer offers an Allow for JetBrains' other IDEs** (`pycharm`, `goland`,
  `clion`, `rider`, `rustrover`, `datagrip`, `webstorm`, Android Studio's `studio`, PyCharm's
  `charm`, `dataspell`, `aqua` and `gateway`), **or for more editors** (`vscodium`,
  `antigravity`, `qoder`, `pearai`, `lvim`, `fvim`, `nvui`, vim's `evim`, `vimx`, `eview` and
  `rvim`, `vile`, `xvile`, `lem`, `amp`, `howl`, qemacs's `qe`, `spyder`, `thonny`, `rstudio`).
  The same goes for **notebook runners** (`papermill`, `voila`, `marimo`), **query consoles**
  (`duckdb`, `beeline`, `hive`, `pig`, `spark-shell`, `spark-submit`, `pyspark`, `sparkR`), **file
  managers** (`mcview`, `mcdiff`, `xplr`, `broot`, `joshuto`, `clifm`, `fff`, `far2l`, `spf`),
  **shells** (`sash`, `brush`, `mrsh`, `oh`, `closh`, `rash`, `xs`), **plan9port's** `9`, `9term`
  and `win`, **interpreters** (`rexx`, `raku`, `rakudo`, `moar`, `nqp`, `idle`, `idle3`, `bpdb`,
  `xmaxima`, `rmaxima`, `gjs`, `seed`, `cjs`, `txiki`, `tjs`, `llrt`, `luvit`, `csharp`), **array
  languages, Prologs and Forth** (`gnu-apl`, `apl`, `dyalog`, `jconsole`, `bqn`, `cbqn`, `q`,
  `gprolog`, `yap`, `scryer-prolog`, `trealla`, `tpl`, `pforth`) and **maths systems** (`gp`,
  `gap`, `M2`, `wolframscript`, `matlab`, `gnuplot`, `dc`).
  Each runs the shell command, the plugin or the code it is handed. A persona can still
  declare any of them as a tool (#8055).
- **Programs that share a name, or a form of one, with these lose their Allow too.** These include
  charmbracelet's `charm`, harelba's `q`, Java's `jconsole`, macOS's `dc`, the template tools
  called `tpl`, and the `<word>-<name>`, `<name>-<word>`, `g<name>`, `gnu<name>` and versioned
  forms of the one-word rows (a row that ends in a digit, as `9` and `m2` do, is not reached as
  `<word>-<name>`). Giving the harmless ones back is its own change (#7825).
