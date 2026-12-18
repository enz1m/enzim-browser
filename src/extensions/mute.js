// Fixed browser code. No extension text, bridge, polling, form access or listeners.
(() => {
    if (window !== window.top || globalThis.origin === 'null') return;
    const elements = document.querySelectorAll('video[autoplay], audio[autoplay]');
    for (let i = 0; i < Math.min(elements.length, 256); i++) {
        const media = elements[i];
        if (media instanceof HTMLMediaElement) media.muted = true;
    }
})();
