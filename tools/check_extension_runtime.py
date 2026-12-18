#!/usr/bin/env python3
"""Offline WPE/JSC compatibility, not a substitute for a renderer smoke test."""
import ctypes as C
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
P, S, I = C.c_void_p, C.c_char_p, C.c_int
L = C.POINTER(S)


def bind(func, restype, *args):
    func.restype, func.argtypes = restype, args
    return func


def main():
    lib = C.CDLL(str(Path(sys.argv[1]) / 'lib/libWPEWebKit-2.0.so.1'))
    release = bind(C.CDLL('libgobject-2.0.so.0').g_object_unref, None, P)
    free = bind(C.CDLL('libglib-2.0.so.0').g_free, None, P)
    source = (ROOT / 'src/extensions/action.js').read_text()
    # The site-data adapter requires both native functions. Checking symbols is
    # not a destructive clear and does not create a network process.
    assert lib.webkit_website_data_manager_enzui_remove_origin
    assert lib.webkit_website_data_enzui_copy_origins
    manager = bind(lib.webkit_user_content_manager_new, P)()
    assert manager
    create = bind(lib.webkit_user_script_new_for_world, P, S, I, I, S, L, L)
    add = bind(lib.webkit_user_content_manager_add_script, None, P, P)
    remove = bind(lib.webkit_user_content_manager_remove_script, None, P, P)
    unref = bind(lib.webkit_user_script_unref, None, P)
    ctx = bind(lib.jsc_context_new, P)()
    evaluate = bind(lib.jsc_context_evaluate, P, P, S, C.c_ssize_t)
    exception = bind(lib.jsc_context_get_exception, P, P)
    to_string = bind(lib.jsc_value_to_string, P, P)
    programs = []
    if len(sys.argv) > 2:
        # Optional trusted output of the Rust packaging test, not a manifest.
        # Parse but do not execute the generated expressions.
        programs = json.loads(Path(sys.argv[2]).read_text())
        assert len(programs) == 16
        for program in programs:
            value = evaluate(ctx, ('(function(){ return ' + program + '; })').encode(), -1)
            assert value and not exception(ctx), 'A packaged action did not compile'
            release(value)
        print(f'JavaScriptCore parsed {len(programs)} browser-packaged actions.')
    site = 'https://extensions.example.test'
    script_data = {'origin': site, 'href': site + '/', 'operations': [{'op': 'gain', 'percent': 50}]}
    code = '(' + source + ')(' + json.dumps(script_data) + ')'
    for name, op in [('tab-gain', 'gain'), ('night-palette', 'night'), ('page-recipes', 'recipe'),
                     ('banner-choices', 'consent'), ('youtube-tools', 'playback'), ('column-studio', 'panel')]:
        package = next((p for p in programs if '"operations":[{"op":"' + op + '"}]' in p), None)
        assert not programs or package, 'Missing the expected compiled program for ' + op
        matches = (S * 2)((site + '/*').encode(), None)
        world = ('enzim-toolbar-' + name).encode()
        # WEBKIT_USER_CONTENT_INJECT_TOP_FRAME / WEBKIT_USER_SCRIPT_INJECT_AT_DOCUMENT_END.
        script = create((package or code).encode(), 1, 1, world, matches, None)
        assert script
        add(manager, script)
        remove(manager, script)
        unref(script)
    # JavaScriptCore sees a tiny synthetic media object, not a WPE WebView.
    setup = '''
        globalThis.window = globalThis.top = globalThis;
        globalThis.origin = 'https://extensions.example.test';
        globalThis.location = { origin, protocol: "https:", href: origin + "/" };
        const media = {volume: .8};
        const subscriptions = new Set();
        globalThis.document = {
            querySelectorAll: () => [media],
            addEventListener: (name, fn) => { if (name === 'loadedmetadata') subscriptions.add(fn); },
            removeEventListener: (name, fn) => subscriptions.delete(fn)
        };
        globalThis.addEventListener = globalThis.removeEventListener = () => {};
    '''
    expression = setup + 'const result=' + code + '; const adjusted=media.volume;' + '''
        const registered = subscriptions.size;
        globalThis.__enzimTool.dispose();
        JSON.stringify([result.notice, adjusted, media.volume, registered, subscriptions.size]);
    '''
    value = evaluate(ctx, expression.encode(), -1)
    assert value and not exception(ctx), 'JavaScriptCore failed to run the action'
    raw = to_string(value)
    try:
        assert json.loads(C.string_at(raw)) == ['50% · 1 of 1 media elements.', .5, .8, 1, 0]
    finally:
        free(raw)
        release(value)
        release(ctx)
        release(manager)
    print('WPE: exact origin copy/removal entry points present (no cache deletion performed).')
    print('WPE: 6 isolated script add/remove cycles. JavaScriptCore: gain + revoke on a synthetic object passed.')


if __name__ == '__main__':
    main()
