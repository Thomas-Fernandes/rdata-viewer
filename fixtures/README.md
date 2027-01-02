# Fixtures

R data files written by R 3.6, 4.4, 4.6 and R-devel, each with a JSON file that says what R sees in it. A reader is right when it finds the same thing.

```sh
./generate.sh           # writes everything again
./generate.sh --check   # fails if the result differs from what is committed
./generate.sh --large   # writes the large files to large/, not committed
```

This needs Docker only. The first run also needs the network, to install R packages in `.cache/`. To add a case, add it to `R/cases.R` and run `./generate.sh`: it also rebuilds every object from its JSON and compares it with what R reads.

| Path | Content |
|---|---|
| `manifest.json` | Every file, how it was written, and the JSON to compare it with |
| `files/<writer>/` | Valid files, by R version. `container-*` hold the same objects in every serialization version, encoding and compression |
| `expected/` | The JSON. Versions share one when they agree. Otherwise it is named after the first version that gives that answer: `matrix.r-3.6.json`, `matrix.r-4.4.json` |
| `texts/` | How R 4.6 shows the same objects, under the same names |
| `hostile/` | Damaged or abusive files. In the manifest, `r` is what R does: `opens`, or its error |

For a hostile file that R opens, `expected` is what R sees, or `null` when that would be too large or too deep. A reader must never crash on them or show other values. Refusing one that R opens needs a reason, which is in the test of the reader.

## JSON format

A document is `{"objects": [...]}`. Each object has:

- `name`: its name in an `.RData` file, `null` for an `.rds` file
- `class`, `dim`, `length`: what these R functions return. For some classes they compute it: `dim` for data frames, Matrix (`sparse-*`, `dense-s4-matrix`), Seurat and SingleCellExperiment, `length` for POSIXlt, Matrix and SingleCellExperiment. The plain values are in the node
- `value`: a node

A node always has a `type`, the result of `typeof()`. It may also have:

- `attributes`: a list of `{"name", "value"}`, sorted by name because R gives no meaning to their order. Names, classes, factor levels, dimensions and S4 slots are all attributes
- `s4`: `true` for an S4 object. A slot that holds `NULL` is a `NULL` node; the file stores it as the symbol `\001NULL\001`

| `type` | Fields |
|---|---|
| `NULL`, `S4`, `object`, `externalptr`, `weakref` | None |
| `logical` | `length`, `values`: `true`, `false` or `null` for `NA` |
| `integer` | `length`, `values`: numbers, or `null` for `NA` |
| `double` | `length`, `values`: strings, see below |
| `complex` | `length`, `values`: pairs of doubles, `[real, imaginary]` |
| `character` | `length`, `values`: strings, see below, or `null` for `NA` |
| `raw` | `length`, `values`: one string, two hexadecimal digits per byte |
| `list`, `expression` | `length`, `values`: nodes |
| `pairlist`, `language`, `...` | `values`: nodes. `tags`: their names, `null` where there is none |
| `symbol` | `name`: a string, see below, empty for a missing argument |
| `closure` | `formals`, `body`, `environment`: nodes. A compiled function has the same form |
| `builtin`, `special` | `name` |
| `promise` | See below |
| `environment` | See below |

**Doubles** are strings with 17 significant digits, so that no JSON parser rounds them: `"0.10000000000000001"`, `"-0"`, `"NA"`, `"NaN"`, `"Inf"`, `"-Inf"`. When an `NA` or `NaN` does not have its usual bits (`7ff00000000007a2`, `7ff8000000000000`), `nan_bits` gives them by position, from 0. Tagged missing values of haven are stored there.

**64-bit integers** are doubles of class `integer64`. They have `integer64` instead of `values`: decimal strings, or `null` for `NA`.

**Strings** that are ASCII or valid UTF-8 marked as such are plain JSON strings. Others are `{"encoding", "bytes", "text"}`: the encoding is the one R reports, the bytes are hexadecimal, and `text` is absent when R cannot convert them. R reads `latin1` as Windows-1252, so the byte `80` is `€`. In a version 3 file, text without a mark is in the encoding named by the header, and R converts it: `strings-latin1-session-v3` gives plain strings. A version 2 file does not name it, so R reports `unknown`. All this is true of names as well.

**Row names** are kept as stored: `[null, -3]` means automatic names from 1 to 3.

**Promises** are values that R computes when they are first used, such as the arguments of a function. They are found in environments and in `...`, the arguments passed along by a function. They always have `code`, a node, which has the same form when the file holds it compiled. When the file holds the result, `value` is that node. Otherwise there is no `value`, but the `environment` where R would run the code. R code only ever sees the result, but a reader without R cannot compute it: it must show the code, and say that there is no value.

**Environments** are one of:

- `special`: `global`, `base`, `empty`, `namespace:<name>` or `package:<name>`
- `id`: a new environment, numbered in the order of the document, with `enclosure` (a node), `variables` sorted by name, and `locked` if it is. A variable has a `name`, a `value`, and possibly `locked` or `active` (the value is then its function)
- `ref`: the environment that has this `id`, already described above in the document

The files in `large/` have a shorter JSON: for each vector, its `length`, its `first` and `last` values, and the `md5` of all of them, as little-endian integers or doubles, or as UTF-8 lines.

## Text format

`texts/` has one list per file, with a `[name, node]` for each object. A node has:

- `class`, `type`, `dim`, `length`: what these R functions return, with `typeof()` for `type`. There is no `length` when the file does not say it: S4 objects, and the environments of R
- `code`: for functions, formulas, calls and names, the source if the file has it, or what `deparse()` gives
- `table`: for data frames, matrices, vectors and factors, the names of `rows` and `columns` and the text of each column, as a printed data frame has them, without the spaces that align them. Date-times say their zone. `null` is a missing string, factor or date. `orders` has the rows sorted by each column, from 1, up then down, or `null` when they cannot be. `missing` counts what `is.na()` finds in each column
- `children`: a list of `[name, node]` for elements, columns, slots, variables, attributes, and the matrices of an array. `null` for an environment that contains itself

`{}` is something that R cannot show without running code.

## Good to know

- Decimal ASCII files keep 16 significant digits, so R itself reads back slightly different doubles, and other numbers for `integer64`. The JSON holds what R reads back.
- A lazy string (`altrep-strings-from-*`) is stored as the number it comes from. The reader has to write it as R does, with up to 15 significant digits and the `scipen` option that is in the file. For the few numbers of `altrep-strings-from-doubles-doubtful`, the 15th digit depends on how R computes it: a reader can say that it does not know the text.
- `class` is `matrix` before R 4.0, and `matrix`, `array` since.
