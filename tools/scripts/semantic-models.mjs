// Converts the pinned Semantic models to aigrep's release assets (spec: .scratch/semantic-search,
// ADR 0004 and 0006). For each model in crates/aigrep-core/semantic-models.json it downloads the source files from
// Hugging Face at the pinned revision, checks their sha256 and the licence in the README at that
// revision, converts the weights to f16 safetensors, packs one tar with the tokenizer, LICENSE and
// NOTICE, and prints its size and sha256. Nothing is uploaded: that's a maintainer's step.
//
//   node tools/scripts/semantic-models.mjs --out <dir> [--cache <dir>] [--only <id>] [--write]
//
// --write records the asset and file sizes and sha256 in crates/aigrep-core/semantic-models.json, and pins the
// source sha256 of any source file still pinned as null. Without it the manifest is only read,
// and a source file that doesn't match its pin stops the run.
import {
    mkdirSync,
    readFileSync,
    writeFileSync,
    existsSync,
    renameSync,
} from 'node:fs';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { buildAsset } from './semantic-models/pack.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const manifestPath = path.join(
    here,
    '../../crates/aigrep-core/semantic-models.json',
);
const sha256 = (b) => createHash('sha256').update(b).digest('hex');

const { values: args } = parseArgs({
    options: {
        out: { type: 'string' },
        cache: { type: 'string' },
        only: { type: 'string' },
        write: { type: 'boolean', default: false },
    },
});
if (!args.out) {
    console.error(
        'usage: node tools/scripts/semantic-models.mjs --out <dir> [--cache <dir>] [--only <id>] [--write]',
    );
    process.exit(2);
}
const cache = args.cache ?? path.join(args.out, 'hf-cache');
const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));

async function fetchPinned(repo, revision, name) {
    const file = path.join(cache, repo, revision, name);
    if (existsSync(file)) return readFileSync(file);
    const url = `https://huggingface.co/${repo}/resolve/${revision}/${name}`;
    process.stderr.write(`fetching ${url}\n`);
    const res = await fetch(url);
    if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
    const bytes = Buffer.from(await res.arrayBuffer());
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file + '.part', bytes);
    renameSync(file + '.part', file);
    return bytes;
}

const mb = (n) => `${(n / 1e6).toFixed(1)} MB`;
mkdirSync(args.out, { recursive: true });

for (const model of manifest.models) {
    if (args.only && model.id !== args.only) continue;
    const { repo, revision, license_evidence } = model.source;

    const readme = (await fetchPinned(repo, revision, 'README.md')).toString(
        'utf8',
    );
    if (!readme.includes(license_evidence)) {
        throw new Error(
            `${model.id}: README.md at ${revision} no longer says "${license_evidence}"`,
        );
    }

    const sources = {};
    for (const name of Object.keys(model.source.files)) {
        sources[name] = await fetchPinned(repo, revision, name);
        if (model.source.files[name] === null) {
            if (!args.write)
                throw new Error(
                    `${model.id}: ${name} has no pinned sha256; run with --write`,
                );
            model.source.files[name] = sha256(sources[name]);
        }
    }

    const license = readFileSync(
        path.join(here, 'semantic-models', `LICENSE-${model.id}`),
        'utf8',
    );
    const { tar, asset, files } = buildAsset(model, sources, {
        license,
        baseUrl: manifest.base_url,
    });
    writeFileSync(path.join(args.out, asset.name), tar);

    console.log(
        `${asset.name}  ${asset.size} bytes (${mb(asset.size)})  sha256 ${asset.sha256}`,
    );
    for (const f of files)
        console.log(
            `  ${f.name.padEnd(18)} ${String(f.size).padStart(10)}  ${f.sha256}`,
        );

    if (args.write) {
        model.asset = asset;
        model.files = files;
    } else if (model.asset && model.asset.sha256 !== asset.sha256) {
        console.error(
            `  differs from the manifest (sha256 ${model.asset.sha256}); run with --write to record it`,
        );
        process.exitCode = 1;
    }
}

if (args.write) {
    writeFileSync(manifestPath, JSON.stringify(manifest, null, 2) + '\n');
    console.log(`recorded in ${path.relative(process.cwd(), manifestPath)}`);
}
