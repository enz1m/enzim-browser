(() => {
    // Only relay trusted clicks from the isolated browser world.
    document.addEventListener('click', event => {
        if (!event.isTrusted || event.button !== 0) return;
        const link = event.composedPath().find(node => node instanceof HTMLAnchorElement && node.href);
        if (!link || link.href.length > 2048 || !/^(mailto|tel|sms|enzim-extension):/i.test(link.href)) return;
        if (link.protocol === "enzim-extension:" && window !== top) return;
        event.preventDefault();
        window.webkit.messageHandlers.enzimExternalLink.postMessage(link.href);
    }, true);
})();
