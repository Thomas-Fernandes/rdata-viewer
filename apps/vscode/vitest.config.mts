import { defineConfig } from 'vitest/config';

// The first run downloads VS Code, which takes seconds to start, and sometimes to answer.
export default defineConfig({
  test: { hookTimeout: 300_000, testTimeout: 30_000, expect: { poll: { timeout: 10_000 } } },
});
