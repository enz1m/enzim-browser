(() => {
    // Pull to refresh (phone): a finger that pulls the page down while it is at its top, far
    // enough, and lets go, reloads it, as phone browsers do. Only the top frame, only a page
    // (and every scrolled box under the finger) at its top; listeners are passive, so the page
    // scrolls and reads its touches as ever. The browser hears "arm" / "disarm" (it shows that
    // letting go will reload) and "refresh".
    if (window.top !== window) return;
    const PULL = 110;
    let start = null;
    let armed = false;
    const post = kind => window.webkit.messageHandlers.enzimPullRefresh.postMessage({ kind });
    const atTop = target => {
        if ((document.scrollingElement || document.documentElement).scrollTop > 0 || scrollY > 0) return false;
        for (let node = target; node && node !== document; node = node.parentNode) {
            if (node instanceof Element && node.scrollTop > 0) return false;
        }
        return true;
    };
    const end = () => {
        if (armed) post('disarm');
        armed = false;
        start = null;
    };
    addEventListener('touchstart', event => {
        start = event.touches.length === 1 && atTop(event.target) ? event.touches[0].clientY : null;
        armed = false;
    }, { capture: true, passive: true });
    addEventListener('touchmove', event => {
        if (start === null) return;
        if (event.touches.length !== 1 || scrollY > 0) { end(); return; }
        const pulled = event.touches[0].clientY - start;
        if (!armed && pulled > PULL) { armed = true; post('arm'); }
        else if (armed && pulled < PULL) { armed = false; post('disarm'); }
    }, { capture: true, passive: true });
    addEventListener('touchend', () => {
        if (armed) { armed = false; start = null; post('refresh'); } else end();
    }, { capture: true, passive: true });
    addEventListener('touchcancel', end, { capture: true, passive: true });
})();
