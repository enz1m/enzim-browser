// Trusted browser code, evaluated only in the action owner's isolated world.
// Input is serialized data. No bridge, network, dynamic code or form reads.
function enzimAction(request, mediaTool) {
    "use strict";
    const { origin, href, operations } = request;
    if (window !== window.top || globalThis.origin !== origin || location.origin !== origin ||
        location.protocol !== "https:" || location.username || location.password ||
        (href !== null && location.href !== href)) return { notice: "This document changed. Reopen the extension." };

    const state = globalThis.__enzimTool ||= makeState();
    function makeState() {
        const cleanups = new Map();
        const api = {
            remove(key) {
                const f = cleanups.get(key);
                cleanups.delete(key);
                if (f) { try { f(); } catch { /* detached document */ } }
            },
            set(key, cleanup) { api.remove(key); cleanups.set(key, cleanup); },
            has(key) { return cleanups.has(key); },
            dispose() {
                for (const key of Array.from(cleanups.keys()).reverse()) api.remove(key);
                removeEventListener("pagehide", api.dispose);
                delete globalThis.__enzimTool;
            }
        };
        addEventListener("pagehide", api.dispose, { once: true });
        return api;
    }
    // @for night recipe playback panel
    function style(key, css) {
        state.remove(key);
        if (!css) return;
        // A constructed sheet cannot load external resources. Use a fixed
        // text-only style as a fallback on older web engines.
        if (typeof CSSStyleSheet !== "undefined" && CSSStyleSheet.prototype.replaceSync &&
            Array.isArray(document.adoptedStyleSheets)) {
            const sheet = new CSSStyleSheet();
            sheet.replaceSync(css);
            document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
            state.set(key, () => { document.adoptedStyleSheets = document.adoptedStyleSheets.filter(s => s !== sheet); });
        } else {
            const sheet = document.createElement("style");
            sheet.textContent = css;
            (document.head || document.documentElement).appendChild(sheet);
            state.set(key, () => sheet.remove());
        }
    }
    function toggleStyle(key, css) {
        if (state.has(key)) { state.remove(key); return "Off"; }
        style(key, css);
        return "On";
    }
    // @for night
    // Derive tones from painted content instead of globally filtering images.
    // Bound initial and incremental work and restore only the properties we own.
    function dynamicNight() {
        const owned = new Map(), queue = new Set();
        const selector = "body,main,article,section,nav,header,footer,aside,dialog,div,ul,li,blockquote,table,tr,th,td,h1,h2,h3,h4,p,span,a,pre,code";
        function parse(s) {
            const match = /^rgba?\(\s*(\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)$/.exec(s);
            return match && (match[4] === undefined || +match[4] > .7) ? match.slice(1,4).map(Number) : null;
        }
        const light = ([r,g,b]) => r*.2126 + g*.7152 + b*.0722;
        function set(el,key,value) {
            if (!owned.has(el)) owned.set(el,[]);
            const style = el.style;
            const old = style.getPropertyValue(key), priority = style.getPropertyPriority(key);
            style.setProperty(key,value,"important");
            const applied = style.getPropertyValue(key);
            owned.get(el).push(() => {
                if (style.getPropertyValue(key) !== applied || style.getPropertyPriority(key) !== "important") return;
                if (old) style.setProperty(key,old,priority);
                else style.removeProperty(key);
            });
        }
        // Keep computed-style reads together. Interleaving each read with
        // inline writes can invalidate the next read hundreds of times.
        function sample(el) {
            if (!el.isConnected || owned.has(el) ||
                el.closest("form,[role=img],svg,canvas,video,[contenteditable],[hidden]")) return;
            const computed=getComputedStyle(el);
            if (computed.backgroundImage && computed.backgroundImage !== "none") return;
            return [el,parse(computed.backgroundColor),parse(computed.color)];
        }
        function paint([el,bg,color]) {
            if (owned.size >= 1800) return;
            if (bg && light(bg)>80) {
                const shade = bg.map(v=>Math.round(17 + (255-light(bg))*.14 + (v-light(bg))*.15)).map(v=>Math.max(9,Math.min(72,v)));
                set(el,"background-color","rgb("+shade.join(",")+")");
            }
            if (color && light(color)<162) {
                const ink=color.map(v=>Math.round(210+(v-light(color))*.42)).map(v=>Math.max(130,Math.min(255,v)));
                set(el,"color",el.matches("a[href]") ? "#90caff" : "rgb("+ink.join(",")+")");
            }
        }
        let timer = null;
        function drain() {
            timer = null;
            const batch=[];
            let quota=96;
            for (const el of queue) {
                queue.delete(el);
                const row=sample(el);
                if (row) batch.push(row);
                if (--quota===0) break;
            }
            for (const row of batch) paint(row);
            if (owned.size >= 1800) queue.clear();
            if (queue.size) timer=setTimeout(drain,32);
        }
        function collect(root) {
            if (!(root instanceof HTMLElement) || queue.size>=1800 || owned.size>=1800) return;
            if (root.matches(selector)) queue.add(root);
            const walker=document.createTreeWalker(root,NodeFilter.SHOW_ELEMENT);
            let budget=2600;
            while (queue.size<1800 && --budget>0 && walker.nextNode()) {
                const node=walker.currentNode;
                if (node instanceof HTMLElement && node.matches(selector)) queue.add(node);
            }
            if (timer===null && queue.size) timer=setTimeout(drain,16);
        }
        const observer = new MutationObserver(records=>{
            let budget=16;
            for (const record of records) {
                for (const node of record.addedNodes) {
                    if (--budget<0) return;
                    collect(node);
                }
            }
        });
        collect(document.body);
        observer.observe(document.documentElement,{childList:true,subtree:true});
        state.set("dynamic",()=>{
            observer.disconnect(); clearTimeout(timer);
            for (const entries of owned.values()) for (const restore of entries) restore();
            queue.clear(); owned.clear();
        });
    }
    function night(mode, tone, hours, size) {
        if (size !== undefined && (!["ink","warm","paper"].includes(mode) ||
            !Number.isInteger(size) || size < 80 || size > 140 || size % 5))
            return "Invalid reading size.";
        if (mode === "schedule" && (!Array.isArray(hours) || hours.length !== 2 ||
            !hours.every(n => Number.isInteger(n) && n >= 0 && n < 24) || hours[0] === hours[1]))
            return "Invalid schedule.";
        state.remove("autoTheme");
        state.remove("dynamic");
        state.remove("schedule");
        state.remove("night");

        if (mode === "auto") {
            // A site may change its own theme without a navigation. Restrict
            // observation to root theme signals, never our inline color edits.
            let queued;
            const update = () => {
                clearTimeout(queued);
                queued = setTimeout(() => night("auto"), 120);
            };
            const observer = new MutationObserver(update);
            for (const root of [document.documentElement,document.body]) if (root)
                observer.observe(root, {attributes:true,attributeFilter:["class","data-theme","data-color-mode","data-color-scheme","dark"]});
            const preference = window.matchMedia?.("(prefers-color-scheme: dark)");
            preference?.addEventListener?.("change",update);
            state.set("autoTheme", () => {
                observer.disconnect(); clearTimeout(queued);
                preference?.removeEventListener?.("change",update);
            });
            // Observe the restored page, not the previous extension treatment.
            for (const root of [document.body, document.documentElement]) {
                if (!root) continue;
                const c = getComputedStyle(root);
                const match = /^rgba?\(\s*(\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)$/.exec(c.backgroundColor);
                if (!match || (match[4] !== undefined && +match[4] < .8)) continue;
                if (+match[1]*.2126 + +match[2]*.7152 + +match[3]*.0722 < 85)
                    return "Already dark. Original colors kept.";
                break;
            }
            mode = "dynamic";
        }
        const colors = {
            ink: ["#14171c", "#1f242c", "#dce3eb", "#91c5ff", "#cfadff"],
            warm: ["#211b18", "#302822", "#f0dfc7", "#ffbd83", "#edacbd"],
            paper: ["#f3eddd", "#fff9ec", "#262318", "#234b7a", "#673970"],
            gray: ["#191919", "#262626", "#ebebeb", "#f7f7f7", "#d0d0d0"],
            contrast: ["#000", "#0b0b0b", "#fff", "#64e8ff", "#ffc9fa"],
        };
        const [bg, surface, fg, link, visited] = colors[mode] || colors.ink;
        let css = [
            "html, body { background: " + bg + " !important; color: " + fg + " !important; color-scheme: dark !important; }",
            ":where(main, article, section, nav, header, footer, aside, details, dialog, table, ul, ol, li, figure, blockquote) { background-color: " + bg + " !important; color: " + fg + " !important; }",
            ":where(div, span, p, small, strong, em, b, label, th, td, h1, h2, h3, h4, h5, h6):not([role=img]) { background-color: transparent !important; color: inherit !important; border-color: #69717a !important; }",
            ":where(pre, code, button, select, textarea, input) { color: " + fg + " !important; background-color: " + surface + " !important; border-color: #767e87 !important; }",
            "a[href] { color: " + link + " !important; } a[href]:visited { color: " + visited + " !important; }",
            "::selection { color: #fff !important; background-color: #385b94 !important; }",
        ].join("\n");
        if (mode === "paper") css = css.replace("color-scheme: dark", "color-scheme: light");
        if (size !== undefined) css += "\nhtml { font-size:" + size + "% !important; }";
        if (mode === "gray") css += "\nhtml { filter: grayscale(1) !important; } a[href] { text-decoration: underline !important; }";
        if (mode === "system") css = "@media (prefers-color-scheme: dark) {" + css + "}";
        if (mode === "dim") css = "html { filter: brightness(.76) contrast(.96) sepia(.12) !important; }";
        if (mode === "invert") css = "html { background:#fff !important; filter: invert(.92) hue-rotate(180deg) !important; } :is(img,video,canvas,svg,picture>img) { filter: hue-rotate(180deg) invert(1) !important; }";
        if (mode === "custom" && tone?.length === 4 && tone.every(Number.isInteger)) {
            const [brightness, contrast, sepia, font] = tone;
            css += "\nhtml { filter: brightness(" + brightness + "%) contrast(" + contrast + "%) sepia(" + sepia + "%) !important; font-size:" + font + "% !important; }";
            css += "\n:where(article,main) :where(p,li,blockquote) { line-height:1.75 !important; letter-spacing:.015em !important; }";
        }
        if (mode === "dynamic") {
            css = "html {background:#15171c!important;color:#e3e7ed!important;color-scheme:dark!important} body{background-color:#15171c!important} a[href]{color:#90caff!important}";
            dynamicNight();
        }
        if (mode === "evening" || mode === "late" || mode === "schedule") {
            const [start, end] = mode === "schedule" ? hours : [mode === "evening" ? 18 : 21, 7];
            let previous,timer;
            const update = () => {
                if (timer !== undefined) clearTimeout(timer);
                const now = new Date();
                const hour = now.getHours();
                const active = start < end ? hour >= start && hour < end : hour >= start || hour < end;
                if (active !== previous) style("night", active ? css : "");
                previous = active;
                // Bound drift after a clock or time-zone change. An hourly
                // check also covers daylight-saving gaps and repeated hours.
                const boundary = new Date(now);
                boundary.setHours(hour+1, 0, 0, 0);
                timer = setTimeout(update,Math.max(1,Math.min(3600000,boundary-now)));
            };
            update();
            document.addEventListener("visibilitychange",update);
            addEventListener("pageshow",update);
            state.set("schedule", () => {
                clearTimeout(timer);
                document.removeEventListener("visibilitychange",update);
                removeEventListener("pageshow",update);
            });
            const fmt = n => String(n).padStart(2, "0") + ":00";
            return "Scheduled " + fmt(start) + " to " + fmt(end) + " local time.";
        }
        style("night", mode === "off" ? "" : css);
        return mode === "off" ? "Theme cleared." : "Theme applied: " + mode + ".";
    }
    // @for panel
    function applyPanel(settings) {
        if (!Array.isArray(settings) || !settings.length || settings.length > 6) return "Panel rejected.";
        const switches = {
            hide:"display:none",wrap:"white-space:pre-wrap !important;overflow-wrap:anywhere",
            underline:"text-decoration:underline",monospace:"font-family:monospace",
            center:"text-align:center",reduceMotion:"animation:none !important;transition:none"
        };
        const scales = {textSize:[80,180,"font-size","%"],lineHeight:[110,220,"line-height","%"],
            measure:[36,100,"max-width","ch"],letterSpacing:[0,12,"letter-spacing","em"]};
        const safe = ":not(input,textarea,select,button,form,[contenteditable],dialog,[role=dialog],iframe):not(:has(input,textarea,select,button,form,[contenteditable],dialog,[role=dialog],iframe)):not(form *,[contenteditable] *,dialog *,[role=dialog] *)";
        let css = "";
        for (const item of settings) {
            if (!item?.binding) return "Panel rejected.";
            const {binding:{effect,selector},value} = item;
            if (typeof selector !== "string" || typeof effect !== "string") return "Panel rejected.";
            if (!Number.isInteger(value) || !/^(?:[.#][A-Za-z][A-Za-z0-9_-]{0,62}|main|article|aside|pre|code|p|nav|footer|header|blockquote|figure|section|h[123])$/.test(selector)) return "Panel rejected.";
            let declaration;
            if (Object.hasOwn(switches,effect) && (value === 1 || value === 0)) {
                if (!value) continue;
                declaration = switches[effect];
            } else if (Object.hasOwn(scales,effect)) {
                const [min,max,property,unit] = scales[effect];
                if (value < min || value > max) return "Panel rejected.";
                declaration = property + ":" + (effect === "letterSpacing" ? value/100 : value) + unit;
            } else return "Panel rejected.";
            css += selector + safe + "{" + declaration + " !important;}\n";
        }
        style("panel",css);
        return css ? "Display settings applied." : "Display settings cleared.";
    }
    // @for recipe
    function recipe(rule, locate = false) {
        const declarations = {
            bold:"font-weight:bold", italic:"font-style:italic", justify:"text-align:justify",
            expand:"max-width:none", normal:"white-space:normal",
            center:"text-align:center", space:"line-height:1.7", underline:"text-decoration:underline", mono:"font-family:monospace",
            hide: "display:none", highlight: "outline:3px solid #d88a21",
            widen: "max-width:96vw", enlarge: "font-size:1.2em", wrap: "white-space:pre-wrap !important;overflow-wrap:anywhere"
        };
        let css = "";
        const targets = [];
        for (const step of rule.steps) {
            const [[action, selector]] = Object.entries(step);
            if (!Object.hasOwn(declarations, action) || !/^[.#]?[A-Za-z][A-Za-z0-9_-]{0,62}$/.test(selector)) return "Rule rejected.";
            const safe = ":not(input,textarea,select,button,form,[contenteditable],[role=dialog],iframe):not(:has(input,textarea,select,button,form,[contenteditable],iframe)):not(form *,[contenteditable] *,[role=dialog] *)";
            targets.push(selector + safe);
            css += selector + safe + "{" + declarations[action] + " !important;}\n";
        }
        state.remove("locate");
        const matches = pattern => {
            const url=location.origin+location.pathname;
            return pattern.endsWith("*") ? url.startsWith(pattern.slice(0,-1)) : url===pattern;
        };
        const inScope = () => location.origin === origin && !location.username && !location.password &&
            (matches(rule.match || origin+"/*") || (rule.include || []).some(matches)) &&
            !(rule.exclude||[]).some(matches);
        if (locate) {
            if (!href || !inScope()) return "Outside this recipe’s path. Nothing highlighted.";
            const selector = targets.join(",");
            const count = document.querySelectorAll(selector).length;
            if (!count) return "No matching display elements here.";
            style("targets",selector + "{outline:3px dashed #f58b27!important;outline-offset:-3px!important}");
            const clear = () => state.remove("locate");
            const timer = setTimeout(clear, 6000);
            const guard = setInterval(() => { if (location.href !== href) clear(); }, 500);
            addEventListener("popstate", clear);
            state.set("locate", () => {
                clearTimeout(timer); clearInterval(guard); removeEventListener("popstate",clear); state.remove("targets");
            });
            return count + " matching elements outlined for six seconds. Nothing saved.";
        }
        const key = "recipe:" + rule.name;
        state.remove("watch:"+key);
        state.remove("idle:"+key);
        state.remove("start:"+key);
        state.remove(key);
        if (!document.documentElement && !(typeof CSSStyleSheet !== "undefined" &&
            CSSStyleSheet.prototype.replaceSync && Array.isArray(document.adoptedStyleSheets))) {
            const ready = new MutationObserver(() => {
                if (document.documentElement) recipe(rule);
            });
            ready.observe(document,{childList:true});
            state.set("start:"+key, () => ready.disconnect());
            return "Scheduled at document start.";
        }
        if (rule.idle && document.readyState!=="complete") {
            const later=()=>recipe({...rule,idle:false});
            addEventListener("load",later,{once:true});
            state.set("idle:"+key,()=>removeEventListener("load",later));
            return "Scheduled after document load.";
        }
        let active;
        function apply() {
            const next = inScope();
            if (next !== active) style(key,next ? css : "");
            active=next;
        }
        apply();
        if (rule.match && (rule.match !== origin+"/*" || rule.exclude?.length || rule.include?.length)) {
            // One URL listener per isolated owner, even across early, normal
            // and idle injections. Only re-evaluate scopes when the URL moves.
            if (!state.route) {
                const nav = globalThis.navigation;
                const jobs = new Set();
                let last = location.href;
                const dispatch = () => {
                    if (last === location.href) return;
                    last = location.href;
                    for (const job of jobs) job();
                };
                const timer = nav?.addEventListener ? null : setInterval(dispatch,500);
                addEventListener("popstate",dispatch);
                nav?.addEventListener?.("currententrychange",dispatch);
                state.route = { jobs, close() {
                    clearInterval(timer);
                    removeEventListener("popstate",dispatch);
                    nav?.removeEventListener?.("currententrychange",dispatch);
                    delete state.route;
                }};
            }
            const route = state.route;
            route.jobs.add(apply);
            state.set("watch:"+key,()=>{
                route.jobs.delete(apply);
                if (!route.jobs.size) route.close();
            });
        }
        return active ? "Applied " + rule.name + "." : "Saved path scope does not include this page.";
    }
    // @for consent
    // Only named controls inside a known consent manager. Never text-search
    // for generic Accept buttons. A request can click at most once.
    function consent(mode) {
        const selectors = [
            ["#onetrust-banner-sdk", "#onetrust-accept-btn-handler", "#onetrust-reject-all-handler"],
            ["#CybotCookiebotDialog", "#CybotCookiebotDialogBodyLevelButtonLevelOptinAllowAll", "#CybotCookiebotDialogBodyButtonDecline"],
            ["#didomi-host", "#didomi-notice-agree-button", "#didomi-notice-disagree-button"],
            ["#qc-cmp2-container", "button[mode=primary][aria-label='Agree']", "button[aria-label='Reject All']"],
            ["#iubenda-cs-banner", "button.iubenda-cs-accept-btn", "button.iubenda-cs-reject-btn"],
            ["#termly-code-snippet-support", "button[data-tid='banner-accept']", "button[data-tid='banner-decline']"],
            ["#usercentrics-root", "button[data-testid='uc-accept-all-button']", "button[data-testid='uc-deny-all-button']"],
            ["#cookie-law-info-bar", "#cookie_action_close_header", "#cookie_action_close_header_reject"],
            [".cky-consent-container", "button.cky-btn-accept", "button.cky-btn-reject"],
            ["#cookie-notice", "#cn-accept-cookie", "#cn-refuse-cookie"],
            ["#CookiebotWidget", "button.CookiebotWidget-consent-button-allow-all", "button.CookiebotWidget-consent-button-decline"],
            ["#cookiescript_injected", "button#cookiescript_accept", "button#cookiescript_reject"],
            ["#CookieInformationConsent", "button#acceptButton", "button#declineButton"],
            ["#cmplz-cookiebanner-container", "button.cmplz-accept", "button.cmplz-deny"],
            ["#cc-main", "button[data-role=all],button[data-cc=accept-all]", "button[data-role=necessary],button[data-cc=reject-all]"],
            ["#tarteaucitronRoot", "button#tarteaucitronPersonalize2", "button#tarteaucitronAllDenied2"],
            [".osano-cm-dialog", "button.osano-cm-accept-all", "button.osano-cm-denyAll"],
            ["#consentmanager", "button.cmpboxbtnyes", "button.cmpboxbtnno"],
            ["#fast-cmp-container", "#fast-cmp-home .fast-cmp-home-accept button", ".fast-cmp-home-refuse button"]
        ];
        const page = location.href;
        function visibleControl(node) {
            if (!node.getClientRects().length ||
                node.closest("[hidden],[inert],[aria-hidden=true],[aria-disabled=true]")) return false;
            const view = node.ownerDocument.defaultView;
            if (!view) return false;
            for (let cursor = node, depth = 0; cursor; cursor = cursor.parentElement || cursor.getRootNode()?.host) {
                const style = view.getComputedStyle(cursor);
                if (depth++ > 48 || style.visibility !== "visible" || style.display === "none" ||
                    (style.opacity !== "" && Number(style.opacity) < 0.1) || style.pointerEvents === "none") return false;
            }
            return true;
        }
        state.remove("banner");
        state.remove("bannerHint");
    // @for consent.once
        // Some FastCMP sites build a form in an inherited blank frame. The
        // form is INSPECT-ONLY. Keep these elements out of find()/click(),
        // including delayed and persisted choices, and never search other frames.
        function inspectBlankBanner() {
            if (!href || page !== location.href || document.hidden) return;
            const frames = document.querySelectorAll("iframe#fast-cmp-iframe");
            if (frames.length !== 1 || selectors.some(([s]) => document.querySelector(s))) return;
            const frame = frames[0];
            if (frame.hasAttribute("sandbox") || frame.hasAttribute("srcdoc") ||
                !["","about:blank"].includes(frame.getAttribute("src") || "") || !visibleControl(frame)) return;
            try {
                const doc = frame.contentDocument;
                if (!doc || doc.URL !== "about:blank" || doc.defaultView?.origin !== origin ||
                    doc.querySelectorAll("section#fast-cmp-container").length !== 1 ||
                    doc.querySelectorAll("form").length !== 1 ||
                    doc.querySelector("textarea,[contenteditable],input:not([type=hidden],[type=radio],[type=checkbox]),[id^='fast-cmp-paywall'],[class*='fast-cmp-paywall']")) return;
                const form = doc.querySelector("section#fast-cmp-container > form#fast-cmp-form");
                if (!form) return;
                const yes = form.querySelectorAll("#fast-cmp-home .fast-cmp-home-accept button.fast-cmp-button-primary");
                const no = form.querySelectorAll(".fast-cmp-home-refuse button.fast-cmp-button-secondary");
                if (yes.length !== 1 || no.length !== 1 || [yes[0],no[0]].some(button =>
                    button.form !== form || button.disabled || !visibleControl(button))) return;
                return [["accept",yes[0]],["reject",no[0]]];
            } catch { return; } // A concurrent navigation never broadens scope.
        }
        function find(choice) {
            if (page !== location.href || document.hidden) return;
            let selected;
            for (const [container, yes, no] of selectors) {
                const hosts = document.querySelectorAll(container);
                if (hosts.length > 1) return;
                const host = hosts[0];
                if (!host || host.closest("form,[hidden],[inert],[aria-hidden=true]")) continue;
                const panel = host.shadowRoot || host;
                if (panel.querySelector("input:not([type=checkbox],[type=radio],[type=hidden]),textarea,[contenteditable]")) continue;
                if (container === "#fast-cmp-container" &&
                    (!panel.querySelector("#fast-cmp-home") ||
                        panel.querySelector("[id^='fast-cmp-paywall'],[class*='fast-cmp-paywall']"))) continue;
                const matches = panel.querySelectorAll(choice === "accept" ? yes : no);
                if (matches.length > 1) return;
                const button = matches[0];
                if (!(button instanceof HTMLButtonElement) || button.form || button.disabled || !visibleControl(button)) continue;
                if (selected) return;
                selected = button;
            }
            return selected;
        }
        // Inspection supersedes any delayed one-time or saved choice.
        // Never answer with controls belonging to two different dialogs.
        if (mode === "inspect") {
            const frameChoices = inspectBlankBanner();
            const matches = frameChoices || ["accept", "reject"].map(choice => [choice, find(choice)]).filter(([,button]) => button);
            const managers = ["OneTrust","Cookiebot","Didomi","Quantcast","Iubenda","Termly","Usercentrics",
                "Cookie Law Info","CookieYes","Cookie Notice","Cookiebot","CookieScript","Cookie Information",
                "Complianz","CookieConsent","tarteaucitron","Osano","Consentmanager","FastCMP"];
            const active = frameChoices ? ["FastCMP"] : selectors.flatMap(([query], i) => {
                const host = document.querySelector(query);
                const root = host?.shadowRoot || host;
                return root && matches.some(([,button]) => root.contains(button)) ? [managers[i]] : [];
            });
            if (active.length === 1 && matches.length && href) {
                const restore = [];
                for (const [choice,button] of matches) {
                    const old=button.style.getPropertyValue("outline"), priority=button.style.getPropertyPriority("outline");
                    button.style.setProperty("outline",choice==="reject" ? "3px solid #009b83" : "3px solid #e48a12","important");
                    const own=button.style.getPropertyValue("outline");
                    restore.push(() => {
                        if (button.style.getPropertyValue("outline") !== own || button.style.getPropertyPriority("outline") !== "important") return;
                        if (old) button.style.setProperty("outline",old,priority);
                        else button.style.removeProperty("outline");
                    });
                }
                const timer = setTimeout(() => state.remove("bannerHint"),5000);
                state.set("bannerHint",() => {clearTimeout(timer);for(const undo of restore) undo();});
            }
            if (frameChoices) return "FastCMP · Accept and reject highlighted. Choose on the page. No choice made.";
            return active.length === 1 ? active[0] + " · Visible controls: " +
                matches.map(([choice]) => choice).join(", ") + ". No choice made. Waiting stopped." :
                "No unambiguous supported controls. Nothing clicked. Waiting stopped.";
        }
    // @for consent
        if (mode !== "accept" && mode !== "reject") return "Waiting stopped.";
        // Saved choices run in the top-frame world at document end, never
        // through a popup or a site's own scripts. A manager ID alone isn't
        // enough: require the matching visible pair and a coherent label.
        const automatic = href === null;
        if (automatic && state.bannerUsed) return "Already requested a choice in this document.";
        function knownHost(s) {
            return s[0] === "#" ? document.getElementById(s.slice(1)) :
                document.getElementsByClassName(s.slice(1))[0];
        }
        function eligible(button, choice) {
            if (!(button instanceof HTMLButtonElement) || !button.isConnected ||
                button.ownerDocument !== document || button.form || button.disabled ||
                button.matches(":disabled,[form],[formaction],[formmethod],[popovertarget],[commandfor],[aria-labelledby],[aria-haspopup]") ||
                button.closest("a,form,[contenteditable],[role=link],[role=menuitem],[inert]") ||
                button.querySelector("a,button,input,textarea,select") || !visibleControl(button)) return false;
            const label = choice === "accept" ?
                /^(?:accept(?: all)?(?: cookies)?|allow all(?: cookies)?|(?:i )?agree|agree to all|tout accepter|alle akzeptieren|aceptar todo|accetta tutto)$/i :
                /^(?:reject(?: all)?(?: cookies)?|deny all|decline(?: all)?|disagree|(?:only )?(?:necessary|essential) cookies(?: only)?|tout refuser|alle ablehnen|rechazar todo|rifiuta tutto)$/i;
            const valid = value => label.test(value.trim().replace(/\s+/g," "));
            const name = button.getAttribute("aria-label");
            const text = button.innerText ?? button.textContent;
            if (!(text.trim() || name) || (text.trim() && !valid(text)) || (name !== null && !valid(name))) return false;
            const r = button.getBoundingClientRect();
            const x = r.left + r.width / 2, y = r.top + r.height / 2;
            if (!(r.width >= 12 && r.height >= 12 && x > 0 && x < innerWidth && y > 0 && y < innerHeight)) return false;
            const root = button.getRootNode();
            if (root !== document && document.elementFromPoint(x,y) !== root.host) return false;
            return !!root.elementFromPoint && button.contains(root.elementFromPoint(x,y));
        }
        let observeHost, hasCandidate = false;
        function automaticTarget() {
            if (document.hidden || document.prerendering || state.bannerUsed ||
                location.href !== page || globalThis.origin !== origin || location.origin !== origin ||
                document.getElementById("fast-cmp-iframe")) return;
            let manager;
            for (const pair of selectors) {
                if (!knownHost(pair[0])) continue;
                if (manager) return; // multiple managers, even if one is hidden
                manager = pair;
            }
            if (!manager) return;
            hasCandidate = true;
            const [query, yes, no] = manager;
            const hosts = document.querySelectorAll(query);
            if (hosts.length !== 1) return;
            const host = hosts[0], panel = host.shadowRoot || host;
            observeHost?.(host);
            if (host.closest("form,a,[hidden],[inert],[aria-hidden=true],[aria-disabled=true],[contenteditable]") ||
                panel.querySelector("form,iframe,input:not([type=hidden],[type=checkbox],[type=radio]),[contenteditable],textarea,select,[id^='fast-cmp-paywall'],[class*='fast-cmp-paywall']")) return;
            const accept = panel.querySelectorAll(yes), reject = panel.querySelectorAll(no);
            if (accept.length !== 1 || reject.length !== 1 || accept[0] === reject[0] ||
                !eligible(accept[0],"accept") || !eligible(reject[0],"reject")) return;
            return mode === "accept" ? accept[0] : reject[0];
        }
        function click() {
            const button = automatic ? automaticTarget() : find(mode);
            if (!button) return false;
            state.remove("banner");
            if (automatic) state.bannerUsed = true;
            button.click();
            return true;
        }
        if (click()) return "Requested " + mode + " in a recognized banner.";
        if (automatic) {
            // Coalesce bursts. An inert page gets one expiry timer and no
            // repeating scan. Re-check the URL, both controls and hit testing
            // immediately before dispatch. Never carry work through navigation.
            let live = true, queued = null, attempts = 0;
            const stop = () => state.remove("banner");
            const watch = new MutationObserver(schedule);
            const watched = new WeakSet();
            observeHost = host => {
                const root = host.shadowRoot || host;
                if (watched.has(root)) return;
                watched.add(root);
                watch.observe(root, {childList:true,subtree:true,attributes:true,
                    attributeFilter:["hidden","class","style","disabled","aria-disabled","aria-hidden","aria-label"]});
            };
            function schedule() {
                if (!live || queued !== null) return;
                queued = setTimeout(() => {
                    queued = null;
                    if (!live) return;
                    if (location.href !== page || ++attempts > 100) return stop();
                    click();
                }, 120);
            }
            const timer = setTimeout(stop, 15000);
            watch.observe(document, {subtree:true,childList:true});
            // A present manager may be waiting for hydration or layout.
            if (hasCandidate) schedule();
            document.addEventListener("visibilitychange",schedule);
            document.addEventListener("transitionend",schedule,true);
            addEventListener("popstate",stop);
            addEventListener("hashchange",stop);
            globalThis.navigation?.addEventListener?.("currententrychange",stop);
            state.set("banner", () => {
                live = false; clearTimeout(queued); clearTimeout(timer); watch.disconnect();
                document.removeEventListener("visibilitychange",schedule);
                document.removeEventListener("transitionend",schedule,true);
                removeEventListener("popstate",stop);
                removeEventListener("hashchange",stop);
                globalThis.navigation?.removeEventListener?.("currententrychange",stop);
            });
            return "Waiting for a recognized banner.";
        }
    // @for consent.once
        let attempts = 0;
        const timer = setInterval(() => {
            if (++attempts >= 30 || location.href !== page) state.remove("banner");
            if (location.href === page) click();
        }, 500);
        state.set("banner", () => clearInterval(timer));
        return "Watching for a supported banner for 15 seconds.";
    // @for consent
    }
    // @for images media transfer transferStatus cancelTransfer
    function discover(images) {
        const urls = new Set();
        // Media elements take priority so a long navigation menu cannot
        // crowd out a playing file. Only ordinary public HTTPS addresses.
        function add(value) {
            if (!value || value.length > 1536 || urls.size >= 16) return;
            try {
                const url = new URL(value, document.baseURI);
                if (url.protocol !== "https:" || url.username || url.password || url.port || url.search || url.hash) return;
                if (!images && !/\.(mp4|webm|mov|ogv|m4v|ogg|mp3|wav|m4a|flac|opus|vtt)$/i.test(url.pathname) &&
                    !(url.origin === origin && /\.m3u8$/i.test(url.pathname))) return;
                urls.add(url.href);
            } catch { /* malformed URL */ }
        }
        const groups = images ? ["img", "video[poster]"] :
            ["video,audio,video > source,audio > source,video > track[kind=captions],video > track[kind=subtitles],audio > track[kind=captions],audio > track[kind=subtitles],a[download]", "a[href]:not([download])"];
        for (const group of groups) {
            if (urls.size === 16) break;
            const list = document.querySelectorAll(group);
            for (let i = 0; i < Math.min(list.length, 384) && urls.size < 16; i++) {
                const node = list[i];
                if (images && node.complete && node.naturalWidth && node.naturalWidth < 32) continue;
                const parent = node instanceof HTMLSourceElement || node.tagName === "TRACK" ? node.parentElement : node;
                if (parent?.mediaKeys || parent?.srcObject || parent?.closest("[data-drm]")) continue;
                if (images && node instanceof HTMLVideoElement) add(node.poster);
                else {
                    const current=node.currentSrc, declared=node.src || node.href;
                    add(current);
                    if (declared !== current) add(declared);
                }
            }
        }
        if (images && urls.size < 16) {
            // Inspect the painted URL only; never fetch pixels, hidden controls
            // or arbitrary CSS, and cap style work on repeated tile grids.
            const tiles = document.querySelectorAll('[role="img"],figure,[style*="background"],[class*="cover"],[class*="thumb"]');
            for (let i=0; i<Math.min(128,tiles.length) && urls.size<16; i++) {
                const tile=tiles[i];
                if (tile.closest("form,[hidden],[inert],[aria-hidden=true],[contenteditable],[data-drm]") || !tile.getClientRects().length) continue;
                const paint=getComputedStyle(tile);
                if (paint.visibility !== "visible" || paint.display === "none" || paint.opacity === "0") continue;
                const url=/^url\(["']?([^"')\\]+)["']?\)$/.exec(paint.backgroundImage);
                if (url) add(url[1]);
            }
        }
        function canUseMetadata() {
            if (document.querySelector("[data-drm]")) return false;
            const media = document.querySelectorAll("video,audio");
            return media.length <= 384 && !Array.prototype.some.call(media, el => el.mediaKeys || el.srcObject);
        }
        if (!images && urls.size < 16 && canUseMetadata()) {
            const metadata=document.querySelectorAll('head meta[property="og:video"],head meta[property="og:audio"],head meta[property="og:video:secure_url"],head meta[property="og:audio:secure_url"],head meta[itemprop="contentUrl"]');
            for (let i=0;i<Math.min(24,metadata.length) && urls.size<16;i++) add(metadata[i].content);
        }
        return { notice: urls.size ? "Review a URL before continuing." : "No eligible direct files found.", urls: Array.from(urls) };
    }
    // @for playback gain
    function shortcut(e) {
        return e.isTrusted && !e.defaultPrevented && e.altKey && e.shiftKey && !e.ctrlKey && !e.metaKey &&
            !e.isComposing && !e.getModifierState?.("AltGraph") &&
            !e.composedPath().some(el => el instanceof Element &&
                (el.shadowRoot || el.matches("input,textarea,select,button,form,[contenteditable],[role=textbox],[role=combobox],[role=searchbox]")));
    }
    // @for gain
    function gainKeys() {
        if (state.has("gainKeys")) { state.remove("gainKeys"); return "Volume shortcuts off."; }
        const keys = e => {
            if (!shortcut(e) || e.repeat || !["Equal","Minus","NumpadAdd","NumpadSubtract"].includes(e.code)) return;
            const media = document.querySelector("video,audio");
            if (!media) return;
            // Do not jump to amplification from an ordinary keyboard event.
            // Set an explicit boost with the slider first to raise this ceiling.
            const previous = state.currentLevel ?? Math.round(media.volume * 100);
            const delta = e.code === "Minus" || e.code === "NumpadSubtract" ? -5 : 5;
            const result = gain(Math.max(0, Math.min(previous > 100 ? 600 : 100, previous + delta)));
            state.remove("gainHint");
            if (result?.appliedLevel != null) {
                const badge=document.createElement("span");
                badge.setAttribute("role","status");
                badge.style.cssText="position:fixed;bottom:10%;left:50%;transform:translateX(-50%);background:#15171cee;color:white;padding:7px 12px;border-radius:20px;font:600 16px system-ui;pointer-events:none;z-index:2147483646";
                badge.textContent="Volume · "+result.appliedLevel+"%";
                (document.fullscreenElement || document.body)?.appendChild(badge);
                const timer=setTimeout(()=>state.remove("gainHint"),1100);
                state.set("gainHint",()=>{clearTimeout(timer);badge.remove();});
            }
            e.preventDefault();
        };
        document.addEventListener("keydown", keys);
        state.set("gainKeys", () => document.removeEventListener("keydown", keys));
        return "Volume shortcuts on: Alt + Shift and plus or minus.";
    }
    // WebKit can require a real page gesture even after a toolbar gesture.
    // Offer one short-lived confirmation, never a delayed automatic boost.
    function requestBoost(item, audio, percent) {
        if (!href || !item || !document.body || document.hidden) return;
        const src = item.currentSrc || item.src;
        const host = document.createElement("div");
        host.style.cssText = "all:initial!important;position:fixed!important;bottom:26px!important;right:26px!important;z-index:2147483647!important";
        const box = host.attachShadow({mode:"closed"});
        const enable = document.createElement("button"), cancel = document.createElement("button");
        const css = "font:600 14px system-ui;padding:12px 16px;border:0;border-radius:22px;cursor:pointer;";
        enable.type = cancel.type = "button";
        enable.style.cssText = css+"color:#251d12;background:#ffd697;";
        cancel.style.cssText = css+"color:#fff;background:#31333a;margin-left:6px;";
        enable.textContent = "Enable " + percent + "% · may clip";
        cancel.textContent = "Cancel";
        box.append(enable,cancel);
        document.body.appendChild(host);
        let live = true;
        const stop = () => state.remove("boostPrompt");
        const current = () => live && host.isConnected && !document.hidden && href === location.href &&
            !item.mediaKeys && !item.srcObject && item.isConnected && (item.currentSrc || item.src) === src &&
            document.querySelectorAll("video,audio").length === 1;
        const confirm = async event => {
            if (!event.isTrusted || !current() || enable.disabled) return;
            enable.disabled = true;
            const r = enable.getBoundingClientRect();
            const x = r.left + r.width/2, y = r.top + r.height/2;
            if (document.elementFromPoint(x,y) !== host || getComputedStyle(host).opacity !== "1") return stop();
            try {
                await audio.resume();
                if (!current() || audio.state !== "running") return stop();
                // Revalidate the same source, playback object and scope in gain().
                const result = gain(percent);
                const status = document.createElement("span");
                status.style.cssText = css+"background:#22262c;color:white;";
                status.setAttribute("role","status");
                status.textContent = result.appliedLevel === percent ? "Volume · "+percent+"%" : "Boost not applied";
                box.replaceChildren(status);
                document.body.appendChild(host);
                const expiry = setTimeout(()=>state.remove("boostStatus"),2200);
                state.set("boostStatus",()=>{clearTimeout(expiry);host.remove()});
            } catch { stop(); }
        };
        enable.addEventListener("click",confirm);
        cancel.addEventListener("click",stop);
        const timer = setTimeout(stop,15000);
        const escape = e => { if (e.key==="Escape") stop(); };
        document.addEventListener("keydown",escape,true);
        document.addEventListener("visibilitychange",stop);
        item.addEventListener("emptied",stop);
        addEventListener("popstate",stop);
        globalThis.navigation?.addEventListener?.("currententrychange",stop);
        state.set("boostPrompt",()=>{
            live=false;clearTimeout(timer);host.remove();
            enable.removeEventListener("click",confirm);cancel.removeEventListener("click",stop);
            item.removeEventListener("emptied",stop);
            document.removeEventListener("keydown",escape,true);
            document.removeEventListener("visibilitychange",stop);
            removeEventListener("popstate",stop);
            globalThis.navigation?.removeEventListener?.("currententrychange",stop);
        });
    }
    function gain(percent) {
        state.remove("boostPrompt");
        state.remove("boostStatus");
        if (!Number.isInteger(percent) || percent < 0 || percent > 600) return "Unsupported gain.";
        const media = Array.from(document.querySelectorAll("video,audio")).slice(0, 32);
        if (!media.length) return "No media on this page.";
        const mixer = globalThis.__enzimMixer ||= { routes: new WeakMap() };
        state.remove("gain");
        const undo = [];
        let changed = 0, pending = false, missing = false, unsupported = false;
        for (const item of media) {
            try {
                const original = item.volume;
                let route = mixer.routes.get(item);
                if (percent > 100) {
                    const address = new URL(item.currentSrc || item.src);
                    // MediaElementSource can silence cross-origin streams; skip
                    // these instead of connecting them to the analysis graph.
                    if (address.origin !== origin || address.protocol !== "https:" ||
                        item.mediaKeys || item.srcObject) continue;
                    if (!globalThis.AudioContext) { missing = true; continue; }
                    if (!route) {
                        const audio = mixer.context ||= new AudioContext();
                        if (audio.state !== "running") {
                            // WebKit can start the graph asynchronously. Do not
                            // attach a silent route or boost later without a click.
                            pending = true;
                            audio.resume().catch(() => {});
                            continue;
                        }
                        if (typeof audio.createMediaElementSource !== "function") { unsupported=true; continue; }
                        const amp = audio.createGain();
                        let source;
                        try {
                            amp.connect(audio.destination);
                            source = audio.createMediaElementSource(item);
                            source.connect(amp);
                        } catch {
                            try { amp.disconnect(); } catch {}
                            unsupported = true;
                            continue;
                        }
                        route = { source, amp };
                        mixer.routes.set(item, route);
                    }
                }
                if (route) {
                    const { amp } = route;
                    amp.gain.value = Math.max(1, percent / 100);
                    undo.push(() => { amp.gain.value = 1; });
                }
                item.volume = Math.min(1, percent / 100);
                undo.push(() => { item.volume = original; });
                changed++;
            } catch { /* one unsupported stream must not reject other media */ }
        }
        if (changed && percent <= 100) {
            // Preserve a tab-level reduction when the page swaps tracks. Do
            // not automatically construct new audio graphs or transfer boost.
            const applied = new Map(), existing = new WeakSet(media);
            const onReady = e => {
                const item=e.target;
                if (!(item instanceof HTMLMediaElement) || existing.has(item) || applied.has(item) || !item.isConnected) return;
                for (const [other,volume] of applied) if (!other.isConnected) {
                    if (other.volume === percent/100) other.volume=volume;
                    applied.delete(other);
                }
                if (applied.size + media.length >= 32) return;
                applied.set(item,item.volume); item.volume=percent/100;
            };
            document.addEventListener("loadedmetadata",onReady,true);
            undo.push(()=>{
                document.removeEventListener("loadedmetadata",onReady,true);
                for(const [item,volume] of applied) if (item.volume === percent/100) item.volume=volume;
            });
        }
        if (changed) state.currentLevel=percent;
        state.set("gain", () => { delete state.currentLevel; for (const f of undo) f(); });
        if (!changed && pending) {
            if (media.length === 1) requestBoost(media[0],mixer.context,percent);
            return {notice:state.has("boostPrompt") ?
                "Audio is not ready. Confirm the boost on the page within 15 seconds." :
                "Audio is not ready. Start one same-origin file, then retry. No boost applied."};
        }
        if (!changed && (missing || unsupported)) return {notice:"Web Audio routing is unavailable for this source. Use up to 100%.",appliedLevel:null};
        return changed ? {notice:percent + "% · " + changed + " of " + media.length + " media elements.", appliedLevel:percent} :
            {notice:"Amplification unavailable. Start a same-origin file on the page and retry.", appliedLevel:null};
    }
    // @for playback segments rating duration
    function mainVideo() {
        return document.querySelector("video.html5-main-video") || document.querySelector("video");
    }
    // @for playback segments rating
    // A watcher is leased to one reviewed video. Follow rebuilt players and
    // controls on that video only; never carry a decision to the next URL.
    function youtubeId() {
        if (!["https://www.youtube.com","https://m.youtube.com","https://youtube.com"].includes(origin)) return null;
        const u = new URL(location.href);
        const ids = u.searchParams.getAll("v");
        const id = u.pathname === "/watch" && ids.length === 1 ? ids[0] :
            u.pathname.match(/^\/(?:embed|shorts|live)\/([\w-]{11})\/?$/)?.[1];
        return id && /^[\w-]{11}$/.test(id) ? id : null;
    }
    function youtubeVideo() {
        const scope = document.querySelector("ytd-reel-video-renderer[is-active]") || document;
        return scope.querySelector("#movie_player video.html5-main-video,.html5-video-player video.html5-main-video")
            || scope.querySelector("#movie_player video,.html5-video-player video") || scope.querySelector("video");
    }
    function youtubeReady(video, id) {
        const current = video?.closest("ytd-watch-flexy[video-id],ytd-reel-video-renderer[video-id]")?.getAttribute("video-id");
        return video?.isConnected && (!current || current === id) &&
            !video.closest(".ad-showing,.ad-interrupting,.ytp-ad-player-overlay,[hidden],[inert]") &&
            Number.isFinite(video.duration) && video.duration > 0 && !video.seeking && !video.ended;
    }
    function watchPlayer(key, attach) {
        const url = location.href, id = youtubeId();
        if (!id) return false;
        let active = true, video, player, adapter, queued;
        const stop = () => { if (active) state.remove(key); };
        const alive = () => active && location.href === url;
        function mount() {
            queued = null;
            if (!alive()) { stop(); return; }
            const next = youtubeVideo();
            const parent = next?.closest("#movie_player,.html5-video-player");
            if (next !== video || parent !== player) {
                adapter?.destroy();
                video = next; player = parent;
                const current = () => alive() && video === next && next?.isConnected;
                adapter = next ? attach(video, player, id, current, stop) : null;
            }
            adapter?.refresh();
            // A mounted action needs the video, controls, timeline and their
            // ancestor paths, not page-wide comments or clock text. If any
            // part is missing, return to discovery until it reappears.
            if (adapter?.roots && !adapter.missing()) {
                const nodes = new Set();
                for (const leaf of adapter.roots())
                    for (let n=leaf.parentElement; n && !nodes.has(n); n=n.parentElement) nodes.add(n);
                tree.disconnect();
                for (const node of nodes) tree.observe(node,{childList:true});
            } else {
                tree.disconnect();
                tree.observe(document.documentElement,{subtree:true,childList:true});
            }
        }
        // Never rescan the document on each player mutation. The short delay
        // coalesces render batches. The sparse guard catches pushState changes.
        const schedule = () => {
            if (active && queued == null) queued = setTimeout(mount, 50);
        };
        const tree = new MutationObserver(() => {
            if (!alive()) stop();
            else if (!video?.isConnected || !player?.isConnected || adapter?.missing()) schedule();
        });
        tree.observe(document.documentElement, {subtree:true, childList:true});
        // Animation churn in a healthy player is not a reason to run a
        // full remount every 1.5 s. Native navigation delivers SPA changes.
        const nav = globalThis.navigation;
        const check = () => {
            if (!alive()) stop();
            else if (!video?.isConnected || !player?.isConnected || adapter?.missing()) schedule();
        };
        nav?.addEventListener?.("currententrychange",check);
        const guard = nav?.addEventListener ? null : setInterval(check, 1500);
        const events = ["yt-navigate-start"];
        for (const name of events) document.addEventListener(name, stop, true);
        addEventListener("popstate", stop);
        addEventListener("hashchange", stop);
        document.addEventListener("yt-navigate-finish", mount);
        document.addEventListener("loadedmetadata", schedule, true);
        state.set(key, () => {
            active = false;
            clearTimeout(queued); clearInterval(guard); tree.disconnect();
            nav?.removeEventListener?.("currententrychange",check);
            for (const name of events) document.removeEventListener(name, stop, true);
            removeEventListener("popstate", stop);
            removeEventListener("hashchange", stop);
            document.removeEventListener("yt-navigate-finish", mount);
            document.removeEventListener("loadedmetadata", schedule, true);
            adapter?.destroy();
        });
        mount();
        return true;
    }
    // @for playback segments
    function seekable(video, time) {
        if (!Number.isFinite(time) || time < 0 || time > video.duration) return false;
        const s = video.seekable;
        if (!s?.length) return true;
        for (let i=0; i<s.length; ++i) if (time >= s.start(i) && time <= s.end(i)+.05) return true;
        return false;
    }
    // @for playback
    function speedButton() {
        if (state.has("speedButton")) { state.remove("speedButton"); return "Player speed control off."; }
        const ok = watchPlayer("speedButton", (video, player, id, current) => {
            const button = document.createElement("button");
            const initialRate = video.playbackRate;
            let ownRate;
            button.type = "button";
            button.style.cssText = "background:#0007;color:white;border:1px solid #fff4;border-radius:20px;align-self:center;cursor:pointer;font:600 13px system-ui;height:28px;min-width:50px;margin:0 6px;padding:0 7px";
            const update = () => {
                const value = Number(video.playbackRate.toFixed(2)) + "×";
                if (button.textContent !== value) button.textContent = value;
                button.setAttribute("aria-label", "Playback speed " + value + ". Next speed; Shift to decrease.");
                button.title = "Youtube+ · Change speed (Shift: slower)";
            };
            const press = e => {
                if (!e.isTrusted || !current() || !youtubeReady(video,id) || !player?.contains(button)) return;
                e.preventDefault(); e.stopPropagation();
                const levels = [.5,.75,1,1.25,1.5,1.75,2,2.5,3,4];
                const n = e.shiftKey ? levels.reverse().find(r => r < video.playbackRate) : levels.find(r => r > video.playbackRate);
                ownRate = n ?? 1;
                video.playbackRate = ownRate;
                update();
            };
            const refresh = () => {
                const bar = player?.querySelector(".ytp-left-controls,.ytp-right-controls");
                if (!bar || button.parentElement === bar || bar.closest("form,a,[inert]")) return;
                update(); bar.appendChild(button);
            };
            video.addEventListener("ratechange", update);
            button.addEventListener("click", press);
            return {refresh, roots:() => [video,button], missing:() => !button.isConnected, destroy() {
                button.removeEventListener("click", press);
                video.removeEventListener("ratechange", update);
                if (ownRate != null && video.playbackRate === ownRate) video.playbackRate = initialRate;
                button.remove();
            }};
        });
        return ok ? "Speed control enabled on this player. Shift-click to slow down." : "Open one YouTube video first.";
    }
    function playerTools() {
        if (!href) return "Open one YouTube video first.";
        const ok = watchPlayer("playerTools", (video, player, id, current) => {
            const group = document.createElement("span");
            group.setAttribute("role", "group");
            group.setAttribute("aria-label", "Youtube+ loop and seek");
            group.style.cssText = "display:inline-flex;align-self:center;align-items:center;margin:0 4px;gap:1px;background:#0005;border-radius:20px;white-space:nowrap;line-height:1";
            const listeners = [];
            const allowed = () => current() && youtubeReady(video,id) && player?.contains(group) &&
                !group.closest("form,a,[inert],[hidden],[aria-hidden=true]") && Number.isFinite(video.currentTime);
            let start, end;
            const make = (text, label, action) => {
                const b = document.createElement("button");
                b.type = "button";
                b.textContent = text;
                b.setAttribute("aria-label",label); b.title = label;
                b.style.cssText = "background:transparent;color:white;border:0;border-radius:14px;cursor:pointer;font:600 12px/1 system-ui;height:28px;min-width:32px;padding:0 5px;outline-offset:-2px";
                const click = e => {
                    if (!e.isTrusted || !allowed() || b.parentElement !== group) return;
                    e.stopPropagation(); e.preventDefault(); action(e);
                };
                b.addEventListener("click",click);
                listeners.push(() => b.removeEventListener("click",click));
                group.appendChild(b);
                return b;
            };
            const move = dir => e => {
                const delta = dir * (e.shiftKey ? 1/30 : 10);
                const to = Math.max(0, Math.min(video.duration, video.currentTime + delta));
                if (!seekable(video, to)) return;
                if (e.shiftKey) video.pause();
                video.currentTime = to;
            };
            make("−10","Back 10 seconds. Shift: previous frame.",move(-1));
            const loop = make("A–B", "Set loop start", e => {
                const now = video.currentTime;
                if (e.shiftKey || end != null) {
                    start = end = undefined;
                } else if (start == null || now <= start + .25) {
                    if (seekable(video,now)) start = now;
                } else if (seekable(video,start) && seekable(video,now)) {
                    end = now;
                    video.currentTime = start;
                }
                update();
            });
            make("+10","Forward 10 seconds. Shift: next frame.",move(1));
            const update = () => {
                const text = start == null ? "A–B" : end == null ? "Set B" : "Stop";
                const label = start == null ? "Set loop start" : end == null ?
                    "Loop from " + start.toFixed(1) + " s to now. Shift to cancel." :
                    "Stop loop from " + start.toFixed(1) + " to " + end.toFixed(1) + " seconds";
                loop.textContent = text;
                loop.title = label;
                loop.setAttribute("aria-label",label);
                loop.setAttribute("aria-pressed",String(end != null));
                loop.style.background = start == null ? "transparent" : "#126967";
                if (end != null) video.addEventListener("timeupdate",tick);
                else video.removeEventListener("timeupdate",tick);
            };
            const tick = () => {
                if (end != null && allowed() && video.currentTime >= end &&
                    end <= video.duration && seekable(video,start)) video.currentTime = start;
            };
            const clear = () => { start = end = undefined; update(); };
            const refresh = () => {
                const bar = player?.querySelector(".ytp-left-controls,.ytp-right-controls");
                if (!bar || bar.closest("form,a,[inert]")) { group.remove(); return; }
                if (group.parentElement !== bar) bar.appendChild(group);
                group.style.display = youtubeReady(video,id) ? "inline-flex" : "none";
            };
            const observer = new MutationObserver(refresh);
            if (player) observer.observe(player,{attributes:true,attributeFilter:["class"]});
            const container = video.closest("ytd-watch-flexy,ytd-reel-video-renderer");
            if (container) observer.observe(container,{attributes:true,attributeFilter:["video-id"]});
            video.addEventListener("emptied",clear);
            video.addEventListener("seeked",refresh);
            update();
            return {refresh, roots:() => [video,group], missing:() => !group.isConnected, destroy(){
                observer.disconnect();
                for (const f of listeners) f();
                video.removeEventListener("timeupdate",tick);
                video.removeEventListener("emptied",clear);
                video.removeEventListener("seeked",refresh);
                group.remove();
            }};
        });
        return ok ? "Loop and seek enabled in this player." : "Open one YouTube video first.";
    }
    function playback(mode, position) {
        if (mode === "playerTools") return playerTools();
        if (mode === "speedButton") return speedButton();
        const styles = {
            focus: "#secondary,#comments,#related,ytd-merch-shelf-renderer,ytd-rich-section-renderer,.ytp-ce-element,.ytp-endscreen-content {display:none!important}",
            mirror: "#movie_player video.html5-main-video {scale:-1 1!important}",
            related: "#related, ytd-watch-next-secondary-results-renderer {display:none!important}",
            comments: "#comments,ytd-comments {display:none!important}",
            shorts: "ytd-reel-shelf-renderer,ytd-rich-section-renderer:has(a[href^='/shorts/']),ytd-video-renderer:has(a[href^='/shorts/']){display:none!important}",
            theater: "ytd-watch-flexy #primary {max-width:none!important;width:100%!important} #secondary{display:none!important} #player-container-outer{max-width:none!important}",
            cinema: "html,body,ytd-app,#page-manager,#content{background:#050506!important} #masthead-container,#below,#secondary{opacity:.08!important} #masthead-container:hover,#below:hover,#secondary:hover{opacity:1!important}"
        };
        if (Object.hasOwn(styles, mode)) return toggleStyle("layout:" + mode, styles[mode]);
        if (mode === "keys") {
            if (state.has("keys")) { state.remove("keys"); return "Player shortcuts off."; }
            const keys = e => {
                if (!shortcut(e)) return;
                const video = mainVideo();
                if (!video) return;
                const action = {ArrowLeft:"earlier",ArrowRight:"later",KeyL:"loop",KeyT:"theater",KeyF:"focus",KeyC:"captions",KeyJ:"prevFrame",KeyK:"frame"}[e.code];
                if (action) {
                    if (!e.repeat || e.code.startsWith("Arrow")) playback(action);
                } else if (e.code === "ArrowUp" || e.code === "ArrowDown") {
                    video.playbackRate = Math.min(4, Math.max(.25, video.playbackRate + (e.code === "ArrowUp" ? .25 : -.25)));
                } else return;
                e.preventDefault();
            };
            document.addEventListener("keydown", keys);
            state.set("keys", () => document.removeEventListener("keydown", keys));
            return "Player shortcuts enabled: Alt + Shift and arrows, L, T, F, C, J or K.";
        }
        if (mode === "captions" || mode === "quality" || mode === "autoplay") {
            // Operate on a visible first-party control, never a private player API.
            const selector = {captions:".ytp-subtitles-button",quality:".ytp-settings-button",autoplay:".ytp-autonav-toggle-button"}[mode];
            const control = document.querySelector("#movie_player .ytp-chrome-controls " + selector);
            if (!(control instanceof HTMLElement) || control.closest("form,a,[hidden],[inert],[disabled],[aria-disabled=true]") ||
                !control.getClientRects().length || getComputedStyle(control).visibility !== "visible") return "Show the player controls and try again.";
            control.click();
            return mode === "quality" ? "Select Quality from the player menu." : "Requested " + mode + " toggle.";
        }
        if (mode === "progress") return toggleStyle("layout:progress", ".ytp-play-progress,.ytp-scrubber-button{background:#40dbc7!important} .ytp-progress-bar-container{height:8px!important}");
        if (mode === "annotations") return toggleStyle("layout:annotations", ".ytp-ce-element,.ytp-endscreen-content,.ytp-cards-teaser,.ytp-cards-button {display:none!important}");
        if (mode === "readable") return toggleStyle("layout:readable", ".ytp-caption-segment{font-family:system-ui!important;font-size:1.13em!important;background-color:#000d!important;color:white!important;line-height:1.4!important}");
        if (mode.startsWith("speed")) {
            const rate = Number(mode.slice(5)) / 100;
            const setRate = () => { const video = mainVideo(); if (video) video.playbackRate = rate; };
            if (!(rate >= .25 && rate <= 4)) return "Invalid playback speed.";
            state.remove("speed");
            const initial = mainVideo()?.playbackRate || 1;
            setRate();
            document.addEventListener("loadedmetadata", setRate, true);
            state.set("speed", () => { document.removeEventListener("loadedmetadata", setRate, true); const v = mainVideo(); if (v) v.playbackRate = initial; });
            return "Playback speed: " + rate + "×.";
        }
        const video = mainVideo();
        if (!video) return "Start a video first.";
        if (mode === "position") {
            if (!Number.isInteger(position) || position < 0 || position > 100 || !Number.isFinite(video.duration) ||
                video.duration <= 0 || document.querySelector(".ad-showing")) return "Start a recorded video first.";
            video.currentTime = video.duration * (position / 100);
            return "Moved to " + position + "%.";
        }
        if (mode === "loop") {
            if (state.has("loop")) state.remove("loop");
            else {
                const before = video.loop;
                video.loop = !before;
                state.set("loop", () => { video.loop = before; });
            }
            return video.loop ? "Loop on." : "Loop off.";
        }
        if (mode === "abStart") { state.loopStart = video.currentTime; return "Loop starts at " + state.loopStart.toFixed(1) + "s."; }
        if (mode === "abEnd") {
            const start = state.loopStart;
            const end = video.currentTime;
            if (start == null || end <= start + .25) return "Set the start first and move forward.";
            const page = location.href;
            const repeat = () => {
                if (page !== location.href) { state.remove("repeat"); return; }
                if (video.currentTime >= end) video.currentTime = start;
            };
            state.remove("repeat");
            video.addEventListener("timeupdate", repeat);
            state.set("repeat", () => video.removeEventListener("timeupdate", repeat));
            video.currentTime = start;
            return "Looping " + start.toFixed(1) + "–" + end.toFixed(1) + "s.";
        }
        if (mode === "abStop") { state.remove("repeat"); delete state.loopStart; return "Range loop off."; }
        if (mode === "earlier" || mode === "later") { video.currentTime = Math.max(0, video.currentTime + (mode === "earlier" ? -10 : 10)); return "Moved 10 seconds."; }
        if (mode === "restart" || mode === "frame" || mode === "prevFrame") {
            if (document.querySelector(".ad-showing") || !Number.isFinite(video.duration)) return "Start a recorded video first.";
            if (mode === "restart") { video.currentTime = 0; return "Moved to start."; }
            video.pause();
            video.currentTime = Math.min(video.duration, Math.max(0, video.currentTime + (mode === "frame" ? 1 : -1) / 30));
            return mode === "frame" ? "Advanced 1/30 second." : "Rewound 1/30 second.";
        }
        if (mode === "pip") {
            if (!document.pictureInPictureEnabled || !video.requestPictureInPicture) return "Picture-in-picture is unavailable here.";
            video.requestPictureInPicture().catch(() => {});
            return "Requested picture-in-picture; the engine may require a page gesture.";
        }
        return "Unsupported playback action.";
    }
    // @for rating
    function rating(op) {
        state.remove("rating");
        if (!href || ![op.likes, op.dislikes].every(n => Number.isSafeInteger(n) && n >= 0)) return "No estimate.";
        const lang = document.documentElement.lang?.replaceAll("_","-") || undefined;
        function format(locale) {
            // Like the native number: 996, 1.2K, 18K, 453K, 1.4M. Let
            // Intl choose the compact divisor, suffix, digits and separators.
            const options = {notation:"compact",compactDisplay:"short",roundingMode:"trunc",maximumFractionDigits:1};
            const fmt = new Intl.NumberFormat(locale,options);
            const parts = fmt.formatToParts(op.dislikes);
            if (parts.some(p => p.type === "compact") &&
                parts.filter(p => p.type === "integer").map(p => p.value).join("").length > 1)
                options.maximumFractionDigits = 0;
            return new Intl.NumberFormat(locale,options).format(op.dislikes);
        }
        let label;
        try { label = format(lang); } catch { label = format(undefined); }
        const ok = watchPlayer("rating", (video, player, id, current) => {
            const count = document.createElement("span");
            count.setAttribute("role","note");
            count.setAttribute("data-enzim-ryd","");
            count.textContent = label;
            count.setAttribute("aria-label", op.dislikes.toLocaleString() + " dislikes · Return YouTube Dislike estimate");
            // Do not copy native nodes, events, accessible names or pressed state.
            // Keep the original button as the sole click and focus target.
            const scope = video.closest("ytd-watch-flexy,ytd-reel-video-renderer") || document;
            let native, undo = [];
            function detach() {
                count.remove();
                for (const restore of undo) restore();
                undo = []; native = null;
            }
            function own(el, key, value) {
                const before = el.style.getPropertyValue(key), priority = el.style.getPropertyPriority(key);
                el.style.setProperty(key,value,"important");
                const applied = el.style.getPropertyValue(key);
                undo.push(() => {
                    if (el.style.getPropertyValue(key) !== applied || el.style.getPropertyPriority(key) !== "important") return;
                    if (before) el.style.setProperty(key,before,priority); else el.style.removeProperty(key);
                });
            }
            function attach(button) {
                const area = button.closest("segmented-like-dislike-button-view-model,ytd-segmented-like-dislike-button-renderer,#actions,ytm-slim-video-action-bar-renderer,ytd-watch-metadata");
                const sample = area?.querySelector("like-button-view-model button .yt-spec-button-shape-next__button-text-content, #segmented-like-button button .yt-spec-button-shape-next__button-text-content") ||
                    area?.querySelector("like-button-view-model button, #segmented-like-button button");
                const font = getComputedStyle(sample || button);
                count.style.cssText = "color:inherit;white-space:nowrap;display:inline-flex;align-items:center;flex:none;margin-inline-start:6px;pointer-events:none;user-select:none;direction:inherit";
                for (const key of ["fontFamily","fontSize","fontWeight","lineHeight","letterSpacing"])
                    if (font[key]) count.style[key] = font[key];
                native = button;
                own(button,"width","auto");
                own(button,"max-width","none");
                own(button,"padding-inline-end","14px");
                own(button,"padding-inline-start","10px");
                const icon = button.querySelector(".yt-spec-button-shape-next__icon");
                if (icon) own(icon,"margin-inline","0px");
                if (!document.getElementById("enzim-ryd-"+id)) {
                    count.id="enzim-ryd-"+id;
                    const old=button.getAttribute("aria-describedby");
                    const desc=old ? old+" "+count.id : count.id;
                    button.setAttribute("aria-describedby",desc);
                    undo.push(() => {
                        if (button.getAttribute("aria-describedby")!==desc) return;
                        if (old===null) button.removeAttribute("aria-describedby"); else button.setAttribute("aria-describedby",old);
                    });
                }
                button.append(count);
            }
            const refresh = () => {
                const watchId = video.closest("ytd-watch-flexy[video-id],ytd-reel-video-renderer[video-id]")?.getAttribute("video-id");
                if (!current() || (watchId && watchId !== id)) { detach(); return; }
                if (native?.isConnected && count.parentElement === native && native.closest("#actions,ytd-watch-metadata,ytm-slim-video-action-bar-renderer")) return;
                detach();
                // No title fallback or detached badge when YouTube hides actions.
                const direct = scope.querySelector("ytd-watch-metadata dislike-button-view-model button, ytd-watch-metadata #segmented-dislike-button button, #actions dislike-button-view-model button, #actions #segmented-dislike-button button, ytm-slim-video-action-bar-renderer ytm-dislike-button-renderer button") ||
                    scope.querySelector("#actions button[aria-label*='dislike' i]");
                if (!direct || direct.closest("form,a,[hidden],[inert],[aria-hidden=true]") ||
                    direct.querySelector("[data-enzim-ryd],.yt-spec-button-shape-next__button-text-content:not(:empty)") ||
                    /\p{Number}/u.test(direct.textContent)) return;
                attach(direct);
            };
            const observer = new MutationObserver(refresh);
            if (scope !== document) observer.observe(scope,{attributes:true,attributeFilter:["video-id"]});
            return {refresh,missing:() => !native?.isConnected || count.parentElement !== native,
                roots:() => [video,count],destroy(){ observer.disconnect(); detach(); }};
        });
        return ok ? "Dislike count enabled in video actions." : "Open one YouTube video first.";
    }
    // @for segments
    function timeline(host, items, duration, fallback) {
        const layers = [];
        for (const [index,mode] of ["skip","mark","mute"].entries()) {
            const group = items.filter(item => item.mode === mode);
            if (!group.length) continue;
            const track = document.createElement("div");
            track.setAttribute("role", "img");
            track.setAttribute("aria-label", group.map(i => i.name + " " + i.start + "–" + i.end + " s, " + mode).join("; "));
            track.dataset.enzimTrack = mode;
            // Keep the entire YouTube scrub surface active, including clicks
            // and drag. Overlap is represented by distinct thin lanes.
            track.style.cssText = "position:absolute;left:0;right:0;height:3px;pointer-events:none;z-index:36;bottom:" + ((fallback?2:0)+index*3) + "px";
            for (const i of group) {
                const marker = document.createElement("span");
                marker.style.cssText = "position:absolute;pointer-events:none;min-width:1px;left:" + i.start/duration*100 + "%;width:" +
                    (Math.min(i.end,duration)-i.start)/duration*100 + "%;height:100%;background:" + i.color;
                marker.dataset.category = i.category;
                track.appendChild(marker);
            }
            host.appendChild(track);
            layers.push(track);
        }
        return layers;
    }
    function segments(op) {
        const id = youtubeId();
        if (!id || !href) return "Open one YouTube video first.";
        if (op.mode === "preview") {
            const video = youtubeVideo(), bounds = op.range;
            if (!youtubeReady(video,id) || (op.duration != null && Math.abs(video.duration-op.duration)>1) || !Array.isArray(bounds) || bounds.length !== 2 || !bounds.every(Number.isFinite) ||
                bounds[0] < 0 || bounds[1] <= bounds[0] || bounds[1] > video.duration + .5 || !seekable(video,bounds[0])) return "Cannot preview this range.";
            state.remove("segments");
            video.currentTime = bounds[0];
            return "Moved to " + bounds[0].toFixed(1) + " s. Automatic skipping paused.";
        }
        if (op.mode === "undo") {
            if (!state.undoSegment?.()) return "No skip to undo.";
            state.remove("segments");
            return "Skip undone. Automatic skipping paused.";
        }
        state.remove("segments");
        const legend = {
            sponsor:["Sponsor","#50eb82"], selfpromo:["Self-promotion","#ffe765"], interaction:["Reminder","#e590ff"],
            intro:["Intro","#40dcef"], outro:["Outro","#679fff"], preview:["Preview","#ff8cbb"], music_offtopic:["Non-music","#ff805c"]
        };
        const items = [];
        for (const [mode, ranges] of [["skip",op.ranges],["mark",op.marks],["mute",op.mutes]]) {
            if (!Array.isArray(ranges)) continue;
            for (const [index,r] of ranges.slice(0,128).entries()) {
                if (!Array.isArray(r) || r.length !== 2 || !r.every(Number.isFinite) || r[0] < 0 || r[0] >= r[1]) continue;
                const tag = op.tags?.[mode]?.[index];
                const category = Object.hasOwn(legend,tag) ? tag : "manual";
                const [name,color] = legend[category] || ["Segment","#ffb65c"];
                const expected = op.durations?.[mode]?.[index];
                items.push({mode, category, name, color, expected, start:r[0], end:r[1]});
            }
        }
        if (!items.length) return "Skipping off.";
        items.sort((a,b) => a.start-b.start);
        watchPlayer("segments", (video, player, videoId, current, stop) => {
            let retired = false;
            let mutedHere = false, inRange = false, last, suppress, prompt, hideTimer, panel, label, button;
            let layers = [], valid = [], length = -1, host;
            const release = () => {
                if (mutedHere && video.muted) video.muted = false;
                mutedHere = false; inRange = false;
            };
            const changed = () => { if (!video.muted) mutedHere = false; };
            const ready = () => !retired && current() && youtubeReady(video,videoId);
            const close = () => {
                clearTimeout(hideTimer); prompt = null;
                button?.removeEventListener("blur",close);
                if (panel) panel.hidden = true;
            };
            const undo = () => {
                if (!ready() || !last || !seekable(video,last.at)) return false;
                suppress = last;
                last = null;
                close(); release();
                video.currentTime = suppress.at;
                return true;
            };
            state.undoSegment = undo;
            function click(e) {
                if (!e.isTrusted || !ready() || !prompt || !player?.contains(button) || panel.hidden) return;
                e.preventDefault(); e.stopPropagation();
                if (prompt === "undo") undo();
                else if (contains(prompt,video.currentTime) && valid.includes(prompt)) jump(prompt, prompt.end);
            }
            function show(item, action) {
                if (!player || (prompt === action && panel?.isConnected && !panel.hidden)) return;
                close();
                if (!panel) {
                    panel = document.createElement("div");
                    panel.setAttribute("role","group");
                    panel.setAttribute("aria-label","SkipSponsor");
                    panel.style.cssText = "position:absolute;bottom:18%;right:3%;z-index:55;max-width:90%;padding:7px 10px;color:white;background:#17171bf5;border-radius:12px;box-shadow:0 2px 8px #0005;font:600 14px system-ui";
                    label = document.createElement("span");
                    label.setAttribute("role","status");
                    label.setAttribute("aria-live","polite");
                    button = document.createElement("button");
                    button.type = "button";
                    button.style.cssText = "font:inherit;margin-inline-start:10px;padding:6px 12px;border:0;border-radius:12px;cursor:pointer;background:white;color:#17171b";
                    button.addEventListener("click", click);
                    panel.append(label,button);
                }
                if (!panel.isConnected) player.appendChild(panel);
                panel.hidden = false;
                prompt = action;
                label.style.color = item.color;
                const skipped = action === "undo";
                label.textContent = item.name + (skipped ? " skipped" : " · " + Math.ceil(item.end-item.start) + "s");
                button.textContent = skipped ? "Undo" : "Skip";
                button.setAttribute("aria-label",(skipped ? "Undo skip: " : "Skip once: ") + item.name);
                if (skipped) hideTimer = setTimeout(() => {
                    if (button === document.activeElement) button.addEventListener("blur",close,{once:true});
                    else close();
                }, 6500);
            }
            const contains = (i,t) => i.start <= t && t < i.end;
            function jump(i, end) {
                const target = Math.min(end, video.duration);
                if (!ready() || target-video.currentTime < .05 || !seekable(video,target)) return;
                last = {at:video.currentTime,start:i.start,end};
                release(); close();
                video.currentTime = target;
                show(i, "undo");
            }
            function paint() {
                const next = player?.querySelector(".ytp-progress-bar,.ypcs-scrub-slider-slot.ytu-player-controls") ||
                    player?.querySelector(".ytp-progress-bar-container,.ytp-progress-list") || player;
                const duration = ready() ? video.duration : -1;
                if (next === host && length === duration && layers.every(n => n.parentElement === host)) return;
                for (const n of layers) n.remove();
                layers = []; host = next; length = duration;
                valid = items.filter(i => i.start < duration && i.end <= duration+.5 &&
                    (i.expected == null || Math.abs(i.expected-duration)<=1));
                if (host && valid.length) layers = timeline(host, valid, length, host === player);
            }
            function tick() {
                if (!current()) { release(); close(); if (location.href !== href) stop(); return; }
                if (video.seeking) return;
                if (!ready()) { release(); close(); paint(); return; }
                if (length !== video.duration) paint();
                const time = video.currentTime;
                if (!valid.some(i => i.mode === "mute" && contains(i,time))) release();
                else if (!inRange) {
                    inRange = true;
                    if (!video.muted) { video.muted = true; mutedHere = true; }
                }
                if (suppress && contains(suppress,time)) return;
                suppress = null;
                const auto = valid.find(i => i.mode === "skip" && contains(i,time));
                if (auto) {
                    let end = auto.end;
                    // Merge overlaps so one Undo covers one continuous skip.
                    for (const i of valid) if (i.mode === "skip" && i.start <= end) end = Math.max(end,i.end);
                    jump(auto,end);
                    return;
                }
                const manual = valid.find(i => i.mode === "mark" && contains(i,time));
                if (manual) show(manual,manual);
                else if (prompt && prompt !== "undo") close();
            }
            const refresh = () => { paint(); tick(); };
            // An empty source cannot inherit the prior clock. Keep only the
            // mount watcher for a replacement media node on the same URL.
            const emptied = () => { retired = true; last = null; ended(); paint(); };
            const ended = () => { release(); close(); };
            const events = {timeupdate:tick, seeked:tick, loadedmetadata:refresh, durationchange:refresh, volumechange:changed, ended, emptied};
            for (const [name,fn] of Object.entries(events)) video.addEventListener(name,fn);
            const classes = new MutationObserver(refresh);
            if (player) classes.observe(player,{attributes:true,attributeFilter:["class"]});
            const container = video.closest("ytd-watch-flexy,ytd-reel-video-renderer");
            if (container) classes.observe(container,{attributes:true,attributeFilter:["video-id"]});
            return {refresh, roots:() => [video,host,...layers],
                missing:() => host === player || !host?.isConnected || layers.some(n => !n.isConnected) || (prompt && !panel?.isConnected), destroy(){
                for (const [name,fn] of Object.entries(events)) video.removeEventListener(name,fn);
                classes.disconnect();
                delete state.undoSegment;
                release(); close();
                button?.removeEventListener("click",click);
                button?.removeEventListener("blur",close);
                panel?.remove();
                for (const n of layers) n.remove();
            }};
        });
        return "Player active. Colored markers show categories. Skip a marked range or undo in the player.";
    }
    // @for *
    function perform(op) {
        switch (op.op) {
    // @for panel
        case "panel": return applyPanel(op.settings);
    // @for night
        case "night": return night(op.mode, op.tone, op.hours, op.size);
    // @for duration
        case "duration": {
            const video=mainVideo();
            return video && !document.querySelector(".ad-showing") && Number.isFinite(video.duration) ?
                {notice:"Video duration checked.",duration:video.duration} :
                {notice:"Start a recorded video first.",duration:null};
        }
    // @for rating
        case "rating": return rating(op);
    // @for consent
        case "consent": return consent(op.mode);
    // @for readLevel
        case "readLevel": {
            if (!href) return {level:null};
            const media = document.querySelector("video,audio");
            // Do not infer a different document's gain. Never construct or
            // resume an AudioContext for a read-only popup.
            if (!media) return {level:null};
            const factor=globalThis.__enzimMixer?.routes?.get(media)?.amp?.gain?.value ?? 1;
            return {level:Math.max(0,Math.min(600, Math.round(100*media.volume*factor)))};
        }
    // @for gain
        case "gain": {
            if (op.mode === "keys") return gainKeys();
            if (op.delta === 5 || op.delta === -5) {
                const previous = state.currentLevel ?? Math.round((document.querySelector("video,audio")?.volume ?? 1)*100);
                return gain(Math.max(0,Math.min(previous > 100 ? 600 : 100,previous+op.delta)));
            }
            return gain(op.percent);
        }
    // @for level
        case "level": {
            if (!Number.isInteger(op.percent) || op.percent < 0 || op.percent > 100) return "Unsupported default.";
            const applied = new Map();
            const apply = media => {
                if (!(media instanceof HTMLMediaElement) || applied.size >= 32 || applied.has(media)) return;
                applied.set(media, media.volume);
                media.volume = op.percent / 100;
            };
            const onReady = e => apply(e.target);
            state.remove("level");
            for (const media of document.querySelectorAll("video,audio")) apply(media);
            document.addEventListener("loadedmetadata", onReady, true);
            state.set("level", () => {
                document.removeEventListener("loadedmetadata", onReady, true);
                for (const [media, volume] of applied) media.volume = volume;
            });
            return "Saved level applied.";
        }
    // @for recipe
        case "recipe": return recipe(op.recipe, op.locate === true);
    // @for playback
        case "playback": return playback(op.mode, op.percent);
    // @for segments
        case "segments": return segments(op);
    // @for transfer transferStatus cancelTransfer
        case "transfer": case "transferStatus": case "cancelTransfer":
            return mediaTool && href ? mediaTool(op,state,discover,href,origin) : "Manual review required.";
    // @for images media
        case "images": case "media": return discover(op.op === "images");
    // @for reset
        case "reset": state.dispose(); return { notice:"Page changes cleared.", appliedLevel:null };
    // @for *
        default: return "Unknown action.";
        }
    }
    let result;
    for (const operation of operations) {
        try { result = perform(operation); }
        catch { result = "This page does not support that action."; }
    }
    return typeof result === "string" ? { notice: result } : result;
}
