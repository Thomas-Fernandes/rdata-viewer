import type { Frame, Page } from 'playwright-core';
import { expect, vi } from 'vitest';

export const tabs = (page: Page) => page.locator('.tabs-container .tab');

/**
 * Opens a file from the Explorer, without any other, and gives the page of its
 * viewer. After one click, the keys are still for the Explorer.
 */
export async function openFile(page: Page, name: string | RegExp, clicks = 2): Promise<Frame> {
  await closeAll(page);
  await page.getByRole('treeitem', { name, exact: true }).click({ clickCount: clicks });
  return waitForViewer(page);
}

export async function closeAll(page: Page): Promise<void> {
  // With the mouse: a key pressed in a page that closes is never answered.
  for (let count = await tabs(page).count(); count > 0; count--) {
    await tabs(page).first().click({ button: 'middle' });
    await expect.poll(() => tabs(page).count()).toBe(count - 1);
  }
  await expect.poll(() => findViewer(page)).toBeUndefined();
}

export const waitForViewer = (page: Page): Promise<Frame> =>
  vi.waitUntil(() => findViewer(page), { timeout: 15_000, interval: 50 });

/** The page of the viewer, when it is done with its file. */
async function findViewer(page: Page): Promise<Frame | undefined> {
  for (const frame of page.frames()) {
    const isReady = await frame
      .locator('.status, .message .primary')
      .isVisible()
      .catch(() => false);
    if (isReady) return frame;
  }
  return undefined;
}
