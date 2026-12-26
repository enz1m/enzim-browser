(() => {
    // Finds what a site calls itself and its picture, for the question that
    // installs it as an app.
    const SIDE = 256;
    const later = ms => new Promise((_, fail) => setTimeout(() => fail(new Error("timeout")), ms));
    const read = (url, kind) => Promise.race([
        fetch(url, { credentials: "same-origin" }).then(answer => {
            if (!answer.ok) throw new Error("refused");
            return answer[kind]();
        }),
        later(4000),
    ]);
    const largest = sizes => Math.max(0, ...String(sizes || "").toLowerCase().split(/\s+/)
        .map(size => size === "any" ? 1024 : parseInt(size, 10) || 0));
    const fit = size => size >= SIDE ? 10000 - size : size;

    const loaded = async (address, shared) => {
        const image = new Image();
        if (shared) image.crossOrigin = "anonymous";
        image.src = address;
        await Promise.race([image.decode(), later(4000)]);
        return image;
    };
    // A page's own rules can forbid any one of these ways.
    const picture = async url => {
        let blob;
        try {
            blob = await read(url, "blob");
        } catch {
            return loaded(url, true);
        }
        if (blob.size > 4 * 1024 * 1024) throw new Error("too large");
        try {
            return await createImageBitmap(blob);
        } catch {}
        const address = URL.createObjectURL(blob);
        try {
            return await loaded(address, false);
        } catch {
            return loaded(url, true);
        } finally {
            URL.revokeObjectURL(address);
        }
    };
    const surface = () => {
        const canvas = document.createElement("canvas");
        canvas.width = canvas.height = SIDE;
        return [canvas, canvas.getContext("2d")];
    };
    const tile = (context, color) => {
        context.fillStyle = color;
        context.beginPath();
        context.roundRect(16, 16, SIDE - 32, SIDE - 32, 52);
        context.fill();
    };
    const draw = (image, vector) => {
        const [canvas, context] = surface();
        const width = image.naturalWidth || image.width || SIDE;
        const height = image.naturalHeight || image.height || SIDE;
        const small = !vector && Math.max(width, height) < 96;
        if (small) tile(context, "#ffffff");
        const room = small ? 128 : SIDE;
        const scale = room / Math.max(width, height);
        context.imageSmoothingQuality = "high";
        context.drawImage(image, (SIDE - width * scale) / 2, (SIDE - height * scale) / 2,
            width * scale, height * scale);
        return canvas.toDataURL("image/png");
    };
    const letter = name => {
        const [canvas, context] = surface();
        let hue = 0;
        for (const char of location.hostname) hue = (hue * 31 + char.codePointAt(0)) % 360;
        tile(context, `hsl(${hue} 55% 42%)`);
        context.fillStyle = "#ffffff";
        context.font = "600 132px sans-serif";
        context.textAlign = "center";
        context.textBaseline = "middle";
        context.fillText([...name][0]?.toUpperCase() || "?", SIDE / 2, SIDE / 2 + 8);
        return canvas.toDataURL("image/png");
    };

    (async () => {
        const icons = [];
        let name = "", start = location.href;
        const link = document.querySelector('link[rel~="manifest"][href]');
        if (link) {
            try {
                const manifest = await read(link.href, "json");
                name = manifest.short_name || manifest.name || "";
                if (manifest.start_url) {
                    const url = new URL(manifest.start_url, link.href);
                    if (url.origin === location.origin) start = url.href;
                }
                for (const icon of Array.isArray(manifest.icons) ? manifest.icons : []) {
                    const purpose = String(icon.purpose || "any");
                    if (!icon.src || !/any|maskable/.test(purpose)) continue;
                    icons.push({
                        url: new URL(icon.src, link.href).href,
                        rank: fit(largest(icon.sizes)) + (purpose.includes("any") ? 20000 : 0),
                    });
                }
            } catch {}
        }
        for (const icon of document.querySelectorAll('link[rel~="apple-touch-icon"][href], link[rel~="icon"][href]')) {
            const touch = icon.relList.contains("apple-touch-icon");
            icons.push({ url: icon.href, rank: fit(largest(icon.sizes) || (touch ? 180 : 16)) });
        }
        icons.push({ url: new URL("/favicon.ico", location.href).href, rank: -1 });
        const meta = key => document.querySelector(`meta[name="${key}"], meta[property="${key}"]`)?.content;
        name = String(name || meta("application-name") || meta("apple-mobile-web-app-title")
            || meta("og:site_name") || document.title || location.hostname).trim();
        icons.sort((a, b) => b.rank - a.rank);
        let icon = "", drawn = false;
        for (const { url } of icons.slice(0, 6)) {
            try {
                icon = draw(await picture(url), /\.svg($|\?)|^data:image\/svg/i.test(url));
                break;
            } catch {}
        }
        if (!icon) {
            try {
                icon = letter(name);
                drawn = true;
            } catch {}
        }
        // One message holds 64 KiB at most.
        const PART = 48 * 1024;
        const post = value => window.webkit.messageHandlers.enzimWebApp.postMessage(JSON.stringify(value));
        for (let at = 0; at < icon.length; at += PART) post({ icon: icon.slice(at, at + PART) });
        post({ page: location.href, name: name.slice(0, 200), start: start.slice(0, 4096), drawn });
    })();
    return true;
})();
