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
```

A case is one folder. Nothing else may sit in `conformance/` or in a case folder. The Rust runner fails on a stray file, such as a `.DS_Store` that Finder writes, and names it. That is on purpose: a case that is not read is a case that does not protect anyone.

## The input of a case

The input is the set of every file under `source/`, each with its name and its bytes.

- Walk `source/` and every folder in it, at any depth.
- A file's name is its path relative to `source/`, with `/` between the parts, on every operating system. A file in a subfolder therefore has a `/` in its name.
- Give every file, `housemartin.toml` included. The implementation finds the settings file by its name. Do not treat that file in a special way when you build the input.
- If `source/` does not exist, the source has no files. Git cannot hold an empty folder, so a case with no files has no `source/` folder.
- The input is a set of names, each used once. An implementation that takes a list must give the same result for the files in any order.

## The expected result

`expected.json` holds one JSON object with one key.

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

## Things a port must get right

- A version is an unsigned 64-bit whole number. Never read it as a floating-point number: `18446744073709551615` must come out exactly.
- An integer in `housemartin.toml` must fit in 64 bits with a sign, wherever it is in the file. Some TOML readers accept a larger one, so check the range yourself.
- A case checks the first error only. The format document gives the order of the checks, and the cases whose names start with `order-` pin it.
- A file named `housemartin.toml` in other ASCII letter case, such as `Housemartin.toml`, is refused with `bad-settings-file-name`, not ignored. Fold only ASCII letters when you compare the name. A case holds `houſemartin.toml`, with a long s `ſ`, and expects it to be ignored: a Unicode case fold turns `ſ` into `s` and would refuse that name by mistake.
- A name with a backslash has no case here, because Windows cannot check such a file out. A port must test that rule itself.
- When `housemartin.toml` and a name such as `Housemartin.toml` are both given, the first is the settings file and the second is refused. No case holds both, because macOS and Windows checkouts would merge the two files, so a port must test that rule itself too.

## Writing a case

- Name the folder for the rule it shows, in lowercase words joined with hyphens.
- Give every migration file a line of SQL such as `SELECT 1;` with a different number in each file of the case. The core reads these bytes and does not look inside them.
- Two names in one case must not differ only in letter case, because macOS and Windows checkouts would merge them.
- A `.md` file in a case holds no link, because `just links` reads every Markdown file in the repository.
- Add every new error kind to the format document and give it at least one case.

## The Rust runner

`crates/housemartin-core/tests/fitness/conformance/` runs every case. It also fails if a case is malformed, if an error kind has no case, or if `expected.json` holds a field it does not know.
