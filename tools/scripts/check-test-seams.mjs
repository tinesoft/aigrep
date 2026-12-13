// Fails when a source file under crates/*/src holds a #[cfg(test)] module. Tests drive aigrep
// through its three seams (CONTRIBUTING.md, Testing), from crates/*/tests.
//
// LEGACY lists the files that predate this check. The list only shrinks: moving a file's tests to
// a seam makes the check fail until the file is taken off the list (ticket 25).
import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';

const LEGACY = new Set([
    'crates/aigrep-core/src/actions.rs',
    'crates/aigrep-core/src/adapters/common.rs',
    'crates/aigrep-core/src/adapters/formats/vscode.rs',
    'crates/aigrep-core/src/config.rs',
    'crates/aigrep-core/src/export.rs',
    'crates/aigrep-core/src/hook.rs',
    'crates/aigrep-core/src/index.rs',
    'crates/aigrep-core/src/live.rs',
    'crates/aigrep-core/src/redact.rs',
    'crates/aigrep-core/src/sources.rs',
    'crates/aigrep/src/app/hit_actions.rs',
    'crates/aigrep/src/app/mod.rs',
    'crates/aigrep/src/app/split.rs',
    'crates/aigrep/src/app/timeline.rs',
    'crates/aigrep/src/effects.rs',
    'crates/aigrep/src/theme.rs',
    'crates/aigrep/src/ui/hit.rs',
    'crates/aigrep/src/ui/reader.rs',
    'crates/aigrep/src/ui/results.rs',
    'crates/aigrep/src/ui/text.rs',
]);

function rustFiles(dir) {
    return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
        const p = path.posix.join(dir, e.name);
        if (e.isDirectory()) return rustFiles(p);
        return e.name.endsWith('.rs') ? [p] : [];
    });
}

const sources = readdirSync('crates', { withFileTypes: true })
    .filter((e) => e.isDirectory())
    .flatMap((e) => {
        const src = path.posix.join('crates', e.name, 'src');
        try {
            return rustFiles(src);
        } catch {
            return [];
        }
    });

const withTests = new Set(
    sources.filter((f) => /#\[cfg\(test\)\]/.test(readFileSync(f, 'utf8'))),
);
const added = [...withTests].filter((f) => !LEGACY.has(f));
const moved = [...LEGACY].filter((f) => !withTests.has(f));

if (added.length) {
    console.error(
        'Tests go through a seam under crates/*/tests (CONTRIBUTING.md, Testing), not a ' +
            `#[cfg(test)] module in:\n${added.join('\n')}`,
    );
}
if (moved.length) {
    console.error(
        'These files no longer hold #[cfg(test)]: take them off LEGACY in ' +
            `tools/scripts/check-test-seams.mjs:\n${moved.join('\n')}`,
    );
}
if (added.length || moved.length) process.exit(1);
