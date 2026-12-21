# The format

Format version 1, a draft that may change until the first release.

This document says what a source is and how an implementation reads it. A source is the set of migrations and the settings that the tool is given. Every implementation, in Rust or in another language, follows these rules, and the cases in [the conformance suite](../conformance/README.md) check them. A change to a rule changes this document and its cases in the same pull request.

This version covers reading a source and its settings, and the text and the checksum of each migration. The statements inside a migration and the ledger are not here yet.

## What an implementation is given

The input is a set of files. Each file has a name and its bytes.

- Every file in the source folder is given, and so is every file in its subfolders, at any depth. The bytes are unchanged.
- The name of a file is its path relative to the source folder, with `/` between the parts, on every operating system. A file in a subfolder therefore has a `/` in its name. It is refused with `path-separator`, whatever kind of file it is.
- Each name occurs once. The order in which the files are given does not change the result. An implementation that takes a list must give the same result for the files in any order.
- The file named exactly `housemartin.toml` is the settings file. The implementation finds it by its name, so the caller does not pass the settings apart from the files. If there is no such file, the source gets the default settings.
- A name that differs from `housemartin.toml` only in ASCII letter case, such as `Housemartin.toml`, is refused with `bad-settings-file-name`. It is not the settings file, and ignoring it would give the source the default settings without a message.

## What an implementation returns

It returns the settings and the migrations, or one error.

- The settings are the four values in the section on settings, with the defaults where the file or a key is absent.
- The migrations are in ascending order of version. Each has a version, a name, a file name, its bytes and its checksum. The bytes are the bytes of the file, unchanged.
- A source with no migration files is valid. Its list of migrations is empty, with either numbering.
- The error is the first problem found, in the order of checks below. It has a kind and details. The text of the message is for people and is not part of the format.

## File names

An implementation looks at each name in ascending byte order of the name. Names are UTF-8, and the order is the order of their bytes.

1. A name that contains `/` or `\` is refused with `path-separator`. This holds for every file, whatever its name ends with.
2. The name `housemartin.toml` is the settings file. It is not a migration. A name that differs from `housemartin.toml` only in ASCII letter case, such as `Housemartin.toml` or `HOUSEMARTIN.TOML`, is refused with `bad-settings-file-name`, so the settings in it are never skipped without a message. Only ASCII letters fold: a name with a letter that is not ASCII is not refused here, and goes on to the next step like any other name. When both `housemartin.toml` and a name in other letter case are given, `housemartin.toml` is the settings file, and the other name is refused at this step.
3. A name that does not end in `.sql` is ignored. The suffix is compared without regard to ASCII letter case, so a name that ends in `.SQL` or `.Sql` is not ignored. It goes on to the next step, which refuses it because the suffix must be lowercase. A migration is never skipped without a message.
4. A name that ends in `.sql` in any ASCII letter case must have this shape, or it is refused with `bad-file-name`:
   - one or more digits `0` to `9`, then
   - an underscore, then
   - a name of one or more lowercase letters `a` to `z`, digits `0` to `9` and underscores, which starts with a letter or a digit, then
   - `.sql` in lowercase.

   Only ASCII counts as a letter or a digit. The digits end at the first underscore, and the name is everything after that underscore up to `.sql`.
5. The digits are the version, as the next section says. A version that is 0 or too large is refused at this step, so it is found in the same pass, in its place in the order of the names.
6. The bytes of a migration file must be UTF-8 text, as the section on the text of a migration says, or the file is refused with `migration-not-utf8`. This is the last step for each file, so a file whose name or version is refused gives that error whatever its bytes.

The first name in byte order that fails any step gives the error. Every name is checked before the versions are compared.

| File name | Result |
| --- | --- |
| `0007_add_trades_table.sql` | version 7, name `add_trades_table` |
| `3_a.sql` | version 3, name `a` |
| `0004_add__column_.sql` | version 4, name `add__column_` |
| `0002_2026_report.sql` | version 2, name `2026_report` |
| `README.md`, `notes`, `0002_b.sql.bak` | ignored |
| `Housemartin.toml`, `HOUSEMARTIN.TOML` | `bad-settings-file-name`: the settings file name in other letter case |
| `houſemartin.toml`, with a long s `ſ` | ignored: `ſ` is not ASCII, so it does not fold to `s` |
| `create_trades.sql`, `_trades.sql`, `0001create_trades.sql` | `bad-file-name` |
| `0001_.sql`, `0001__trades.sql` | `bad-file-name`: the name is empty, or starts with an underscore |
| `0001_Create_trades.sql`, `0001_create-trades.sql`, `0001_create.trades.sql` | `bad-file-name`: a character that is not allowed in a name |
| `0001_a.SQL` | `bad-file-name`: the suffix must be lowercase |
| `0001_straße.sql`, `１_trades.sql` | `bad-file-name`: a letter or digit that is not ASCII |
| `sub/0001_a.sql`, `docs/README.md` | `path-separator` |

## Versions

The version of a migration is its digits, read as a base-10 unsigned 64-bit whole number. Never read it as a floating-point number.

- Leading zeros do not change the version. `0007_a.sql` and `7_b.sql` both have version 7, so one source cannot hold both.
- Version 0 is refused with `version-zero`.
- A number above 18446744073709551615 is refused with `version-too-large`.
- The shape of the name is checked before the value, so a name that is not valid gives `bad-file-name` even if its digits are 0.
- When two or more migrations have the same version, the source is refused with `duplicate-version`. The error names the lowest version that is used twice, and every file that has it, in ascending byte order of the name. This holds for both numberings, and it is checked before the gap rule.

## Numbering

The `numbering` setting decides what the versions of one source must look like.

- **Counter**, the default. After the migrations are in version order, the versions must be exactly 1, 2, 3 and so on up to the last, with no gap. A gap is refused with `version-gap`, and the error names the first missing version, counting from 1. Versions 2 and 3 are missing 1. Versions 1, 2, 4 and 6 are missing 3.
- **Timestamp**. Any versions are allowed, with gaps. Nothing else changes: version 0, a version that is too large and a duplicate are still errors.

## The text of a migration

The bytes of a migration file must be UTF-8 text as RFC 3629 defines it, or the file is refused with `migration-not-utf8`. The check is strict: an overlong form such as C0 AF, and an encoded surrogate (U+D800 to U+DFFF) such as ED A0 80, are not UTF-8. A file in UTF-16 that starts with its byte-order mark (FF FE or FE FF) is not valid UTF-8, so it is refused. An implementation never guesses another encoding: bytes that are valid UTF-8 are read as UTF-8. A file that is ignored is never decoded, so its bytes may be anything. The settings file has its own rule.

The text of a migration is its file decoded as UTF-8, then changed in two ways and no other:

1. One byte-order mark, U+FEFF (the bytes EF BB BF), at the very start is dropped. A mark anywhere else stays, and so does a second mark at the start.
2. Every CRLF, and every CR that is not followed by LF, becomes LF. So CR CR LF becomes two LFs, and so does LF CR.

Nothing else changes: spaces and tabs at the end of a line, a missing final newline, an empty file, and every other character stay as they are. That includes U+0085, U+2028, U+2029, the vertical tab and the form feed, which are line breaks in some other rules but are not line endings here.

In the table, LF, CR and CRLF stand for those line endings, and MARK stands for the byte-order mark U+FEFF.

| Bytes of the file | Text |
| --- | --- |
| `a` CRLF `b` | `a` LF `b` |
| `a` CR `b` | `a` LF `b` |
| `a` CR CR LF `b` | `a` LF LF `b` |
| `a` LF CR `b` | `a` LF LF `b` |
| MARK `a` LF | `a` LF |
| MARK MARK `a` | MARK `a` |
| `a` MARK `b` | `a` MARK `b` |
| `a` LF `b`, with no LF at the end | the same: no LF is added |
| `a`, a space, then LF | the same: the space stays |
| no bytes | no characters |

## The checksum

The checksum of a migration is the SHA-256 of its text, as FIPS 180-4 defines SHA-256, taken over the UTF-8 bytes of the text. It is written as 64 lowercase hexadecimal characters.

Two files that differ only in their line endings, or only in that one starts with a byte-order mark and the other does not, have the same checksum. Any other change gives another checksum, one trailing space included. The bytes that an implementation returns for a migration are still the bytes of the file. An empty file has the checksum `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`.

## The settings file

The settings file is UTF-8 text in TOML, as TOML 1.1.0 defines it. A file that is not UTF-8, or not valid TOML, is refused with `settings-not-toml`. A TOML integer must fit in 64 bits with a sign, from -9223372036854775808 to 9223372036854775807. A file that holds an integer outside that range is not valid TOML, wherever the integer is: under a key that is not a setting, or inside an array or a table. Some TOML readers accept such an integer, so an implementation must check the range itself.

| Key | TOML type | Accepted values | Default |
| --- | --- | --- | --- |
| `format` | integer | `1` only | `1` |
| `numbering` | string | `"counter"` or `"timestamp"`, in lowercase | `"counter"` |
| `one_statement_per_migration` | boolean | `true` or `false` | `false` |
| `ledger_database` | string | letters `A` to `Z` and `a` to `z`, digits and underscores, not empty, not starting with a digit | `"housemartin"` |

- A key that is absent gets its default. An empty file gives every default.
- A key that is not in the table is refused with `unknown-setting`. A table such as `[ledger]`, and a dotted key such as `ledger.database`, are the unknown key `ledger`. When there are several unknown keys, the error names the first in byte order.
- A value of the wrong TOML type is refused with `setting-wrong-type`, which names the key and the type it needs: `integer`, `string` or `boolean`. An integer is not a float, so `format = 1.0` is the wrong type. A boolean is not an integer, and a string is not an integer, so `format = true` and `format = "1"` are the wrong type. A date or a time, an array or a table is the wrong type for every key.
- A `format` that is an integer other than 1 is refused with `unsupported-format`.
- A `numbering` string that is not exactly `counter` or `timestamp` is refused with `unknown-numbering`. Letter case matters.
- A `ledger_database` string that breaks its rule is refused with `bad-ledger-database`. Only ASCII counts as a letter or a digit, there is no limit on the length, and `_ledger` is valid.
- `one_statement_per_migration` is read and returned. Nothing enforces it yet.

## Order of checks

An implementation reports the first problem it finds, in this order:

1. The settings: find the file named `housemartin.toml`, decode it, parse it and check the range of every integer in it, then check, in this order:
   1. an unknown key,
   2. `format`: its type, then its value,
   3. `numbering`: its type, then its value,
   4. `one_statement_per_migration`: its type,
   5. `ledger_database`: its type, then its value.
2. The file names, one at a time in ascending byte order, each by the steps in the section on file names. A file whose name has a path separator is found in this pass, in its place in the order, and so is a settings file name in other letter case. When both `housemartin.toml` and such a name are given, the settings are read in step 1, so an error in them comes before the refusal of the other name. A migration file that is not UTF-8 is found in this pass too, after the checks of its own name and version and before the next name, so it comes before duplicates and gaps.
3. Duplicate versions.
4. Gaps, with counter numbering only.

## Error kinds

Each error has a stable kind name. A program that must tell errors apart uses the kind. The details are the keys that `expected.json` holds beside `kind` in a conformance case.

| Kind | When | Details |
| --- | --- | --- |
| `settings-not-toml` | `housemartin.toml` is not UTF-8 text, or not valid TOML | none |
| `unknown-setting` | `housemartin.toml` has a key that is not a setting | `key` |
| `setting-wrong-type` | A setting has the wrong TOML type | `key`, `expected` (`integer`, `string` or `boolean`) |
| `unsupported-format` | `format` is an integer other than 1 | `value` |
| `unknown-numbering` | `numbering` is not `counter` or `timestamp` | `value` |
| `bad-ledger-database` | `ledger_database` is not a valid name | `value` |
| `path-separator` | A file name has `/` or `\` in it | `file` |
| `bad-settings-file-name` | A file name is `housemartin.toml` in other ASCII letter case | `file` |
| `bad-file-name` | A name that ends in `.sql` has the wrong shape | `file` |
| `version-zero` | A migration's version is 0 | `file` |
| `version-too-large` | A migration's version is above 18446744073709551615 | `file` |
| `migration-not-utf8` | A migration file is not UTF-8 text | `file` |
| `duplicate-version` | Two or more migrations have the same version | `version`, `files` |
| `version-gap` | With counter numbering, a version is missing | `missing` |

In the cases, a number is a JSON number, `file` and `files` hold file names as given, and `files` is in ascending byte order.
