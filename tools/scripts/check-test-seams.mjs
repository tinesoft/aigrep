// Fails when a source file under crates/*/src holds a #[cfg(test)] module. Tests drive aigrep
// through its four seams (CONTRIBUTING.md, Testing), from crates/*/tests.
//
// LEGACY maps the files that predate this check to how many #[test]s each still holds. It only
// shrinks: a new test in a LEGACY file fails the check, and so does moving a test to a seam until
// its count here is lowered (ticket 25). A file whose count reaches 0 comes off the list.
import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const LEGACY = new Map([
    ['crates/aigrep-core/src/actions.rs', 6],
    ['crates/aigrep-core/src/adapters/common.rs', 1],
    ['crates/aigrep-core/src/adapters/formats/vscode.rs', 1],
    ['crates/aigrep-core/src/config.rs', 4],
    ['crates/aigrep-core/src/export.rs', 3],
    ['crates/aigrep-core/src/hook.rs', 6],
    ['crates/aigrep-core/src/index.rs', 1],
    ['crates/aigrep-core/src/live.rs', 1],
    ['crates/aigrep-core/src/redact.rs', 2],
    ['crates/aigrep-core/src/sources.rs', 1],
    ['crates/aigrep/src/app/hit_actions.rs', 2],
    ['crates/aigrep/src/app/mod.rs', 2],
    ['crates/aigrep/src/app/split.rs', 3],
    ['crates/aigrep/src/app/timeline.rs', 2],
    ['crates/aigrep/src/effects.rs', 2],
    ['crates/aigrep/src/theme.rs', 3],
    ['crates/aigrep/src/ui/hit.rs', 1],
    ['crates/aigrep/src/ui/reader.rs', 2],
    ['crates/aigrep/src/ui/text.rs', 3],
]);

/** Problems found, given each source file's text and the LEGACY counts. Empty when the tree passes. */
export function check(sources, legacy = LEGACY) {
    const problems = [];
    for (const [file, text] of sources) {
        const tests = (text.match(/#\[test\]/g) ?? []).length;
        const allowed = legacy.get(file);
        if (allowed === undefined) {
            if (/#\[cfg\(test\)\]/.test(text)) {
                problems.push(
                    `${file}: tests go through a seam under crates/*/tests (CONTRIBUTING.md, ` +
                        'Testing), not a #[cfg(test)] module',
                );
            }
        } else if (tests > allowed) {
            problems.push(
                `${file}: holds ${tests} #[test]s, LEGACY allows ${allowed}. New tests go through a ` +
                    'seam under crates/*/tests (CONTRIBUTING.md, Testing)',
            );
        } else if (tests < allowed) {
            problems.push(
                tests === 0
                    ? `${file}: holds no #[test] any more: take it off LEGACY in ` +
                          'tools/scripts/check-test-seams.mjs'
                    : `${file}: holds ${tests} #[test]s: lower its LEGACY count from ${allowed} ` +
                          `to ${tests} in tools/scripts/check-test-seams.mjs`,
            );
        }
    }
    const seen = new Set(sources.keys());
    for (const file of legacy.keys()) {
        if (!seen.has(file))
            problems.push(
                `${file}: gone: take it off LEGACY in tools/scripts/check-test-seams.mjs`,
            );
    }
    return problems;
}

function rustFiles(dir) {
    return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
        const p = path.posix.join(dir, e.name);
        if (e.isDirectory()) return rustFiles(p);
        return e.name.endsWith('.rs') ? [p] : [];
    });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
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
    const problems = check(
        new Map(sources.map((f) => [f, readFileSync(f, 'utf8')])),
    );
    if (problems.length) {
        console.error(problems.join('\n'));
        process.exit(1);
    }
}
