import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    // Shows when a download had to be tried again.
    silent: false,
    include: ['tests/**/*.test.ts'],
    // The first run downloads VS Code; webR and VS Code take seconds to start.
    hookTimeout: 300_000,
    testTimeout: 90_000,
  },
});
