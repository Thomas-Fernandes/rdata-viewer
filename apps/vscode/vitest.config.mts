import { defineConfig } from 'vitest/config';

// The first run downloads VS Code, which takes seconds to start.
export default defineConfig({ test: { hookTimeout: 300_000, testTimeout: 30_000 } });
