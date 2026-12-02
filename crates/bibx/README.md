# bibx

Inspect, check and edit BibTeX files from the command line, and pull submitted bibliographies from arXiv. `add` and `remove` are byte-range splices, so the rest of your `.bib` file stays byte for byte. `fmt` rebuilds entries and `@string` blocks and copies everything else.

```sh
bibx add arxiv:hep-th/9711200     # fetch from INSPIRE, append, and print the entry
bibx list --sort year             # table; --format json for scripts
bibx -f refs.bib                  # browse papers and copy keys or full entries
bibx show Maldacena:1997re        # original entry text
bibx remove Maldacena:1997re
bibx check -f refs.bib            # syntax errors and duplicate keys
bibx fmt --inplace                # one field per line, written back to the file
bibx fmt --check                  # exit 1 if the file would change
bibx pull arxiv:2501.01234v2 > references.bib
```

Run `bibx --help` for browser shortcuts and `bibx <command> --help` for command options. See the [repository](https://github.com/binado/bibx) for details.

MSRV is Rust 1.88. Licensed under MIT.
