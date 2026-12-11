# arXiv usage errors

## Search needs a query or a feed

```console
$ bibx search
? 2
```

`stderr`:

```text
error: the following required arguments were not provided:
  <QUERY|--feed <CATEGORY>>

Usage: bibx search <QUERY|--feed <CATEGORY>>

For more information, try '--help'.
```

## Search takes a query or a feed, not both

```console
$ bibx search 'ti:diffusion' --feed astro-ph.CO
? 2
```

`stderr`:

```text
error: the argument '[QUERY]' cannot be used with '--feed <CATEGORY>'

Usage: bibx search <QUERY|--feed <CATEGORY>>

For more information, try '--help'.
```

## A feed has no sort options

```console
$ bibx search --feed astro-ph.CO --sort-by submitted
? 2
```

`stderr`:

```text
error: the argument '--feed <CATEGORY>' cannot be used with '--sort-by <SORT_BY>'

Usage: bibx search <QUERY|--feed <CATEGORY>>

For more information, try '--help'.
```

## A blank query is refused

```console
$ bibx search ' '
? 2
```

`stderr`:

```text
error: invalid value ' ' for '[QUERY]': the search query is blank

For more information, try '--help'.
```

## Interactive output is not JSON

```console
$ bibx search 'ti:diffusion' -i --json
? 2
```

`stderr`:

```text
error: the argument '--interactive' cannot be used with '--json'

Usage: bibx search --interactive <QUERY|--feed <CATEGORY>>

For more information, try '--help'.
```

## Get rejects an unknown type

```console
$ bibx get 2005.12345 -t html
? 2
```

`stderr`:

```text
error: invalid value 'html' for '--type <TYPE>'
  [possible values: pdf, source, bib, info]

For more information, try '--help'.
```

## Get rejects a DOI

```console
$ bibx get doi:10.1/test
? 2
```

`stderr`:

```text
error: invalid value 'doi:10.1/test' for '<ARXIV_ID>': expected an arXiv identifier or a url: prefixed arXiv abstract or PDF link

For more information, try '--help'.
```

## Only bib takes a member path

```console
$ bibx get 2005.12345 --path refs.bib
? 2
```

`stderr`:

```text
error: --path only applies to -t bib
```

## Only info prints JSON

```console
$ bibx get 2005.12345 -t bib --json
? 2
```

`stderr`:

```text
error: --json only applies to -t info
```

## Info is never saved to a file

```console
$ bibx get 2005.12345 -t info -o info.txt
? 2
```

`stderr`:

```text
error: -o and --force do not apply to -t info
```
