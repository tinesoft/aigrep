#!/usr/bin/env node
// Smoke-tests the npm packages before a release can ship them. Run from the workspace root:
//
//   node tools/scripts/npm-smoke.mjs
//
// 1. Stages this machine's `aigrep` and `aigrep-mcp` binaries (AIGREP_BIN and AIGREP_MCP_BIN, else
//    debug builds) as a release archive.
// 2. Packs the packages with tools/scripts/npm-publish.mjs (PACK_DIR mode), at a throwaway
//    version that is never on npm, so nothing is fetched from or sent to the registry.
// 3. Installs the tarballs in a temp project and globally into a temp prefix, then checks that
//    `npx @aigrep/cli` and `npx @aigrep/mcp` run, that each launcher package has one bin (so npx
//    knows what to run), that `aigrep` and `aigrep-mcp` are the only commands installed, and that
//    the `aigrep init bash` wrapper runs the real binary.
// Unix only (the CI runners): the Windows package is not packed.

import { execFileSync } from 'node:child_process';
import {
    cpSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    readdirSync,
    rmSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const TARGETS = {
    'darwin-arm64': 'aarch64-apple-darwin',
    'darwin-x64': 'x86_64-apple-darwin',
    'linux-x64': 'x86_64-unknown-linux-gnu',
    'linux-arm64': 'aarch64-unknown-linux-gnu',
};
const TAG = 'v0.0.0-smoke';

const target = TARGETS[`${process.platform}-${process.arch}`];
if (!target) {
    console.error(
        `npm-smoke: no npm package for ${process.platform}-${process.arch}`,
    );
    process.exit(1);
}

const crateVersion = readFileSync('crates/aigrep/Cargo.toml', 'utf8').match(
    /^version = '([^']+)'/m,
)[1];
const run = (cmd, args, opts = {}) =>
    (execFileSync(cmd, args, { encoding: 'utf8', ...opts }) ?? '').trim();
const check = (ok, what) => {
    if (!ok) {
        console.error(`✗ ${what}`);
        process.exit(1);
    }
    console.log(`✓ ${what}`);
};

/** The `name` binary: `envVar` names a built one, else a debug build of the `name` crate. */
function binary(name, envVar) {
    if (process.env[envVar]) return process.env[envVar];
    const targetDir = `dist/target/${name}`;
    run('cargo', ['build', '-q', '-p', name, '--target-dir', targetDir], {
        stdio: 'inherit',
    });
    return path.join(targetDir, 'debug', name);
}
const bins = {
    aigrep: binary('aigrep', 'AIGREP_BIN'),
    'aigrep-mcp': binary('aigrep-mcp', 'AIGREP_MCP_BIN'),
};

const work = mkdtempSync(path.join(tmpdir(), 'aigrep-npm-smoke-'));
try {
    // 1. The archive npm-publish.mjs expects: aigrep-<tag>-<target>.tar.gz holding one dir.
    const name = `aigrep-${TAG}-${target}`;
    const staged = path.join(work, 'stage', name);
    mkdirSync(staged, { recursive: true });
    for (const [name, bin] of Object.entries(bins)) {
        cpSync(bin, path.join(staged, name));
    }
    for (const doc of ['LICENSE', 'THIRD_PARTY_NOTICES.md']) {
        cpSync(doc, path.join(staged, doc));
    }
    const artifacts = path.join(work, 'artifacts');
    mkdirSync(artifacts);
    run('tar', [
        'czf',
        path.join(artifacts, `${name}.tar.gz`),
        '-C',
        path.dirname(staged),
        name,
    ]);

    // 2. Pack.
    const packed = path.join(work, 'packed');
    mkdirSync(packed);
    run('node', ['tools/scripts/npm-publish.mjs'], {
        env: {
            ...process.env,
            RELEASE_TAG: TAG,
            ARTIFACTS_DIR: artifacts,
            PACK_DIR: packed,
        },
        stdio: 'inherit',
    });
    const tarballs = readdirSync(packed).map((f) => path.join(packed, f));
    check(
        tarballs.length === 3,
        `packed the CLI, the MCP server and this platform's package (${readdirSync(packed).join(', ')})`,
    );

    // 3. Install and run.
    const npm = (args, cwd) =>
        run('npm', [...args, '--no-audit', '--no-fund', '--loglevel=error'], {
            cwd,
        });
    const project = path.join(work, 'project');
    mkdirSync(project);
    npm(['init', '-y'], project);
    npm(['install', ...tarballs], project);
    const version = run('npx', ['--no-install', '@aigrep/cli', '--version'], {
        cwd: project,
    });
    check(
        version === `aigrep ${crateVersion}`,
        `npx @aigrep/cli --version prints "${version}"`,
    );
    const mcpVersion = run(
        'npx',
        ['--no-install', '@aigrep/mcp', '--version'],
        { cwd: project },
    );
    check(
        mcpVersion === `aigrep-mcp ${crateVersion}`,
        `npx @aigrep/mcp --version prints "${mcpVersion}"`,
    );
    for (const [pkg, bin] of [
        ['cli', 'aigrep'],
        ['mcp', 'aigrep-mcp'],
    ]) {
        const pkgJson = JSON.parse(
            readFileSync(
                path.join(
                    project,
                    'node_modules',
                    '@aigrep',
                    pkg,
                    'package.json',
                ),
                'utf8',
            ),
        );
        const pkgBins = Object.keys(pkgJson.bin);
        check(
            pkgBins.join() === bin,
            `${bin} is @aigrep/${pkg}'s only bin, so npx @aigrep/${pkg} knows what to run (${pkgBins.join(', ')})`,
        );
    }
    const localBins = readdirSync(
        path.join(project, 'node_modules', '.bin'),
    ).sort();
    check(
        localBins.join() === 'aigrep,aigrep-mcp',
        `aigrep and aigrep-mcp are the only bins installed (${localBins.join(', ')})`,
    );

    const prefix = path.join(work, 'global');
    npm(['install', '-g', '--prefix', prefix, ...tarballs], project);
    const globalBin = path.join(prefix, 'bin');
    const globalBins = readdirSync(globalBin).sort();
    check(
        globalBins.join() === 'aigrep,aigrep-mcp',
        `npm i -g installs only aigrep and aigrep-mcp (${globalBins.join(', ')})`,
    );

    const wrapper = run(
        'bash',
        [
            '-c',
            'eval "$(aigrep init bash)"; printf "%s " "$(type -t aigrep)"; aigrep --version',
        ],
        {
            env: {
                ...process.env,
                PATH: `${globalBin}${path.delimiter}${process.env.PATH}`,
            },
        },
    );
    check(
        wrapper === `function aigrep ${crateVersion}`,
        `the aigrep init bash wrapper runs the real aigrep ("${wrapper}")`,
    );
} finally {
    rmSync(work, { recursive: true, force: true });
}
