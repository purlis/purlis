### Security

- **A run's notice no longer offers an Allow for more editors with a shell, an eval or tasks**
  (`emacsclient`, `nvi`, `elvis`, `zile`, `qemacs`, `ne`, `dte`, JOE's `jmacs`, `jstar`, `jpico` and
  `rjoe`, `kakoune`, `xjed`, `jove`, `mle`, `uemacs`, `xemacs`, `acme`, `sam`, `textadept`, `lite`,
  `pragtical`, `vimr`, `goneovim`, `kate`, `geany`, `ecode`, `cursor`, `windsurf`, `positron`,
  `void`, `trae`, `kiro`, `openvscode-server`, `idea`, `fleet`, `nova`, `bbedit`, `mate`, `zeditor`,
  `sublime_text`, `sublime`, `atom`), and for Atom's and Pulsar's package managers (`apm`, `ppm`).
  The same goes for **file managers** (`mc`, `mcedit`, `ranger` and its `rifle`, `nnn`, `lf`, `yazi`
  and its `ya`, `vifm`), **shells** (`ysh`, `oils-for-unix`, `hilbish`, `ngs`, `loksh`, `posh`,
  `scsh`), **interpreters** (`ipython`, `ipython3`, `jupyter`, `bpython`, `ptpython`, `ptipython`,
  `pry`, `octave`, `sage`, `maxima`, `swipl`, `gforth`, `pike`, `regina`, `hyc`, `hy2py`),
  **terminal sharers and recorders** (`shellinaboxd`, `xpra`, `svg-term`, `byzanz-record`,
  `ttystudio`) and **libguestfs's `virt-v2v-in-place` and `virt-dib`**. Each runs the shell command,
  the task, the plugin or the code it is handed. A persona can still declare any of them as a tool
  (#8047).
- **Programs that share a name, or a form of one, with these lose their Allow too.** These include
  MinIO's client `mc`, AWS's `sam`, OpenStack's old `nova`, Rancher's `fleet`, Linux's `apm`,
  ActiveState's `ppm`, Elastic's `apm-server` and `fleet-server`, the MATE desktop's `mate-<word>`
  programs and every `<word>-<name>`, `<name>-<word>`, `g<name>`, `gnu<name>` and versioned form of
  the one-word rows. Giving the harmless ones back is its own change (#7825).
