# Browse

## Help

```console
$ bibx -h
```

`stdout`:

```text
Manage BibTeX files and fetch papers from arXiv on the command line

Usage: bibx [OPTIONS]
       bibx <COMMAND>

Commands:
  add     Fetch an entry from a provider and append it to the bib file
  remove  Delete one entry from the bib file
  list    List the entries of the bib file
  show    Print one entry as stored in the bib file
  check   Check the bib file for syntax errors and duplicate citation keys, eprints and DOIs
  fmt     Print the file with each entry and `@string` on one field per line
  search  Search arXiv, or list a category's latest announcements with `--feed`
  get     Download a paper's PDF or source, extract its submitted bibliography, or show its metadata
  serve   Serve arXiv over an authenticated local JSON API and MCP
  help    Print this message or the help of the given subcommand(s)

Options:
  -f, --file <FILE>  BibTeX file to browse. Defaults to `BIBX_FILE` or the only *.bib in the current directory
  -h, --help         Print help (see more with '--help')
  -V, --version      Print version
```

## Plain bibx requires an interactive terminal

`refs.bib`:

```bibtex
@misc{example}
```

```console
$ bibx
? 1
```

`stderr`:

```text
error: the bibliography browser requires an interactive terminal on stdin and stderr
```

## Choosing the file

`a.bib`:

```bibtex
@misc{a}
```

`b.bib`:

```bibtex
@misc{b}
```

### BIBX_FILE chooses the file

```console
$ BIBX_FILE=a.bib bibx
? 1
```

`stderr`:

```text
error: the bibliography browser requires an interactive terminal on stdin and stderr
```

### An empty BIBX_FILE is a usage error

```console
$ BIBX_FILE= bibx
? 2
```

`stderr`:

```text
error: a value is required for '--file <FILE>' but none was supplied

For more information, try '--help'.
```

### A flag beats an empty BIBX_FILE

```console
$ BIBX_FILE= bibx -f a.bib
? 1
```

`stderr`:

```text
error: the bibliography browser requires an interactive terminal on stdin and stderr
```

## An explicit file also launches the browser

```console
$ bibx -f refs.bib
? 1
```

`stderr`:

```text
error: the bibliography browser requires an interactive terminal on stdin and stderr
```
