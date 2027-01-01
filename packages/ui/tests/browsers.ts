import { build } from 'esbuild';
import { chromium, firefox, type Page } from 'playwright-core';
import { type BrowserName, POLICY } from '../../engine/tests/hosts';

const TYPES = { js: 'text/javascript', css: 'text/css' };
const PAGE_POLICY = [...POLICY, "style-src 'self'"].join('; ');
const ORIGIN = 'https://ui.test';

const SIZE = { width: 1200, height: 700 };

/** `scale` is that of the screen, as the system gives it to the browser. */
const launchers = {
  chromium: (scale: number) =>
    chromium.launch({
      args: [`--force-device-scale-factor=${scale}`, `--window-size=${SIZE.width},${SIZE.height}`],
      // Playwright hides the scrollbars, but these tests drag them.
      ignoreDefaultArgs: ['--hide-scrollbars'],
    }),
  firefox: (scale: number) =>
    firefox.launch({
      env: {
        ...process.env,
        MOZ_HEADLESS_WIDTH: `${Math.round(SIZE.width * scale)}`,
        MOZ_HEADLESS_HEIGHT: `${Math.round(SIZE.height * scale)}`,
      },
      firefoxUserPrefs: { 'layout.css.devPixelsPerPx': `${scale}` },
    }),
};

/**
 * Gives a function that opens a file of this folder as a page. Each page has its
 * own browser: Firefox slows down those that are not in front. With a real `scale`,
 * the page cannot be resized; with an imitated `ratio`, its lines are blurred.
 */
export async function buildPage(name: BrowserName, entry: string) {
  const { outputFiles } = await build({
    entryPoints: {
      page: `${import.meta.dirname}/${entry}`,
      style: `${import.meta.dirname}/../src/style.css`,
    },
    bundle: true,
    write: false,
    outdir: '/',
  });
  const files = new Map(outputFiles.map(({ path, text }) => [path, text]));
  files.set(
    '/',
    '<!doctype html><link rel="stylesheet" href="/style.css"><script type="module" src="/page.js"></script>'
  );

  return async ({
    scale,
    ratio = 1,
    hasTouch = false,
  }: {
    scale?: number;
    ratio?: number;
    hasTouch?: boolean;
  } = {}): Promise<Page> => {
    const browser = await launchers[name](scale ?? 1);
    const page = await browser.newPage(
      scale ? { viewport: null } : { viewport: SIZE, deviceScaleFactor: ratio, hasTouch }
    );
    page.setDefaultTimeout(10_000);
    page.on('close', () => browser.close());
    await page.route('**', (route) => {
      const { pathname } = new URL(route.request().url());
      const type = pathname === '/' ? 'text/html' : TYPES[pathname.endsWith('.js') ? 'js' : 'css'];
      const headers = { 'content-type': type, 'content-security-policy': PAGE_POLICY };
      return route.fulfill({ headers, body: files.get(pathname) ?? '' });
    });
    await page.goto(ORIGIN);
    return page;
  };
}
