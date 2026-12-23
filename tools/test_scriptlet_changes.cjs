// The local scriptlet change may skip copies, but must never change what a rule returns.
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const filters = path.join(__dirname, '../resources/filters');
const source = new Map(JSON.parse(fs.readFileSync(path.join(filters, 'scriptlets.json')))
    .map(entry => [entry.name, Buffer.from(entry.content, 'base64').toString()]));
const check = 'if ( jsonp.mayMatch(obj) === false ) { return; }';
const current = source.get('edit-inbound-object.fn');
assert.ok(current.includes(check));

const run = (edit, query, value) => {
    const target = { call: argument => argument };
    const safe = { JSON_parse: JSON.parse, JSON_stringify: JSON.stringify, makeLogPrefix() {}, uboLog() {}, logLevel: 0 };
    new Function('target', 'safeSelf', 'query',
        `const globalThis = { target };${source.get('jsonpath.fn')};${source.get('proxy-apply.fn')};${edit};
        editInboundObjectFn(true, 'target.call', '0', query);`)(target, () => safe, query);
    return target.call(value);
};
const bundled = ['ublock.txt', 'ublock-quick-fixes.txt'].flatMap(name =>
    [...fs.readFileSync(path.join(filters, name), 'utf8').matchAll(/^[^!\n]*edit-inbound-object, [\w.]+, 0, (.+)\)$/gm)]
        .map(match => match[1].replaceAll('\\,', ',')));
assert.ok(bundled.length > 5);
const queries = [
    ...bundled, '.a=1', '.*=1', '[?.a]=1', '[?!.a]+={"b":2}', '[?.a==1][?.b]+={"c":3}', '[?.a==1].b=3', '..a=1', '..[?.a]=1', 'v2:[?.a].b=2',
    '["a","b"]=1', '[?.toString].a=1', '[?.a.b]+={"c":1}', '[?!.a.b]+={"c":1}', '.a{0};$+={"c":1}', '[?.a{0};$.b].b=3', '[?$.a].b=1',
];
const request = agent => ({
    attestationRequest: {}, createCommentParams: 'x', serializedThirdPartyEmbedConfig: '', bidRequestId: 1,
    context: { client: { clientName: 'WEB', userAgent: `Mozilla/5.0 (X11; ${agent})` }, thirdParty: { embeddedPlayerContext: {} }, bidRequestId: 1 },
    playbackContext: { contentPlaybackContext: { referer: 'https://www.youtube.com/' } },
});
const values = {
    ...Object.fromEntries(['', 'channel', 'oaeb', 'eafg', 'yaf4'].map(agent => [`request ${agent}`, () => request(agent)])),
    'request list': () => [request('channel')],
    'other request': () => ({ context: request('channel').context }),
    'plain': () => ({ a: 1, b: { c: 1 } }),
    'nested': () => ({ a: { b: 1 } }),
    'other key': () => ({ b: 1 }),
    'match inside a value': () => ({ c: { a: 1, b: 1 } }),
    'undefined value': () => ({ a: undefined }),
    'empty': () => ({}),
    'list': () => [{ a: 1 }, 2, null],
    'null': () => null,
    'string': () => 'a',
    'function': () => () => 1,
    'no prototype': () => Object.assign(Object.create(null), { a: 1, b: 1 }),
    'other realm': () => vm.runInNewContext('({ a: 1, b: { c: 1 } })'),
    'inherited': () => Object.create({ a: 1 }, { b: { value: 1, enumerable: true } }),
    'hidden': () => Object.defineProperty({ b: 1 }, 'a', { value: 1 }),
    'getter': () => ({ get a() { return 1; }, b: 1 }),
    'throwing getter': () => ({ b: 1, get a() { throw new Error('getter'); } }),
    'own toJSON': () => ({ a: 1, toJSON() { return { a: 2 }; } }),
    'inherited toJSON': () => Object.assign(Object.create({ toJSON() { return { a: 2 }; } }), { a: 1 }),
    'function with toJSON': () => Object.assign(() => 1, { toJSON() { return { a: 2 }; } }),
    'getter toJSON': () => ({ b: 1, get toJSON() { return () => ({ a: 2 }); } }),
    'nested toJSON': () => ({ a: { toJSON() { return { b: 1 }; } }, b: { c: 1 } }),
    'date': () => new Date(0),
    'map': () => new Map([['a', 1]]),
    'error': () => new TypeError('a'),
    'cycle': () => { const value = { a: 1 }; value.b = value; return value; },
    'boxed string': () => new String('a'),
    'bigint': () => 1n,
    'own __proto__': () => JSON.parse('{"__proto__":{"a":1}}'),
    'lying proxy': () => new Proxy({ a: 1, b: 1 }, { has() { return false; } }),
    'proxy': () => new Proxy({ a: 1 }, { has() { throw new Error('has'); } }),
};
Date.now = () => 0;
let changed = 0, untouched = 0;
for (const query of queries) {
    for (const [name, make] of Object.entries(values)) {
        const before = make(), now = make();
        const want = run(current.replace(check, ''), query, before), got = run(current, query, now);
        const label = `${query} on ${name}`;
        assert.strictEqual(got === now, want === before, label);
        if (got === now) { ++untouched; continue; }
        assert.deepStrictEqual(got, want, label);
        ++changed;
    }
}
assert.ok(changed > 50 && untouched > 50);

// A rule may trap a function which the check itself could be tempted to use.
const { keys } = Object;
let calls = 0;
Object.keys = value => { ++calls; return keys(value); };
try {
    new Function('safeSelf', `${source.get('jsonpath.fn')};${source.get('proxy-apply.fn')};${current};
        editInboundObjectFn(true, 'Object.keys', '0', '[?.a]+={"b":2}');`)(() => ({
        JSON_parse: JSON.parse, JSON_stringify: JSON.stringify, makeLogPrefix() {}, uboLog() {}, logLevel: 0,
    }));
    assert.deepStrictEqual([Object.keys({ a: 1 }), Object.keys({ c: 1 })], [['a', 'b'], ['c']]);
    assert.ok(calls < 10, `${calls} nested calls`);
} finally {
    Object.keys = keys;
}
console.log(`Same result for ${changed + untouched} values, ${changed} of them edited`);
