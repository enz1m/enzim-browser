(() => {
    // The engine has no app badge of its own.
    const post = value => window.dispatchEvent(new CustomEvent("enzimBadge", { detail: value }));
    const define = (name, value) => Object.defineProperty(Navigator.prototype, name, {
        value, configurable: true, enumerable: true, writable: true,
    });
    define("setAppBadge", function setAppBadge(count) {
        if (count === undefined) {
            post(-1);
            return Promise.resolve();
        }
        const number = Number(count);
        if (!Number.isFinite(number) || number < 0) {
            return Promise.reject(new TypeError("The badge must be a whole number."));
        }
        post(Math.min(Math.floor(number), 99999));
        return Promise.resolve();
    });
    define("clearAppBadge", function clearAppBadge() {
        post(0);
        return Promise.resolve();
    });
})();
