'use strict';
// Exercise the exact bundled script with synthetic, deliberately minimal DOMs.
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const vm = require('node:vm');
const assert = require('node:assert/strict');

const source = readFileSync(join(__dirname, '../src/extensions/mute.js'), 'utf8');
const program = new vm.Script(source, { filename: 'mute.js' });

function page({ child = false, opaque = false } = {}) {
    class HTMLMediaElement { muted = false; }
    const media = Array.from({ length: 270 }, () => new HTMLMediaElement());
    const notMedia = {
        get value() { throw new Error('an input was read'); },
        set muted(_) { throw new Error('a non-media element was modified'); },
    };
    const window = {};
    window.top = child ? {} : window;
    let queries = 0;
    const context = {
        window, HTMLMediaElement,
        origin: opaque ? 'null' : 'https://site.test',
        document: {
            querySelectorAll(selector) {
                queries++;
                assert.equal(selector, 'video[autoplay], audio[autoplay]');
                return [notMedia, ...media];
            },
        },
    };
    program.runInNewContext(context, { timeout: 1000 });
    return { queries, muted: media.filter(m => m.muted).length };
}

assert.deepEqual(page(), { queries: 1, muted: 255 });
assert.deepEqual(page({ child: true }), { queries: 0, muted: 0 });
assert.deepEqual(page({ opaque: true }), { queries: 0, muted: 0 });
console.log('Extension action: scoped media, 256-element cap, child and opaque document skips passed.');
