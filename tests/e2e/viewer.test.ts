import { mkdir, mkdtemp, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, test } from 'vitest';
import { integer64, startR } from '../webr';
import {
  closeTab,
  installExtension,
  openFromExplorer,
  openVSCode,
  screen,
  selectObject,
  type VSCode,
} from './vscode';

const FILES_R = `
  orders <- data.frame(
    size = factor(c("small", "large", NA)),
    day = as.Date(c("2024-01-01", NA, "2024-12-31")),
    paid = as.POSIXct(c("2024-01-01 00:30:00", "2024-07-01 12:00:00", NA), tz = "Europe/Paris"),
    price = c(0.0004, 123456.789, NA),
    row.names = c("first", "second", "third")
  )
  orders$id <- ${integer64([2n ** 53n + 1n, -1n, null])}
  saveRDS(orders, "/tmp/orders.rds")
  saveRDS(data.frame(n = seq_len(100001)), "/tmp/long.rds")

  model <- lm(mpg ~ wt, mtcars)
  sizes <- data.frame(size = factor(c("small", "large")))
  years <- data.frame(place = "Lyon", "2024" = 1L, "2023" = 2L, check.names = FALSE)
  names(years)[3] <- ""
  save(model, orders, sizes, years, file = "/tmp/several.RData")

  assign('it\\'s "quoted" \\\\ <b>', data.frame(n = 1L))
  assign("\\u00e9t\\u00e9 2024", data.frame(n = 2L))
  save(list = c('it\\'s "quoted" \\\\ <b>', "\\u00e9t\\u00e9 2024"), file = "/tmp/names.rda")
`;

const ORDERS = {
  status: '3 rows, 6 columns',
  error: null,
  rows: [
    ['(row names)', 'size', 'day', 'paid', 'price', 'id'],
    ['first', 'small', '2024-01-01', '2024-01-01 00:30:00 CET', '0.0004', '9007199254740993'],
    ['second', 'large', '-', '2024-07-01 12:00:00 CEST', '123,456.8', '-1'],
    ['third', '-', '2024-12-31', '-', '-', '-'],
  ],
};

// More of the user's own files to open, if any.
const extraDir = process.env.E2E_FILES_DIR && resolve(process.env.E2E_FILES_DIR);
const extraFiles = extraDir
  ? (await readdir(extraDir)).filter((name) => /\.(rds|rdata|rda)$/i.test(name))
  : [];

let dir: string;
beforeAll(async () => {
  dir = await mkdtemp(join(tmpdir(), 'rdv-'));
  await mkdir(join(dir, 'files'));
  const webR = await startR();
  await webR.evalRVoid(FILES_R);
  for (const name of ['orders.rds', 'long.rds', 'several.RData', 'names.rda']) {
    await writeFile(join(dir, 'files', name), await webR.FS.readFile(`/tmp/${name}`));
  }
  webR.close();
  await installExtension(dir);
});
afterAll(() => rm(dir, { recursive: true, force: true, maxRetries: 5 }));

/** Opens a folder in VS Code for the tests of the current describe block. */
function useVSCode(timeZone: string, folder: () => string): () => VSCode {
  let vscode: VSCode;
  beforeAll(async () => {
    vscode = await openVSCode(dir, folder(), timeZone);
  });
  afterAll(() => vscode?.close());
  beforeEach(({ onTestFailed, task }) => {
    onTestFailed(async () => {
      const path = `.vscode-test/screenshots/${task.name.replace(/\W+/g, '-')}.png`;
      await vscode.page.screenshot({ path });
    });
  });
  afterEach(() => {
    expect(vscode.conflictSeen(), '"multiple default editors" warning').toBe(false);
  });
  return () => vscode;
}

describe('east of UTC', () => {
  const vscode = useVSCode('Europe/Paris', () => join(dir, 'files'));

  test('an .rds file shows the values R prints', async () => {
    const viewer = await openFromExplorer(vscode().page, 'orders.rds');
    await expect.poll(() => screen(viewer)).toEqual(ORDERS);
  });

  test('a long file is cut, and says so', async () => {
    const viewer = await openFromExplorer(vscode().page, 'long.rds');
    await expect
      .poll(() => screen(viewer))
      .toMatchObject({ status: 'first 100,000 of 100,001 rows, 1 column', error: null });
  });

  test('an .RData file switches between objects, even after one that cannot be shown', async () => {
    const viewer = await openFromExplorer(vscode().page, 'several.RData');
    const refused = {
      status: 'Error',
      error: expect.stringContaining('This object (lm) cannot be shown as a table yet.'),
      rows: null,
    };
    await expect.poll(() => screen(viewer)).toEqual(refused);

    await selectObject(viewer, 'orders');
    await expect.poll(() => screen(viewer)).toEqual(ORDERS);

    await selectObject(viewer, 'model');
    await expect.poll(() => screen(viewer)).toEqual(refused);

    await selectObject(viewer, 'sizes');
    await expect
      .poll(() => screen(viewer))
      .toEqual({
        status: '2 rows, 1 column',
        error: null,
        rows: [['size'], ['small'], ['large']],
      });

    await selectObject(viewer, 'years');
    await expect
      .poll(() => screen(viewer))
      .toMatchObject({
        rows: [
          ['place', '2024', ''],
          ['Lyon', '1', '2'],
        ],
      });
  });

  test('an .rda file opens objects with unusual names', async () => {
    const viewer = await openFromExplorer(vscode().page, 'names.rda');
    for (const [name, value] of [
      ['été 2024', '2'],
      ['it\'s "quoted" \\ <b>', '1'],
    ] as const) {
      await selectObject(viewer, name);
      await expect
        .poll(() => screen(viewer))
        .toEqual({ status: '1 row, 1 column', error: null, rows: [['n'], [value]] });
    }
  });
});

describe('west of UTC', () => {
  const vscode = useVSCode('America/Los_Angeles', () => join(dir, 'files'));

  test('dates are not shifted', async () => {
    const viewer = await openFromExplorer(vscode().page, 'orders.rds');
    await expect.poll(() => screen(viewer)).toEqual(ORDERS);
  });
});

describe.runIf(extraDir)('files of E2E_FILES_DIR', () => {
  const vscode = useVSCode('UTC', () => extraDir as string);

  test('there is at least one file', () => {
    expect(extraFiles).not.toEqual([]);
  });

  test.each(extraFiles)('%s opens', async (name) => {
    const { page } = vscode();
    const viewer = await openFromExplorer(page, name);
    await expect.poll(() => screen(viewer)).toMatchObject({ error: null });
    // Each open viewer keeps its own R in memory.
    await closeTab(page, name);
  });
});
