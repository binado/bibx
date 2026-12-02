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

## Duplicate keys are still formatted

`refs.bib`:

```bibtex
@book{same, title = {A}}
@book{same, title = {B}}
```

```console
$ bibx fmt
```

`stderr`:

```text
formatted refs.bib
```
