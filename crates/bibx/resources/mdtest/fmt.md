# Format

`refs.bib`:

```bibtex
@article{Key,
  title = "A"
}
```

## An already formatted file checks clean

```console
$ bibx fmt --check
```

## A compact entry would be reformatted

`refs.bib`:

```bibtex
@article{Key, title = {A}}
```

```console
$ bibx fmt --check
? 1
```

`stderr`:

```text
refs.bib would be reformatted
```

## A syntax error leaves the file untouched

`bad.bib`:

```bibtex
@article{bad,
  title {Missing equals}
}
```

```console
$ bibx fmt -f bad.bib
? 1
```

`stderr`:

```text
bad.bib:2:9: error: expected `=` after the field name
```

## Formatting prints to stdout

Duplicate keys are still formatted.

`refs.bib`:

```bibtex
@book{same, title = {A}}
@book{same, title = {B}}
```

```console
$ bibx fmt
```

`stdout`:

```text
@book{same,
  title = "A"
}
@book{same,
  title = "B"
}
```

## `--inplace` rewrites the file

`refs.bib`:

```bibtex
@book{k, title = {A}}
```

```console
$ bibx fmt --inplace
```

`stderr`:

```text
formatted refs.bib
```

## `--check` and `--inplace` conflict

```console
$ bibx fmt --check --inplace
? 2
```

`stderr`:

```text
error: the argument '--check' cannot be used with '--inplace'

Usage: bibx fmt --check

For more information, try '--help'.
```

## An empty file is already formatted

`empty.bib`:

```bibtex
```

```console
$ bibx fmt -f empty.bib --check
```

## A missing file is an error

```console
$ bibx fmt -f missing.bib
? 1
```

`stderr`:

```text
error: missing.bib: No such file or directory (os error 2)
```

## A directory is an error

`dir/refs.bib`:

```bibtex
@book{k, title = {A}}
```

```console
$ bibx fmt -f dir
? 1
```

`stderr`:

```text
error: dir: Is a directory (os error 21)
```
