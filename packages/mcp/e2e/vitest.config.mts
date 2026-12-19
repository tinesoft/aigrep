// The Inspector e2e only (`mcp-npm:e2e`). The unit `test` target keeps vitest's default
// `*.test.ts` include, so it never picks up `*.e2e.ts`.
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';

export default defineConfig({
    test: {
        root: path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..'),
        include: ['e2e/**/*.e2e.ts'],
        testTimeout: 60_000,
        hookTimeout: 60_000,
    },
});
