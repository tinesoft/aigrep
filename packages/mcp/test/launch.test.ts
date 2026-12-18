// The `@aigrep/mcp` launcher, tested the way npm installs it: the package in a node_modules
// next to this platform's `@aigrep/<platform>` package, which carries the prebuilt binary.

import { spawnSync } from 'node:child_process';
import {
    cpSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';

const pkgDir = path.resolve(__dirname, '..');
const root = path.resolve(pkgDir, '../..');
const exe = process.platform === 'win32' ? '.exe' : '';

// From the spec: the five platform packages the launchers pick from.
const PLATFORM_PACKAGES: Record<string, string> = {
    'darwin-arm64': '@aigrep/darwin-arm64',
    'darwin-x64': '@aigrep/darwin-x64',
    'linux-x64': '@aigrep/linux-x64-gnu',
    'linux-arm64': '@aigrep/linux-arm64-gnu',
    'win32-x64': '@aigrep/win32-x64-msvc',
};
const platformPackage =
    PLATFORM_PACKAGES[`${process.platform}-${process.arch}`];

/** The binary the Nx `aigrep-mcp:build` target builds, unless AIGREP_MCP_BIN names another. */
const builtBinary =
    process.env.AIGREP_MCP_BIN ??
    path.join(root, 'dist/target/aigrep-mcp/debug', `aigrep-mcp${exe}`);

const crateVersion = readFileSync(
    path.join(root, 'crates/aigrep-mcp/Cargo.toml'),
    'utf8',
).match(/^version = '([^']+)'/m)![1];

let project: string | undefined;
afterEach(() => {
    if (project) rmSync(project, { recursive: true, force: true });
    project = undefined;
});

/** A project with `npmPackage` (a dir of this repo) installed, and its bin's path. */
function install(npmPackage: string, bin: string) {
    project = mkdtempSync(path.join(tmpdir(), 'aigrep-launcher-'));
    const installed = path.join(
        project,
        'node_modules',
        '@aigrep',
        path.basename(npmPackage),
    );
    for (const dir of ['bin', 'lib', 'package.json']) {
        cpSync(path.join(root, npmPackage, dir), path.join(installed, dir), {
            recursive: true,
        });
    }
    return path.join(installed, 'bin', `${bin}.js`);
}

/** Installs this platform's package with `binary` as its `name` executable. */
function installPlatformPackage(name: string, binary: string) {
    const dir = path.join(project!, 'node_modules', platformPackage);
    mkdirSync(path.join(dir, 'bin'), { recursive: true });
    writeFileSync(
        path.join(dir, 'package.json'),
        JSON.stringify({ name: platformPackage, version: crateVersion }),
    );
    cpSync(binary, path.join(dir, 'bin', `${name}${exe}`));
}

const node = (script: string, ...args: string[]) =>
    spawnSync(process.execPath, [script, ...args], { encoding: 'utf8' });

describe('the @aigrep/mcp launcher', () => {
    it('is the same file as the @aigrep/cli launcher', () => {
        expect(readFileSync(path.join(pkgDir, 'lib/launch.js'), 'utf8')).toBe(
            readFileSync(
                path.join(root, 'packages/aigrep/lib/launch.js'),
                'utf8',
            ),
        );
    });

    it.runIf(platformPackage)(
        "runs this platform's aigrep-mcp binary with the given arguments",
        () => {
            const bin = install('packages/mcp', 'aigrep-mcp');
            installPlatformPackage('aigrep-mcp', builtBinary);

            const run = node(bin, '--version');

            expect(run.stderr).toBe('');
            expect(run.stdout.trim()).toBe(`aigrep-mcp ${crateVersion}`);
            expect(run.status).toBe(0);
        },
    );

    it('without a platform package, says to install aigrep-mcp from source', () => {
        const bin = install('packages/mcp', 'aigrep-mcp');

        const run = node(bin, '--version');

        expect(run.status).toBe(1);
        expect(run.stderr).toContain('cargo install aigrep-mcp');
    });
});

describe('the @aigrep/cli launcher', () => {
    it('without a platform package, says to install aigrep from source', () => {
        const bin = install('packages/aigrep', 'aigrep');

        const run = node(bin, '--version');

        expect(run.status).toBe(1);
        expect(run.stderr).toContain('cargo install aigrep\n');
    });
});
