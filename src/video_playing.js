(() => {
    // A video that plays wants every frame, sound or not (a muted autoplay, a feed's clip): while
    // one in this frame plays, the browser hears so once a second and keeps the page at full
    // frame rate, as it does for audio. Media events don't bubble, so they are caught on the way
    // down; nothing of the page's is touched.
    let timer = null;
    const playing = () => Array.from(document.getElementsByTagName('video')).some(video =>
        !video.paused && !video.ended && video.readyState > 2 && video.videoWidth > 0);
    const beat = () => {
        if (playing()) {
            window.webkit.messageHandlers.enzimVideoPlaying.postMessage(true);
        } else {
            clearInterval(timer);
            timer = null;
        }
    };
    const check = event => {
        if (timer === null && event.target instanceof HTMLVideoElement) {
            beat();
            if (playing()) timer = setInterval(beat, 1000);
        }
    };
    for (const kind of ['playing', 'play', 'loadeddata', 'seeked']) {
        addEventListener(kind, check, { capture: true, passive: true });
    }
})();
