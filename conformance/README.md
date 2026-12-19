# The conformance suite

Test cases written as data, so that an implementation in any language can run them. If you write a port of housemartin, run every case here against it. The rules the cases check are in [the format document](../docs/format.md). This is format version 1, a draft that may change until the first release.

## Layout

```
conformance/
  README.md          this file
  read/              cases for reading a source and its settings
    <case-name>/
      source/        the files of the source, if it has any
      expected.json  the result a correct implementation gives
  checksum/          cases for the checksum of each migration
    <case-name>/
      source/        the files of the source
      expected.json  the checksum of each migration
```

A case is one folder. Nothing else may sit in `conformance/` or in a case folder. The Rust test fails on a stray file, such as a `.DS_Store` that Finder writes, and names it. That is on purpose: a case that is not read is a case that does not protect anyone.

## The input of a case

The input is the set of every file under `source/`, each with its name and its bytes.

- Walk `source/` and every folder in it, at any depth.
- A file's name is its path relative to `source/`, with `/` between the parts, on every operating system. A file in a subfolder therefore has a `/` in its name.
- Give every file, `housemartin.toml` included. The implementation finds the settings file by its name. Do not treat that file in a special way when you build the input.
- If `source/` does not exist, the source has no files. Git cannot hold an empty folder, so a case with no files has no `source/` folder.
- The input is a set of names, each used once. An implementation that takes a list must give the same result for the files in any order.

## The expected result of a case in `read/`

`expected.json` of a case in `read/` holds one JSON object with one key.

`ok` means the source is valid. Its value holds the settings and the migrations in version order:

```json
{
  "ok": {
    "settings": {
      "format": 1,
      "numbering": "counter",
      "one_statement_per_migration": false,
      "ledger_database": "housemartin"
    },
    "migrations": [
      { "version": 1, "name": "create_trades", "file": "0001_create_trades.sql" }
    ]
  }
}
```

The bytes of each migration are the bytes of its file in `source/`. The implementation must return them unchanged.

`error` means the source is refused. Its value holds `kind`, the stable error kind, and the details of that kind. The kinds and their details are in the format document.

```json
{ "error": { "kind": "duplicate-version", "version": 7, "files": ["0007_a.sql", "7_b.sql"] } }
```

The text of an error message is not compared, because messages are for people.

## The expected result of a case in `checksum/`

The source of a case in `checksum/` is always valid. `expected.json` lists every migration of the source in version order, with its file name and its checksum:

```json
{
  "migrations": [
    {
      "file": "0001_lf.sql",
      "checksum": "2c864cf522252455a89c2825dc9090fc98de95b61acab78abb48e4a8b4b06dce"
    }
  ]
}
```

The checksum is 64 lowercase hexadecimal characters. The implementation must give exactly this list, with the same files in the same order. It must also still return the bytes of each migration unchanged: the bytes are the bytes of the file in `source/`, not its text.

### How a case gets its expected checksum

A tool other than housemartin makes every expected checksum, never the code under test. A case that the code under test made would only check that the code agrees with itself. Every case here was made with this command, which turns the file into its text and hashes the text:

```sh
perl -0777 -pe 's/\A\xEF\xBB\xBF//; s/\r\n?/\n/g' FILE | shasum -a 256
```

Each value was confirmed by running `openssl dgst -sha256` on the same text.

## Things a port must get right

- A version is an unsigned 64-bit whole number. Never read it as a floating-point number: `18446744073709551615` must come out exactly.
- An integer in `housemartin.toml` must fit in 64 bits with a sign, wherever it is in the file. Some TOML readers accept a larger one, so check the range yourself.
- A case checks the first error only. The format document gives the order of the checks, and the cases whose names start with `order-` pin it.
- A file named `housemartin.toml` in other ASCII letter case, such as `Housemartin.toml`, is refused with `bad-settings-file-name`, not ignored. Fold only ASCII letters when you compare the name. A case holds `houſemartin.toml`, with a long s `ſ`, and expects it to be ignored: a Unicode case fold turns `ſ` into `s` and would refuse that name by mistake.
- The checksum is the SHA-256 of the UTF-8 bytes of the text of a migration, not of the bytes of the file and not of UTF-16 code units. Read the file as bytes: a reader in text mode may change the line endings or drop the byte-order mark by itself.
- Drop one byte-order mark, and only at the very start. A second mark at the start stays, and so does a mark anywhere else.
- Turn only CR and CRLF into LF. U+2028, U+2029 and U+0085 stay: a function that splits text into lines often treats them as line breaks, and would change the checksum.
- Refuse a migration file that is not UTF-8 with `migration-not-utf8`, and refuse it strictly: an overlong form and an encoded surrogate are not UTF-8, and a lenient decoder accepts both. Never guess another encoding. A file in UTF-16 that starts with its byte-order mark is refused, and bytes that are valid UTF-8 are read as UTF-8.
- Decode only migration files. A file that is ignored may hold any bytes.
- A name with a backslash has no case here, because Windows cannot check such a file out. A port must test that rule itself.
- When `housemartin.toml` and a name such as `Housemartin.toml` are both given, the first is the settings file and the second is refused. No case holds both, because macOS and Windows checkouts would merge the two files, so a port must test that rule itself too.

## Writing a case

- Name the folder for the rule it shows, in lowercase words joined with hyphens.
- A migration file in a case in `read/` holds plain ASCII SQL with LF line endings, such as `SELECT 1;`, with a different number in each file, unless the case is about the text. The core decodes every migration file as UTF-8 and hashes its text, so the bytes matter. The files of a case in `checksum/` hold the bytes that their rule needs, and may hold the same text.
- The files under `source/` keep their bytes exactly. `.gitattributes` stops git from converting line endings there, and the commit hooks that fix whitespace skip them. Write such a file with a tool that writes bytes, such as `printf`, and not with an editor.
- Each migration file of a case in `checksum/`, except the empty one, also has a down section after a `-- housemartin:down` line, as [the record on marker lines](../docs/adr/0018-marker-lines.md) says, so the case stays a valid source when the format adds the up and down sections.
- Two names in one case must not differ only in letter case, because macOS and Windows checkouts would merge them.
- A `.md` file in a case holds no link, because `just links` reads every Markdown file in the repository.
- Add every new error kind to the format document and give it at least one case.

## The Rust test

`crates/housemartin-core/tests/fitness/conformance/` runs every case in `read/` and in `checksum/`. It also fails if a case is malformed, if a case in `checksum/` lists no migration, if an error kind has no case, or if `expected.json` holds a field it does not know.
