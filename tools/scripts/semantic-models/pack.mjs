// Pure helpers behind tools/scripts/semantic-models.mjs: f32 → f16 safetensors, a ustar writer,
// and the manifest records. No network, no file system.
import { createHash } from 'node:crypto';

const sha256 = (b) => createHash('sha256').update(b).digest('hex');

// Returns a copy of a safetensors file with every F32 tensor stored as F16 (round to nearest
// even), the other tensors and __metadata__ unchanged, and tensors in their original order.
export function toF16Safetensors(input) {
    const n = Number(input.readBigUInt64LE(0));
    const header = JSON.parse(input.subarray(8, 8 + n).toString('utf8'));
    const data = input.subarray(8 + n);
    const names = Object.keys(header)
        .filter((k) => k !== '__metadata__')
        .sort((a, b) => header[a].data_offsets[0] - header[b].data_offsets[0]);
    const out = {};
    if (header.__metadata__) out.__metadata__ = header.__metadata__;
    const parts = [];
    let offset = 0;
    for (const name of names) {
        const {
            dtype,
            shape,
            data_offsets: [start, end],
        } = header[name];
        let bytes = data.subarray(start, end);
        let outType = dtype;
        if (dtype === 'F32') {
            const src = new Float32Array(
                bytes.buffer.slice(
                    bytes.byteOffset,
                    bytes.byteOffset + bytes.length,
                ),
            );
            bytes = Buffer.from(Float16Array.from(src).buffer);
            outType = 'F16';
        }
        out[name] = {
            dtype: outType,
            shape,
            data_offsets: [offset, offset + bytes.length],
        };
        offset += bytes.length;
        parts.push(bytes);
    }
    let json = JSON.stringify(out);
    json += ' '.repeat((8 - (json.length % 8)) % 8); // keep the data 8-byte aligned
    const len = Buffer.alloc(8);
    len.writeBigUInt64LE(BigInt(Buffer.byteLength(json)));
    return Buffer.concat([len, Buffer.from(json, 'utf8'), ...parts]);
}

// Returns an uncompressed ustar archive of flat files, in the given order. Mode 0644, uid/gid 0,
// mtime 0, so the same files always give the same bytes (and the same sha256).
export function packTar(entries) {
    const blocks = [];
    for (const { name, data } of entries) {
        if (Buffer.byteLength(name) > 100 || name.includes('/'))
            throw new Error(`bad tar entry name: ${name}`);
        const h = Buffer.alloc(512);
        h.write(name, 0, 'utf8');
        h.write('0000644\0', 100);
        h.write('0000000\0', 108);
        h.write('0000000\0', 116);
        h.write(data.length.toString(8).padStart(11, '0') + '\0', 124);
        h.write('00000000000\0', 136);
        h.write('        ', 148); // checksum field counts as spaces while summing
        h.write('0', 156);
        h.write('ustar\0', 257);
        h.write('00', 263);
        let sum = 0;
        for (const b of h) sum += b;
        h.write(sum.toString(8).padStart(6, '0') + '\0 ', 148);
        blocks.push(h, data, Buffer.alloc((512 - (data.length % 512)) % 512));
    }
    blocks.push(Buffer.alloc(1024));
    return Buffer.concat(blocks);
}

// The release asset name of a model in generation v1 (the semantic-models-v1 tag).
export const assetName = (id) => `aigrep-semantic-${id}-v1.tar`;

// Builds one model's release asset from its pinned source files ({ name: Buffer }, as downloaded
// from Hugging Face). Returns the tar and the manifest records: asset { name, url, size, sha256 }
// and files [{ name, size, sha256 }] inside the tar, in tar order.
export function buildAsset(model, sources, { license, baseUrl }) {
    for (const [name, pinned] of Object.entries(model.source.files)) {
        if (!sources[name])
            throw new Error(`${model.id}: missing source file ${name}`);
        const actual = sha256(sources[name]);
        if (actual !== pinned) {
            throw new Error(
                `${model.id}: ${name} has sha256 ${actual}, pinned ${pinned}`,
            );
        }
    }
    const { id, dims, max_tokens, pooling, query_prefix, passage_prefix } =
        model;
    const descriptor = {
        id,
        dims,
        max_tokens,
        pooling,
        query_prefix,
        passage_prefix,
    };
    const entries = [
        {
            name: 'model.safetensors',
            data: toF16Safetensors(sources['model.safetensors']),
        },
        { name: 'config.json', data: sources['config.json'] },
        { name: 'tokenizer.json', data: sources['tokenizer.json'] },
        {
            name: 'aigrep-model.json',
            data: Buffer.from(JSON.stringify(descriptor, null, 2) + '\n'),
        },
        { name: 'LICENSE', data: Buffer.from(license) },
        { name: 'NOTICE', data: Buffer.from(notice(model)) },
    ];
    const tar = packTar(entries);
    const name = assetName(id);
    return {
        tar,
        asset: {
            name,
            url: baseUrl + name,
            size: tar.length,
            sha256: sha256(tar),
        },
        files: entries.map((e) => ({
            name: e.name,
            size: e.data.length,
            sha256: sha256(e.data),
        })),
    };
}

function notice({ id, source: { repo, revision, license } }) {
    return `aigrep Semantic model "${id}"

This archive packs ${repo} at Hugging Face revision ${revision}:
https://huggingface.co/${repo}/tree/${revision}

It is licensed under ${license}; the full licence text is in LICENSE.

Changes made by aigrep (tools/scripts/semantic-models.mjs): model.safetensors was converted from
f32 to f16 (round to nearest even). config.json and tokenizer.json are unchanged.
aigrep-model.json is new: it tells aigrep how to use the model (pooling, prefixes, dimensions).
`;
}
