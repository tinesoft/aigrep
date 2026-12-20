// Tests for semantic-models/pack.mjs. Run: node --test tools/scripts/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { buildAsset, packTar, toF16Safetensors } from './pack.mjs';

// Builds a safetensors file by hand (8-byte LE header length, JSON header, raw little-endian data).
function safetensors(tensors, metadata) {
    const header = {};
    if (metadata) header.__metadata__ = metadata;
    let offset = 0;
    const parts = [];
    for (const [name, { dtype, shape, bytes }] of Object.entries(tensors)) {
        header[name] = {
            dtype,
            shape,
            data_offsets: [offset, offset + bytes.length],
        };
        offset += bytes.length;
        parts.push(bytes);
    }
    const json = Buffer.from(JSON.stringify(header));
    const len = Buffer.alloc(8);
    len.writeBigUInt64LE(BigInt(json.length));
    return Buffer.concat([len, json, ...parts]);
}

function readSafetensors(buf) {
    const n = Number(buf.readBigUInt64LE(0));
    const header = JSON.parse(buf.subarray(8, 8 + n).toString());
    const data = buf.subarray(8 + n);
    return { headerLength: n, header, data };
}

const f32 = (...xs) => Buffer.from(new Float32Array(xs).buffer);
const u16 = (buf) => [
    ...new Uint16Array(
        buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.length),
    ),
];

test('f32 tensors become f16 with the same names and shapes, rounded to nearest', () => {
    const input = safetensors({
        'embeddings.weight': {
            dtype: 'F32',
            shape: [2, 3],
            bytes: f32(1, -2, 0.1, 65504, 1e6, 1e-7),
        },
    });
    const { header, data } = readSafetensors(toF16Safetensors(input));
    assert.deepEqual(header['embeddings.weight'], {
        dtype: 'F16',
        shape: [2, 3],
        data_offsets: [0, 12],
    });
    // Expected bit patterns from the IEEE 754 binary16 tables: 1.0, -2.0, 0.1, max, +inf, subnormal.
    assert.deepEqual(
        u16(data),
        [0x3c00, 0xc000, 0x2e66, 0x7bff, 0x7c00, 0x0002],
    );
});

test('other tensors and the metadata pass through, and the data stays 8-byte aligned', () => {
    const ids = Buffer.from(new BigInt64Array([7n, 8n]).buffer);
    const input = safetensors(
        {
            position_ids: { dtype: 'I64', shape: [2], bytes: ids },
            'pooler.bias': { dtype: 'F32', shape: [1], bytes: f32(0.5) },
        },
        { format: 'pt' },
    );
    const { headerLength, header, data } = readSafetensors(
        toF16Safetensors(input),
    );
    assert.equal(headerLength % 8, 0);
    assert.deepEqual(header.__metadata__, { format: 'pt' });
    assert.deepEqual(header.position_ids, {
        dtype: 'I64',
        shape: [2],
        data_offsets: [0, 16],
    });
    assert.deepEqual(data.subarray(0, 16), ids);
    assert.deepEqual(header['pooler.bias'], {
        dtype: 'F16',
        shape: [1],
        data_offsets: [16, 18],
    });
    assert.deepEqual(u16(data.subarray(16)), [0x3800]);
});

test('packTar writes a tar that the system tar lists and extracts byte for byte', () => {
    const dir = mkdtempSync(path.join(tmpdir(), 'pack-tar-'));
    const big = Buffer.alloc(1500, 7);
    const tar = packTar([
        { name: 'model.safetensors', data: big },
        { name: 'LICENSE', data: Buffer.from('licence text\n') },
    ]);
    assert.equal(tar.length % 512, 0);
    writeFileSync(path.join(dir, 'a.tar'), tar);
    const listing = execFileSync('tar', ['-tf', 'a.tar'], {
        cwd: dir,
        encoding: 'utf8',
    });
    assert.deepEqual(listing.trim().split('\n'), [
        'model.safetensors',
        'LICENSE',
    ]);
    execFileSync('tar', ['-xf', 'a.tar'], { cwd: dir });
    assert.deepEqual(readFileSync(path.join(dir, 'model.safetensors')), big);
    assert.equal(
        readFileSync(path.join(dir, 'LICENSE'), 'utf8'),
        'licence text\n',
    );
});

test('packTar is deterministic, so the same inputs give the same sha256', () => {
    const entries = [{ name: 'NOTICE', data: Buffer.from('x') }];
    assert.deepEqual(packTar(entries), packTar(entries));
});

const sha256 = (b) => createHash('sha256').update(b).digest('hex');

function tinyModel(sources) {
    return {
        id: 'english',
        source: {
            repo: 'Example/tiny-embed',
            revision: '0123abcd',
            license: 'Apache-2.0',
            files: Object.fromEntries(
                Object.entries(sources).map(([k, v]) => [k, sha256(v)]),
            ),
        },
        dims: 384,
        max_tokens: 512,
        pooling: 'cls',
        query_prefix: 'q: ',
        passage_prefix: '',
        threshold: null,
    };
}

function tinySources() {
    return {
        'model.safetensors': safetensors({
            w: { dtype: 'F32', shape: [2], bytes: f32(1, -2) },
        }),
        'config.json': Buffer.from('{"hidden_size":384}'),
        'tokenizer.json': Buffer.from('{"model":{}}'),
    };
}

test('buildAsset packs the f16 model, config, tokenizer, LICENSE, NOTICE and aigrep-model.json, and records each', () => {
    const sources = tinySources();
    const { tar, asset, files } = buildAsset(tinyModel(sources), sources, {
        license: 'Apache licence text',
        baseUrl: 'https://github.com/o/r/releases/download/semantic-models-v1/',
    });
    const dir = mkdtempSync(path.join(tmpdir(), 'build-asset-'));
    writeFileSync(path.join(dir, asset.name), tar);
    execFileSync('tar', ['-xf', asset.name], { cwd: dir });

    assert.equal(asset.name, 'aigrep-semantic-english-v1.tar');
    assert.equal(
        asset.url,
        'https://github.com/o/r/releases/download/semantic-models-v1/aigrep-semantic-english-v1.tar',
    );
    assert.equal(asset.size, tar.length);
    assert.equal(
        asset.sha256,
        execFileSync('sha256sum', [asset.name], {
            cwd: dir,
            encoding: 'utf8',
        }).split(' ')[0],
    );

    const names = [
        'model.safetensors',
        'config.json',
        'tokenizer.json',
        'aigrep-model.json',
        'LICENSE',
        'NOTICE',
    ];
    assert.deepEqual(
        files.map((f) => f.name),
        names,
    );
    for (const f of files) {
        const bytes = readFileSync(path.join(dir, f.name));
        assert.equal(f.size, bytes.length, f.name);
        assert.equal(f.sha256, sha256(bytes), f.name);
    }
    assert.equal(
        readSafetensors(readFileSync(path.join(dir, 'model.safetensors')))
            .header.w.dtype,
        'F16',
    );
    assert.deepEqual(
        readFileSync(path.join(dir, 'config.json')),
        sources['config.json'],
    );
    assert.equal(
        readFileSync(path.join(dir, 'LICENSE'), 'utf8'),
        'Apache licence text',
    );
    assert.deepEqual(
        JSON.parse(readFileSync(path.join(dir, 'aigrep-model.json'), 'utf8')),
        {
            id: 'english',
            dims: 384,
            max_tokens: 512,
            pooling: 'cls',
            query_prefix: 'q: ',
            passage_prefix: '',
        },
    );
    const notice = readFileSync(path.join(dir, 'NOTICE'), 'utf8');
    assert.match(notice, /Example\/tiny-embed/);
    assert.match(notice, /0123abcd/);
    assert.match(notice, /Apache-2\.0/);
    assert.match(notice, /f16/);
});

test('buildAsset refuses a source file whose sha256 differs from the pinned one', () => {
    const sources = tinySources();
    const model = tinyModel(sources);
    sources['tokenizer.json'] = Buffer.from('{"tampered":true}');
    assert.throws(
        () =>
            buildAsset(model, sources, { license: 'x', baseUrl: 'https://h/' }),
        /tokenizer\.json.*sha256/,
    );
});
