# Browse

## Help

```console
$ bibx browse -h
```

`stdout`:

```text
Browse a bibliography interactively, copy citation keys, and open papers

Usage: bibx browse [OPTIONS]

Options:
  -f, --file <FILE>  BibTeX file to use. Falls back to the only *.bib file in the current directory [env: BIBX_FILE=]
  -h, --help         Print help (see more with '--help')
```

## Requires an interactive terminal

```console
$ bibx browse -f refs.bib
? 1
```

`stderr`:

```text
error: browse requires an interactive terminal on stdin and stderr
```
