import { defineConfig } from 'vitest/config';

// The tests run together: on a slow computer, a page can take seconds to answer.
export default defineConfig({
  test: { testTimeout: 60_000, hookTimeout: 60_000, expect: { poll: { timeout: 10_000 } } },
});
