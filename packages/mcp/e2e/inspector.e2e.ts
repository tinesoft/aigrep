// The release `aigrep-mcp` driven end to end by the MCP Inspector CLI, on the cla fixture
// corpus, so that a protocol-level regression (a bad schema, a broken tool, a missing prompt)
// fails the build. Inspector CLI flags, exit codes and env rules, as verified:
// .scratch/mcp-server/research/inspector-cli.md.

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
    cpSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    rmSync,
    statSync,
    writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

const pkgDir = path.resolve(__dirname, '..');
const root = path.resolve(pkgDir, '../..');
const exe = process.platform === 'win32' ? '.exe' : '';

/** The binary `mcp-npm:build-server` builds, unless AIGREP_MCP_BIN names another. */
const binary =
    process.env.AIGREP_MCP_BIN ??
    path.join(root, 'dist/target/aigrep-mcp/release', `aigrep-mcp${exe}`);
const inspector = path.join(pkgDir, 'node_modules/.bin/mcp-inspector');
const fixture = path.join(root, 'crates/aigrep-core/tests/fixtures/cla/home');
const tinyModel = path.join(
    root,
    'crates/aigrep-core/tests/fixtures/semantic/tiny',
);

const S1 = 'cla:11111111-1111-4111-8111-111111111111';

let tmp: string;
let config: string;

beforeAll(() => {
    tmp = mkdtempSync(path.join(tmpdir(), 'aigrep-mcp-e2e-'));
    const home = path.join(tmp, 'home');
    cpSync(fixture, home, { recursive: true });
    const server = (aigrepHome: string) => ({
        command: binary,
        args: [],
        env: { HOME: home, AIGREP_HOME: aigrepHome, TZ: 'UTC' },
    });
    const semanticHome = path.join(tmp, 'aigrep-semantic');
    installTinyModel(semanticHome);
    config = path.join(tmp, 'mcp.json');
    writeFileSync(
        config,
        JSON.stringify({
            mcpServers: {
                aigrep: server(path.join(tmp, 'aigrep')),
                'aigrep-semantic': server(semanticHome),
            },
        }),
    );
});

/**
 * Installs the tiny test Semantic model under `aigrepHome` as `aigrep index --semantic
 * --semantic-model <path>` leaves it (aigrep-core `semantic::install`), so that this test needs
 * only the `aigrep-mcp` binary. Nothing is embedded: the server does that before answering.
 */
function installTinyModel(aigrepHome: string) {
    const spec = JSON.parse(
        readFileSync(path.join(tinyModel, 'aigrep-model.json'), 'utf8'),
    );
    const dir = path.join(aigrepHome, 'semantic', spec.id);
    mkdirSync(dir, { recursive: true });
    const names = [
        'model.safetensors',
        'config.json',
        'tokenizer.json',
        'aigrep-model.json',
    ];
    const files = names.map((name) => {
        const from = path.join(tinyModel, name);
        cpSync(from, path.join(dir, name));
        return {
            name,
            size: statSync(from).size,
            sha256: createHash('sha256')
                .update(readFileSync(from))
                .digest('hex'),
        };
    });
    writeFileSync(
        path.join(dir, 'manifest.json'),
        JSON.stringify({
            id: spec.id,
            dims: spec.dims,
            max_tokens: spec.max_tokens,
            pooling: spec.pooling,
            query_prefix: spec.query_prefix,
            passage_prefix: spec.passage_prefix,
            threshold: null,
            files,
        }),
    );
}

afterAll(() => {
    rmSync(tmp, { recursive: true, force: true });
});

interface Run {
    status: number | null;
    stdout: string;
    stderr: string;
}

/** Runs `mcp-inspector --cli --config … --server aigrep <args>`. */
function inspect(...args: string[]): Run {
    return inspectServer('aigrep', ...args);
}

/** Runs `mcp-inspector --cli --config … --server <server> <args>`. */
function inspectServer(server: string, ...args: string[]): Run {
    const env: NodeJS.ProcessEnv = {
        ...process.env,
        // The Inspector's own state, kept out of the developer's home.
        HOME: path.join(tmp, 'inspector-home'),
        MCP_INSPECTOR_SECRET_STORE: 'memory',
    };
    // A calling-Session id from the developer's shell must not reach the run.
    for (const name of [
        'CLAUDE_CODE_SESSION_ID',
        'AGENT_SESSION_ID',
        'QWEN_CODE_SESSION_ID',
        'COPILOT_AGENT_SESSION_ID',
    ]) {
        delete env[name];
    }
    const r = spawnSync(
        inspector,
        ['--cli', '--config', config, '--server', server, ...args],
        { encoding: 'utf8', env, timeout: 60_000 },
    );
    if (r.error) throw r.error;
    return { status: r.status, stdout: r.stdout, stderr: r.stderr };
}

/** A successful `--format json` run's MCP result. */
function result(r: Run): any {
    expect(r.status, `${r.stdout}\n${r.stderr}`).toBe(0);
    const out = JSON.parse(r.stdout);
    expect(out.error, r.stdout).toBeUndefined();
    return out.result;
}

function call(tool: string, args: object, server = 'aigrep'): any {
    const r = callResult(tool, args, server);
    expect(r.isError ?? false, JSON.stringify(r)).toBe(false);
    return r.structuredContent;
}

/**
 * A `tools/call` run's MCP result, error or not: an `isError` result exits 5, with the result
 * still on stdout.
 */
function callResult(tool: string, args: object, server = 'aigrep'): any {
    const r = inspectServer(
        server,
        '--method',
        'tools/call',
        '--tool-name',
        tool,
        '--tool-args-json',
        JSON.stringify(args),
        '--format',
        'json',
    );
    expect([0, 5], `${r.stdout}\n${r.stderr}`).toContain(r.status);
    const out = JSON.parse(r.stdout);
    expect(out.error, r.stdout).toBeUndefined();
    expect(out.result.isError ?? false).toBe(r.status === 5);
    return out.result;
}

/** The `search_sessions` description `tools/list` gives on `server`. */
function searchDescription(server: string): string {
    const r = inspectServer(
        server,
        '--method',
        'tools/list',
        '--format',
        'json',
    );
    return result(r).tools.find(
        (t: { name: string }) => t.name === 'search_sessions',
    ).description;
}

/** The recall prompt's text on `server`. */
function recallText(server: string): string {
    const r = inspectServer(
        server,
        '--method',
        'prompts/get',
        '--prompt-name',
        'recall',
        '--prompt-args',
        'topic=retry backoff',
        '--format',
        'json',
    );
    return JSON.stringify(result(r).messages);
}

describe('aigrep-mcp under the MCP Inspector CLI', () => {
    it('lists the four tools with portable schemas', () => {
        const r = inspect(
            '--method',
            'tools/list',
            '--strict',
            '--format',
            'json',
        );
        const tools = result(r).tools;
        expect(r.stderr).toMatch(/\b0 errors\b/);
        expect(tools.map((t: { name: string }) => t.name).sort()).toEqual([
            'list_sources',
            'read_session',
            'search_sessions',
            'sessions_for_file',
        ]);
    });

    it('searches the Index with search_sessions', () => {
        const s = call('search_sessions', { text: 'rate limit' });
        expect(s.indexing).toBe(false);
        expect(s.total).toBe(3);
        expect(s.sessions[0].session).toBe(S1);
        expect(s.sessions[0].resume).toBe(
            'claude --resume 11111111-1111-4111-8111-111111111111',
        );
        expect(s.sessions[0].hits[0].text).toBe(
            'Why does the API client keep failing with a Rate Limit error?',
        );
    });

    it('reads a Session with read_session', () => {
        const s = call('read_session', { session: S1, limit: 3 });
        expect(s.session.session).toBe(S1);
        expect(s.messageCount).toBe(10);
        expect(s.truncated).toBe(true);
        expect(s.messages.map((m: { msgIdx: number }) => m.msgIdx)).toEqual([
            0, 1, 2,
        ]);
    });

    it('finds the Sessions that touched a file with sessions_for_file', () => {
        const s = call('sessions_for_file', {
            path: '/tmp/demo/src/client.rs',
        });
        expect(s.path).toBe('/tmp/demo/src/client.rs');
        expect(s.total).toBe(1);
        expect(s.sessions[0].session).toBe(S1);
        expect(s.sessions[0].title).toBe('Fix rate limit retries');
    });

    it('lists the Harnesses with list_sources', () => {
        const s = call('list_sources', {});
        const cla = s.sources.find(
            (x: { harness: string }) => x.harness === 'cla',
        );
        expect(cla).toMatchObject({
            harnessName: 'Claude Code',
            found: true,
            stores: ['~/.claude/projects'],
            sessions: 3,
        });
    });

    it('gets the recall prompt', () => {
        const r = result(
            inspect(
                '--method',
                'prompts/get',
                '--prompt-name',
                'recall',
                '--prompt-args',
                'topic=retry backoff',
                '--format',
                'json',
            ),
        );
        expect(r.messages.length).toBeGreaterThan(0);
        expect(JSON.stringify(r.messages)).toContain('retry backoff');
    });
});

describe('semantic search under the MCP Inspector CLI', () => {
    const WHY = 'Why does the API client keep failing with a Rate Limit error?';

    it('without the Semantic model, never offers it and refuses mode semantic with the enable hint', () => {
        expect(searchDescription('aigrep')).not.toMatch(/semantic/i);
        expect(recallText('aigrep')).not.toContain('semantic');
        const r = callResult('search_sessions', {
            text: 'rate limit',
            mode: 'semantic',
        });
        expect(r.isError).toBe(true);
        expect(JSON.stringify(r.content)).toContain('aigrep index --semantic');
    });

    it('with the Semantic model, offers it, recalls by meaning and gives each Hit its similarity', () => {
        expect(searchDescription('aigrep-semantic')).toContain('semantic');
        expect(recallText('aigrep-semantic')).toContain(
            '\\"mode\\":\\"semantic\\"',
        );
        const s = call(
            'search_sessions',
            { text: WHY, mode: 'semantic' },
            'aigrep-semantic',
        );
        const hits = s.sessions.flatMap((x: { hits: object[] }) => x.hits);
        const best = hits.reduce((a: any, b: any) =>
            (b.similarity ?? -1) > (a.similarity ?? -1) ? b : a,
        );
        expect(best.text).toBe(WHY);
        expect(best.similarity).toBeGreaterThan(0.98);
    });
});
