(() => {
    // Phone, YouTube only: no hardware decoder reaches WebKit here, and VP9 / AV1 in software cost
    // a phone more than a core. Saying they are not supported (and nothing above 30 fps) makes
    // YouTube send H.264, the cheapest to decode (the "h264ify" approach). Page world, document
    // start: the player asks before it chooses.
    if (!/(^|\.)youtube(-nocookie)?\.com$/.test(location.hostname)) return;
    const refused = type => {
        type = String(type);
        if (/vp0?9|av01|av1/i.test(type)) return true;
        const rate = /framerate=(\d+)/.exec(type);
        return !!rate && Number(rate[1]) > 30;
    };
    const source = window.MediaSource;
    if (source && typeof source.isTypeSupported === 'function') {
        const supported = source.isTypeSupported.bind(source);
        source.isTypeSupported = type => !refused(type) && supported(type);
    }
    const canPlay = HTMLMediaElement.prototype.canPlayType;
    HTMLMediaElement.prototype.canPlayType = function (type) {
        return refused(type) ? '' : canPlay.call(this, type);
    };
})();
