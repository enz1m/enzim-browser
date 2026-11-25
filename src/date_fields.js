(() => {
    // The engine draws no calendar or clock for a date or time field. A
    // person's click on one is reported with what the field holds, and the
    // browser shows a picker beside it; what is chosen there is set here.
    // A field in a frame (embedded booking widgets) gets a picker in the middle
    // of the page, its place in the window not being known here; the choice
    // comes back through the top frame, which passes it on to its frames, and
    // only the frame holding that click's token takes it.
    const framed = window.top !== window;
    const kinds = ['date', 'time', 'datetime-local', 'month', 'week'];
    let field = null;
    let token = null;
    const newToken = () => Array.from(crypto.getRandomValues(new Uint8Array(16)), b => b.toString(16).padStart(2, '0')).join('');
    const post = message => window.webkit.messageHandlers.enzimDateField.postMessage(message);
    document.addEventListener('click', event => {
        if (!event.isTrusted || event.button !== 0) return;
        const input = event.composedPath().find(node => node instanceof HTMLInputElement && kinds.includes(node.type));
        if (!input || input.disabled || input.readOnly) return;
        const box = input.getBoundingClientRect();
        field = input;
        const message = {
            kind: 'open',
            type: input.type,
            value: input.value.slice(0, 32),
            min: input.min.slice(0, 32),
            max: input.max.slice(0, 32),
            rect: [box.left, box.top, box.width, box.height],
        };
        if (framed) {
            token = newToken();
            message.frame = true;
            message.token = token;
        }
        post(message);
    }, true);
    // A picker left hanging over a page that moved under it points nowhere.
    addEventListener('scroll', () => { if (field) post({ kind: 'close' }); }, { capture: true, passive: true });
    // Called by the browser, in this world, with what the person chose. The
    // field last clicked takes it, as if typed: the page hears both events.
    const set = value => {
        if (!field || !field.isConnected) return false;
        field.value = value;
        field.dispatchEvent(new Event('input', { bubbles: true }));
        field.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
    };
    // Every frame below this window, however deep (cross-origin ones too: a
    // window's frames and postMessage are open to all).
    const relay = (win, message) => {
        for (let i = 0; i < win.frames.length; i++) {
            try {
                win.frames[i].postMessage(message, '*');
                relay(win.frames[i], message);
            } catch (_) {}
        }
    };
    globalThis.enzimSetDateField = (value, forToken) => {
        if (typeof forToken === 'string') {
            relay(window, { enzimDateField: { token: forToken, value } });
            return true;
        }
        return set(value);
    };
    if (framed) {
        addEventListener('message', event => {
            const chosen = event.data && event.data.enzimDateField;
            if (event.source !== window.top || !chosen || !token || chosen.token !== token) return;
            token = null;
            set(String(chosen.value).slice(0, 32));
        });
    }
})();
