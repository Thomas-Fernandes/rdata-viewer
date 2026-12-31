import { readFileSync } from 'node:fs';
import { afterAll, beforeAll, describe, expect, test } from 'vitest';
import type { RCharacter, WebR } from 'webr';
import { PREPARE_OBJECT_R } from '../../src/prepareObject';
import { integer64, startR } from '../webr';

type Cell = string | number | boolean | null;
type Column = [name: string, type: string, values: Cell[]];

let webR: WebR;
beforeAll(async () => {
  webR = await startR();
});
afterAll(() => webR.close());

/**
 * Follows the viewer: the object is written to a file, read back, prepared,
 * then fetched column by column.
 */
async function prepare(object: string, maxRows = 100) {
  await webR.evalRVoid(`
    saveRDS({ ${object} }, "/tmp/object.rds")
    object <- readRDS("/tmp/object.rds")
    prepared <- (${PREPARE_OBJECT_R})(object, ${maxRows})
  `);
  const names = (await fetchVector('prepared$names')) as string[];
  const types = (await fetchVector('prepared$types')) as string[];
  const columns: Column[] = [];
  for (const [i, name] of names.entries()) {
    const values = await fetchVector(`prepared$columns[[${i + 1}]]`);
    columns.push([name, types[i] ?? 'missing', values]);
  }
  return {
    columns,
    totalRows: await webR.evalRNumber('prepared$total_rows'),
    shownRows: await webR.evalRNumber('prepared$shown_rows'),
  };
}

async function fetchVector(code: string): Promise<Cell[]> {
  const vector = (await webR.evalR(code)) as RCharacter;
  return (await vector.toArray()) as Cell[];
}

/** Checks the columns, and that R itself prints every text we expect. */
async function expectColumns(object: string, expected: Column[]) {
  expect((await prepare(object)).columns).toEqual(expected);

  const printed = await webR.evalRString(`
    options(width = 1000)
    paste(capture.output({ print(object); lapply(object, print) }), collapse = "\\n")
  `);
  for (const [name, type, values] of expected) {
    if (type !== 'string') continue;
    for (const value of values) {
      // R prints the values of a list cell one by one.
      for (const text of String(value ?? 'NA').split(', ')) {
        expect(printed, `${name} in R`).toContain(text);
      }
    }
  }
}

describe('values are the ones R prints', () => {
  test('factors show their labels, not their codes', async () => {
    await expectColumns(
      `data.frame(
        size = factor(c("small", "large", NA), levels = c("small", "large")),
        grade = factor(c("b", "a", "b"), levels = c("b", "a"), ordered = TRUE),
        year = factor(c("2024", "1999", "2024")),
        padded = factor(c(" a", "b ", "c"))
      )`,
      [
        ['size', 'string', ['small', 'large', null]],
        ['grade', 'string', ['b', 'a', 'b']],
        ['year', 'string', ['2024', '1999', '2024']],
        ['padded', 'string', [' a', 'b ', 'c']],
      ]
    );
  });

  test('dates', async () => {
    await expectColumns('data.frame(day = as.Date(c("2024-02-29", NA, "1969-12-31")))', [
      ['day', 'string', ['2024-02-29', null, '1969-12-31']],
    ]);
  });

  test('date-times are shown in their own time zone', async () => {
    await expectColumns(
      `local({
        noon <- as.POSIXct(c("2024-01-01 12:00:00", NA, "2024-07-01 12:00:00"), tz = "UTC")
        d <- data.frame(utc = noon)
        d$paris <- structure(noon, tzone = "Europe/Paris")
        d$lima <- as.POSIXlt(structure(noon, tzone = "America/Lima"))
        d
      })`,
      [
        ['utc', 'string', ['2024-01-01 12:00:00 UTC', null, '2024-07-01 12:00:00 UTC']],
        ['paris', 'string', ['2024-01-01 13:00:00 CET', null, '2024-07-01 14:00:00 CEST']],
        ['lima', 'string', ['2024-01-01 07:00:00 -05', null, '2024-07-01 07:00:00 -05']],
      ]
    );
  });

  test('numbers, text, logicals, complex and raw', async () => {
    await expectColumns(
      `data.frame(
        int = c(1L, NA, -3L),
        num = c(0.0004, 123456.789, NA),
        text = c("NA", NA, "\\u00e9 \\U1F600"),
        yes = c(TRUE, NA, FALSE),
        cplx = c(1+2i, NA, 0+0i),
        raw = as.raw(c(0, 10, 255))
      )`,
      [
        ['int', 'integer', [1, null, -3]],
        ['num', 'float', [0.0004, 123456.789, null]],
        ['text', 'string', ['NA', null, 'é 😀']],
        ['yes', 'boolean', [true, null, false]],
        ['cplx', 'string', ['1+2i', null, '0+0i']],
        ['raw', 'string', ['00', '0a', 'ff']],
      ]
    );
  });

  test('complex numbers are formatted together', async () => {
    await expectColumns('list(z = c(1+2i, 0.123456789+0i, NA))', [
      ['z', 'string', ['1.0000000+2i', '0.1234568+0i', null]],
    ]);
  });

  test('classes that R formats itself', async () => {
    await expectColumns(
      `local({
        d <- data.frame(roman = I(as.roman(c(4, 10, NA))))
        d$hex <- as.hexmode(c(255, 1, NA))
        d$oct <- as.octmode(c(8, 1, NA))
        d$wait <- as.difftime(c(1.5, 10, NA), units = "hours")
        d$version <- numeric_version(c("1.10", "3", NA), strict = FALSE)
        d
      })`,
      [
        ['roman', 'string', ['IV', 'X', null]],
        ['hex', 'string', ['ff', '01', null]],
        ['oct', 'string', ['10', '01', null]],
        ['wait', 'string', ['1.5 hours', '10.0 hours', null]],
        ['version', 'string', ['1.10', '3', null]],
      ]
    );
  });

  test('classes that R does not know keep their values', async () => {
    await expectColumns(
      `local({
        d <- data.frame(id = 1:2)
        d$answer <- structure(c(1, 2), labels = c(yes = 1, no = 2), class = c("haven_labelled", "double"))
        d
      })`,
      [
        ['id', 'integer', [1, 2]],
        ['answer', 'float', [1, 2]],
      ]
    );
  });

  test('list columns', async () => {
    await expectColumns(
      `local({
        d <- data.frame(id = 1:7)
        d$items <- list(1:3, "a", NULL, list(), list(factor("b"), TRUE), as.Date("2024-01-01"), NA)
        d$nested <- list(data.frame(size = factor(c("u", "v")), n = 1:2), 0.123456789, mean, c(1, 10), 1, 1, 1)
        d
      })`,
      [
        ['id', 'integer', [1, 2, 3, 4, 5, 6, 7]],
        ['items', 'string', ['1, 2, 3', 'a', 'NULL', 'NULL', 'b, TRUE', '2024-01-01', 'NA']],
        [
          'nested',
          'string',
          [
            'u, v, 1, 2',
            '0.1234568',
            'function (x, ...) , UseMethod("mean")',
            '1, 10',
            '1',
            '1',
            '1',
          ],
        ],
      ]
    );
  });

  test('a column that cannot be read says so, and leaves the others visible', async () => {
    const { columns } = await prepare(`local({
      setClass("Period", contains = "numeric", slots = c(hour = "numeric"))
      d <- data.frame(id = 1:2)
      d$cube <- array(1:8, c(2, 2, 2))
      d$time <- new("Period", c(4, 5), hour = c(1, 2))
      d$record <- structure(list(from = 1:2, to = 3:4), class = c("vctrs_rcrd", "vctrs_vctr"))
      d$cell <- list(new("Period", 6, hour = 3), ftable(table(1:2, 1:2)))
      d$code <- expression(a + b, c)
      d$counts <- ftable(table(c("f", "m"), c("n", "y")))
      d$hex <- structure(1:4, dim = c(2L, 2L), class = "hexmode")
      d$roman <- structure(1:4, dim = c(2L, 2L), class = "roman")
      d$none <- data.frame(row.names = 1:2)
      d$empty <- matrix(0, 2, 0)
      d <- unclass(d)
      d$short <- 1L
      class(d) <- "data.frame"
      d
    })`);
    expect(columns).toEqual([
      ['id', 'integer', [1, 2]],
      ['cube', 'string', Array(2).fill('<array: cannot be shown yet>')],
      ['time', 'string', Array(2).fill('<Period: cannot be shown yet>')],
      ['record', 'string', Array(2).fill('<vctrs_rcrd: cannot be shown yet>')],
      ['cell', 'string', ['<Period: cannot be shown yet>', '<ftable: cannot be shown yet>']],
      ['code', 'string', Array(2).fill('<expression: cannot be shown yet>')],
      ['counts.1', 'string', Array(2).fill('<ftable: cannot be shown yet>')],
      ['counts.2', 'string', Array(2).fill('<ftable: cannot be shown yet>')],
      ['hex', 'string', Array(2).fill('<hexmode: cannot be shown yet>')],
      ['roman', 'string', Array(2).fill('<roman: cannot be shown yet>')],
      ['none', 'string', Array(2).fill('<data.frame: cannot be shown yet>')],
      ['empty', 'string', Array(2).fill('<matrix: cannot be shown yet>')],
      ['short', 'string', Array(2).fill('<integer: cannot be shown yet>')],
    ]);
  });
});

// R cannot print these without the bit64 package. The expected values are the
// integers whose bits were written to the file.
describe('integer64', () => {
  const max = 2n ** 63n - 1n;

  test.each<[string, (bigint | null)[]]>([
    ['the extremes', [max, -max, null, 0n]],
    ['just above 2^53', [2n ** 53n + 1n, -(2n ** 53n) - 1n, 2n ** 53n, -1n]],
    ['zeros in the middle', [10n ** 18n, 9_000_000_000_000_001n, -(10n ** 18n) - 7n]],
    ['each half of the bits', [2n ** 62n, -(2n ** 62n), 2n ** 62n + 2n ** 31n, -(2n ** 32n)]],
  ])('%s: exact, as text', async (_, values) => {
    const { columns } = await prepare(`list(n = ${integer64(values)})`);
    expect(columns).toEqual([['n', 'string', values.map((v) => v?.toString() ?? null)]]);
  });

  test('below 2^53: numbers', async () => {
    const values = [
      2n ** 53n - 1n,
      1n - 2n ** 53n,
      2n ** 32n,
      -(2n ** 32n),
      2n ** 31n,
      -1n,
      0n,
      null,
    ];
    const { columns } = await prepare(`list(n = ${integer64(values)})`);
    expect(columns).toEqual([['n', 'float', values.map((v) => (v === null ? null : Number(v)))]]);
  });

  test('in a list column', async () => {
    const { columns } = await prepare(
      `list(id = 1:2, n = list(${integer64([5n, null])}, ${integer64([1_234_567_890_123n])}))`
    );
    expect(columns[1]).toEqual(['n', 'string', ['5, NA', '1234567890123']]);
  });

  test('in a matrix', async () => {
    const { columns } = await prepare(
      `structure(${integer64([1n, 2n, max, 4n])}, dim = c(2L, 2L))`
    );
    expect(columns).toEqual([
      ['[,1]', 'float', [1, 2]],
      ['[,2]', 'string', [max.toString(), '4']],
    ]);
  });

  test('in a table that is cut', async () => {
    const { columns } = await prepare(`list(n = ${integer64([7n, 8n, 9n])})`, 2);
    expect(columns).toEqual([['n', 'float', [7, 8]]]);
  });
});

describe('names', () => {
  test('row names come first', async () => {
    await expectColumns('data.frame(mpg = c(21, 22.8), row.names = c("Mazda RX4", "Datsun 710"))', [
      ['(row names)', 'string', ['Mazda RX4', 'Datsun 710']],
      ['mpg', 'float', [21, 22.8]],
    ]);
  });

  test('automatic row numbers are not shown', async () => {
    await expectColumns('data.frame(n = 1:4)[c(2, 4), , drop = FALSE]', [['n', 'integer', [2, 4]]]);
  });

  test('duplicate names keep every column', async () => {
    await expectColumns(
      `structure(list(1:2, 3:4, 5:6), names = c("a", "a", "(row names)"),
        class = "data.frame", row.names = c("r1", "r2"))`,
      [
        ['(row names)', 'string', ['r1', 'r2']],
        ['a', 'integer', [1, 2]],
        ['a.1', 'integer', [3, 4]],
        ['(row names).1', 'integer', [5, 6]],
      ]
    );
  });

  test('duplicate row names of a matrix are kept', async () => {
    await expectColumns('matrix(1:2, 2, dimnames = list(c("g", "g"), "a"))', [
      ['(row names)', 'string', ['g', 'g']],
      ['a', 'integer', [1, 2]],
    ]);
  });

  test('columns without a name get the one R prints', async () => {
    await expectColumns('matrix(1:4, 2)', [
      ['[,1]', 'integer', [1, 2]],
      ['[,2]', 'integer', [3, 4]],
    ]);
    await expectColumns('list(1:2, b = 3:4)', [
      ['[[1]]', 'integer', [1, 2]],
      ['b', 'integer', [3, 4]],
    ]);
    await expectColumns('list(1:2)', [['[[1]]', 'integer', [1, 2]]]);
    await expectColumns('setNames(list(1:2, 3:4), c(NA, "b"))', [
      ['<NA>', 'integer', [1, 2]],
      ['b', 'integer', [3, 4]],
    ]);
    await expectColumns(
      'local({ d <- data.frame(id = 1:2); d$m <- matrix(1:4, 2); d$one <- matrix(5:6); d })',
      [
        ['id', 'integer', [1, 2]],
        ['m.1', 'integer', [1, 2]],
        ['m.2', 'integer', [3, 4]],
        ['one', 'integer', [5, 6]],
      ]
    );
  });

  test('data frames without names keep every column', async () => {
    await expectColumns('unname(data.frame(1:2, 3:4))', [
      ['', 'integer', [1, 2]],
      ['.1', 'integer', [3, 4]],
    ]);
    await expectColumns(
      `local({
        d <- data.frame(id = 1:2)
        d$v <- unname(data.frame(1:2, 3:4))
        d$one <- unname(data.frame(5:6))
        d
      })`,
      [
        ['id', 'integer', [1, 2]],
        ['v.', 'integer', [1, 2]],
        ['v..1', 'integer', [3, 4]],
        ['', 'integer', [5, 6]],
      ]
    );
  });

  test('the names of the values of a list are its row names', async () => {
    await expectColumns('list(n = c(x = 1L, y = 2L), m = c(x = 3L, y = 4L), text = c("a", "b"))', [
      ['(row names)', 'string', ['x', 'y']],
      ['n', 'integer', [1, 2]],
      ['m', 'integer', [3, 4]],
      ['text', 'string', ['a', 'b']],
    ]);
    // Names that disagree cannot be the names of the rows.
    await expectColumns('list(a = c(x = 1L, y = 2L), b = c(y = 3L, x = 4L))', [
      ['a', 'integer', [1, 2]],
      ['b', 'integer', [3, 4]],
    ]);
  });

  test('unusual names are kept as they are', async () => {
    const names = ['a b', '\\u00e9t\\u00e9', 'quote \\" and \\\\', '<b>'];
    const code = `setNames(list(1L, 2L, 3L, 4L), c(${names.map((n) => `"${n}"`).join(', ')}))`;
    const expected: Column[] = [
      ['a b', 'integer', [1]],
      ['été', 'integer', [2]],
      ['quote " and \\', 'integer', [3]],
      ['<b>', 'integer', [4]],
    ];
    await expectColumns(code, expected);
    await expectColumns(`structure(${code}, class = "data.frame", row.names = 1L)`, expected);
  });
});

describe('shapes', () => {
  test('matrix and data frame columns are split, and still converted', async () => {
    await expectColumns(
      `local({
        d <- data.frame(id = 1:2)
        d$m <- matrix(1:4, 2, dimnames = list(NULL, c("u", "v")))
        d$nested <- data.frame(size = factor(c("small", "large")), n = 5:6)
        d$nested$deep <- data.frame(day = as.Date(c("2024-01-01", NA)))
        d
      })`,
      [
        ['id', 'integer', [1, 2]],
        ['m.u', 'integer', [1, 2]],
        ['m.v', 'integer', [3, 4]],
        ['nested.size', 'string', ['small', 'large']],
        ['nested.n', 'integer', [5, 6]],
        ['nested.day', 'string', ['2024-01-01', null]],
      ]
    );
  });

  test('matrices', async () => {
    await expectColumns('matrix(1:4, 2, dimnames = list(c("r1", "r2"), c("a", "b")))', [
      ['(row names)', 'string', ['r1', 'r2']],
      ['a', 'integer', [1, 2]],
      ['b', 'integer', [3, 4]],
    ]);
  });

  test('lists inside a list are one column, never repeated', async () => {
    await expectColumns('list(id = 1:2, items = list("p", "q"))', [
      ['id', 'integer', [1, 2]],
      ['items', 'string', ['p', 'q']],
    ]);
    await expectColumns('list(params = list(alpha = 0.5, beta = 1:3))', [
      ['(row names)', 'string', ['alpha', 'beta']],
      ['params', 'string', ['0.5', '1, 2, 3']],
    ]);
  });

  test('classes stored as a list are one column', async () => {
    await expectColumns('numeric_version(c("1.2.3", "4.5"))', [['x', 'string', ['1.2.3', '4.5']]]);
    await expectColumns('I(list(1:3, "a"))', [['x', 'string', ['1, 2, 3', 'a']]]);
    await expectColumns(
      `local({
        days <- as.POSIXlt(c("2024-01-01 10:00:00", "2024-06-01 10:00:00"), tz = "UTC")
        days$sec <- 0 # one value for two dates
        days
      })`,
      [['x', 'string', ['2024-01-01 10:00:00 UTC', '2024-06-01 10:00:00 UTC']]]
    );
  });

  test('flat contingency tables have one row per count', async () => {
    const { columns } = await prepare(
      'ftable(table(sex = c("f", "m", "m"), ok = c("n", "n", "y")))'
    );
    expect(columns).toEqual([
      ['sex', 'string', ['f', 'm', 'f', 'm']],
      ['ok', 'string', ['n', 'n', 'y', 'y']],
      ['Freq', 'integer', [1, 1, 0, 1]],
    ]);
  });

  test('contingency tables keep their layout', async () => {
    await expectColumns('table(c("u", "u", "v"), c("a", "b", "a"))', [
      ['(row names)', 'string', ['u', 'v']],
      ['a', 'integer', [1, 1]],
      ['b', 'integer', [1, 0]],
    ]);
  });

  test('tibbles and data.tables open without their package', async () => {
    for (const classes of ['"tbl_df", "tbl"', '"data.table"']) {
      await expectColumns(
        `structure(list(size = factor(c("small", "large"))), row.names = c(NA, -2L),
          class = c(${classes}, "data.frame"))`,
        [['size', 'string', ['small', 'large']]]
      );
    }
  });

  test('zero rows keep their columns', async () => {
    const result = await prepare(
      'data.frame(size = factor("small"), day = as.Date("2024-01-01"), n = 1.5)[0, ]'
    );
    expect(result).toEqual({
      columns: [
        ['size', 'string', []],
        ['day', 'string', []],
        ['n', 'float', []],
      ],
      totalRows: 0,
      shownRows: 0,
    });
  });

  test('long tables are cut, and say so', async () => {
    const result = await prepare('data.frame(n = 1:5)', 3);
    expect(result).toEqual({ columns: [['n', 'integer', [1, 2, 3]]], totalRows: 5, shownRows: 3 });
  });
});

describe('objects that cannot be shown are refused with a reason', () => {
  test.each([
    ['1:3', 'integer'],
    ['NULL', 'NULL'],
    ['function(x) x', 'function'],
    ['new.env()', 'environment'],
    ['lm(mpg ~ wt, mtcars)', 'lm'],
    ['array(1:8, c(2, 2, 2))', 'array'],
    ['list(a = 1:3, b = 1:2)', 'list'],
    // as.data.frame() would repeat 1:2 to fill four rows.
    ['list(a = 1:4, b = 1:2)', 'list'],
    ['list(a = 1:3, b = NULL)', 'list'],
    ['list(model = lm(mpg ~ wt, mtcars))', 'list'],
    ['list(f = mean)', 'list'],
    ['structure(1:4, dim = c(2L, 2L), class = "hexmode")', 'hexmode'],
  ])('%s', async (object, className) => {
    await expect(prepare(object)).rejects.toThrow(
      `This object (${className}) cannot be shown as a table yet.`
    );
  });

  test('a class whose text is not one value per row', async () => {
    const { columns } = await prepare('citation()');
    expect(columns).toEqual([['x', 'string', ['<citation: cannot be shown yet>']]]);
  });

  test('a data frame without columns', async () => {
    await expect(prepare('data.frame()')).rejects.toThrow('This object has no columns.');
  });
});

// webR downloads each R package on its own, and goes on without those that fail.
test('only base R is called', async () => {
  const missing = await webR.evalR(`local({
    code <- quote(${PREPARE_OBJECT_R})
    called <- setdiff(all.names(code), all.names(code, functions = FALSE))
    Filter(function(name) !exists(name, envir = baseenv(), inherits = FALSE), called)
  })`);
  expect(await missing.toJs()).toMatchObject({ values: [] });
});

test('these tests run the same webR version as the viewer', () => {
  const { version } = JSON.parse(readFileSync('node_modules/webr/package.json', 'utf8'));
  const viewer = readFileSync('src/rdataEditorProvider.ts', 'utf8');
  expect(viewer).toContain(`https://webr.r-wasm.org/v${version}/webr.mjs`);
});
