(() => {
    // Phone, YouTube only: offer YouTube the formats this phone decodes cheaply. A codec with a
    // hardware decoder (WebKit reports it power efficient) is offered as is; without one, VP9 and
    // AV1 are refused and H.264 is held to 30 fps, so YouTube sends the cheapest stream to decode
    // in software. Page world, document start: the hardware answers arrive before the player
    // (loaded later) asks, and until they do the software rule holds. HDR and 10-bit VP9 are
    // refused either way: no decoder here outputs them, and the screen is composited in 8 bits.
    if (!/(^|\.)youtube(-nocookie)?\.com$/.test(location.hostname)) return;
    const probes = {
        vp9: 'video/webm; codecs="vp09.00.51.08"',
        av1: 'video/mp4; codecs="av01.0.12M.08"',
        h264: 'video/mp4; codecs="avc1.640033"',
    };
    const hardware = {};
    const capabilities = navigator.mediaCapabilities;
    if (capabilities && typeof capabilities.decodingInfo === 'function') {
        for (const [family, contentType] of Object.entries(probes)) {
            capabilities.decodingInfo({
                type: 'media-source',
                video: { contentType, width: 1920, height: 1080, bitrate: 8000000, framerate: 60 },
            }).then(info => { hardware[family] = !!(info.supported && info.powerEfficient); }, () => {});
        }
    }
    const familyOf = type =>
        /vp0?9/i.test(type) ? 'vp9' : /av01|av1/i.test(type) ? 'av1' : /avc[13]|h264/i.test(type) ? 'h264' : null;
    const refused = type => {
        type = String(type);
        const family = familyOf(type);
        if (/vp09\.0[123]\.|eotf=(smpte2084|arib-std-b67)/i.test(type)) return true;
        if (!family || hardware[family]) return false;
        if (family !== 'h264') return true;
        const rate = /framerate=(\d+)/.exec(type);
        return !!rate && Number(rate[1]) > 30;
    };
    for (const source of [window.MediaSource, window.ManagedMediaSource]) {
        if (source && typeof source.isTypeSupported === 'function') {
            const supported = source.isTypeSupported.bind(source);
            source.isTypeSupported = type => !refused(type) && supported(type);
        }
    }
    const canPlay = HTMLMediaElement.prototype.canPlayType;
    HTMLMediaElement.prototype.canPlayType = function (type) {
        return refused(type) ? '' : canPlay.call(this, type);
    };
})();
