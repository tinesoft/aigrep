'use strict';

// Launcher for an npm bin of aigrep (`aigrep` in @aigrep/cli, `aigrep-mcp` in @aigrep/mcp, each
// its package's only bin, so `npx` knows what to run): resolves the prebuilt binary of that name
// from this platform's @aigrep/* package and runs it. The binary's crate has the same name, so
// `cargo install <name>` builds it from source.
//
// packages/aigrep/lib/launch.js and packages/mcp/lib/launch.js are the same file: change both
// (packages/mcp/test/launch.test.ts checks it).

const { spawnSync } = require('node:child_process');

const PLATFORM_PACKAGES = {
    'darwin-arm64': '@aigrep/darwin-arm64',
    'darwin-x64': '@aigrep/darwin-x64',
    'linux-x64': '@aigrep/linux-x64-gnu',
    'linux-arm64': '@aigrep/linux-arm64-gnu',
    'win32-x64': '@aigrep/win32-x64-msvc',
};

function launch(name) {
    const key = `${process.platform}-${process.arch}`;
    const pkgName = PLATFORM_PACKAGES[key];

    if (!pkgName) {
        console.error(`${name}: no prebuilt binary for ${key}.`);
        console.error(`Install from source instead: cargo install ${name}`);
        process.exit(1);
    }

    let binPath;
    try {
        const pkgJsonPath = require.resolve(`${pkgName}/package.json`);
        const pkgDir = pkgJsonPath.slice(0, -'package.json'.length);
        const binName = process.platform === 'win32' ? `${name}.exe` : name;
        binPath = `${pkgDir}bin/${binName}`;
    } catch {
        console.error(
            `${name}: platform package "${pkgName}" is not installed.`,
        );
        console.error(`Install from source instead: cargo install ${name}`);
        process.exit(1);
    }

    const result = spawnSync(binPath, process.argv.slice(2), {
        stdio: 'inherit',
    });

    if (result.error) {
        console.error(
            `${name}: failed to launch binary — ${result.error.message}`,
        );
        process.exit(1);
    }

    process.exit(result.status ?? 1);
}

module.exports = { launch };
