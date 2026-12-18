// Optional test dependency: jsdom 26.1.0, installed outside the application.
// No network or browser session: resources are disabled and scripts do not run.
"use strict";
const { test } = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { JSDOM, VirtualConsole } = require("jsdom");
const source = fs.readFileSync(path.join(__dirname, "../src/extensions/action.js"), "utf8");
const media = fs.readFileSync(path.join(__dirname, "../src/extensions/media.js"),"utf8");
const address = "https://www.youtube.com/watch?v=abc_123-X9Z";
function fixture(t, body = "") {
    const issues = [], virtualConsole = new VirtualConsole();
    virtualConsole.on("jsdomError", error => issues.push(error.message));
    const dom = new JSDOM("<!doctype html><body>" + body, {
        url: address, runScripts: "outside-only", pretendToBeVisual: true, virtualConsole
    });
    const w = dom.window;
    // jsdom.close() destroys browser globals without the pagehide event.
    // Send it first, then drain observer callbacks and fail on async errors.
    t.after(async () => {
        w.dispatchEvent(new w.Event("pagehide"));
        assert.equal(w.__enzimTool, undefined);
        w.close();
        await new Promise(resolve => setImmediate(resolve));
        assert.deepEqual(issues, []);
    });
    // Application code has no network capability in these tests.
    w.fetch = w.XMLHttpRequest = () => { throw Error("No network in page tools"); };
    const run = (op, scope = {}) => {
        const request = { origin: w.location.origin, href: address, operations: [op], ...scope };
        // Same trusted source + data-only invocation as extensions::tools::script.
        const addon = ["transfer","transferStatus","cancelTransfer"].includes(op.op) && request.href ? ",("+media+")" : "";
        const [header,...sections]=source.split("\n    // @for ");
        const subset = header+sections.map(block=>{
            const i=block.indexOf("\n");
            const names=block.slice(0,i).split(/\s+/);
            return names.includes("*") || request.operations.some(a=>names.includes(a.op) || (a.op==="consent" && request.href && names.includes("consent.once"))) ? block.slice(i) : "";
        }).join("");
        return w.eval("(" + subset + ")(" + JSON.stringify(request) + addon + ")");
    };
    return { w, d: w.document, run };
}
test("wrong origin, changed URL and detached controllers are inert", t => {
    const {w,d,run}=fixture(t);
    const op = {op:"night",mode:"warm"};
    assert.match(run(op,{origin:"https://other.example"}).notice,/changed/);
    assert.match(run(op,{href:address+"&list=x"}).notice,/changed/);
    assert.equal(d.querySelectorAll("style").length,0);
    run(op,{href:null});
    assert.equal(d.querySelectorAll("style").length,1);
    w.dispatchEvent(new w.Event("pagehide"));
    assert.equal(d.querySelectorAll("style").length,0);
    assert.equal(w.__enzimTool,undefined);
});
test("dark presets replace each other, not page styles; clear and revoke restore", t => {
    const {d,run}=fixture(t,"<style>main{padding:1px}</style><main><img></main>");
    for (const mode of ["ink","warm","dim","contrast","invert","system"]) {
        assert.match(run({op:"night",mode}).notice,/applied/);
        assert.equal(d.querySelectorAll("style").length,2);
    }
    run({op:"night",mode:"off"});
    assert.equal(d.querySelectorAll("style").length,1);
    assert.equal(d.querySelector("style").textContent,"main{padding:1px}");
});
test("display recipes use data-only constrained selectors and avoid forms",t=>{
    const {d,run}=fixture(t,"<aside>sidebar</aside><form><input type=password></form>");
    const recipe={name:"Focus",steps:[{hide:"aside"},{wrap:"pre"},{highlight:".notice"}]};
    run({op:"recipe",recipe});
    const css=d.querySelector("style").textContent;
    assert.match(css,/:not\(:has\(input/);
    assert.ok(css.includes("pre:not")&&css.includes("white-space:pre-wrap"));
    assert.match(run({op:"recipe",recipe:{...recipe,steps:[{hide:"x{color:red}"}]}}).notice,/rejected/);
    assert.equal(d.querySelectorAll("style").length,1);
    run({op:"reset"});
    assert.equal(d.querySelectorAll("style").length,0);
});
test("recognizes four CMPs and only chooses the requested visible button",t=>{
    for(const [container,yes,no] of [
        ["onetrust-banner-sdk","onetrust-accept-btn-handler","onetrust-reject-all-handler"],
        ["CybotCookiebotDialog","CybotCookiebotDialogBodyLevelButtonLevelOptinAllowAll","CybotCookiebotDialogBodyButtonDecline"],
        ["didomi-host","didomi-notice-agree-button","didomi-notice-disagree-button"],
        ["iubenda-cs-banner","iubenda-cs-accept-btn","iubenda-cs-reject-btn"]
    ]){
        const {d,run}=fixture(t,'<div id="'+container+'"><button id="'+yes+'" class="'+yes+'">Accept</button><button id="'+no+'" class="'+no+'">Reject</button></div><button>Accept</button>');
        const seen=[];
        for(const b of d.querySelectorAll("button")){
            b.style.opacity="1";
            b.getClientRects=()=>[{}];
            b.addEventListener("click",()=>seen.push(b.id));
        }
        simulateLayout(d);
        run({op:"consent",mode:"reject"});
        run({op:"consent",mode:"accept"},{href:null});
        assert.deepEqual(seen,[no,yes]);
    }
});
test("no generic, hidden, form-associated or credential-banner clicks", t=>{
    const id="onetrust-accept-btn-handler";
    for(const markup of ['<button>Accept all</button>', '<div id="onetrust-banner-sdk"><button hidden id="'+id+'"></button></div>', '<form id="onetrust-banner-sdk"><button id="'+id+'"></button></form>', '<div id="onetrust-banner-sdk"><input type=password><button id="'+id+'"></button></div>']){
        const {d,run}=fixture(t,markup);
        const b=d.querySelector("button");
        b.style.opacity="1"; b.getClientRects=()=>[{}]; let clicked=false;
        b.onclick=()=>{clicked=true};
        run({op:"consent",mode:"accept"});
        run({op:"consent",mode:"stop"});
        assert.equal(clicked,false);
    }
});
test("image review deduplicates and omits credentials, queries and fragments",t=>{
    const {run}=fixture(t,'<img src="https://cdn.example.org/a.jpg"><img src="https://cdn.example.org/a.jpg"><img src="/private.png?token=redacted"><img src="https://x@example.org/secret.png"><img src="data:image/png;base64,AA"><img src="/logo.svg#x">');
    assert.deepEqual(Array.from(run({op:"images"}).urls),["https://cdn.example.org/a.jpg"]);
});
test("media discovery rejects DRM elements, srcObject, cross-origin playlists, blobs and signed URLs",t=>{
    const {d,run}=fixture(t,'<video src="/show.mp4"></video><video src="blob:https://example.org/a"></video><video data-drm src="/restricted.mp4"></video><video src="/private.mp4"></video><audio src="https://other.example.org/stream.M3U8"></audio><audio><source src="/track.ogg"></audio><a download href="/movie.mp4?token=secret"></a>');
    Object.defineProperty(d.querySelectorAll("video")[3],"mediaKeys",{value:{}});
    assert.deepEqual(Array.from(run({op:"media"}).urls),["https://www.youtube.com/show.mp4","https://www.youtube.com/track.ogg"]);
});
test("YouTube media and layout controls act on the main player",t=>{
    const {d,run}=fixture(t,'<video></video><video class="html5-main-video"></video>');
    const v=d.querySelector(".html5-main-video");
    const play=mode=>run({op:"playback",mode});
    play("speed150"); assert.equal(v.playbackRate,1.5);
    assert.equal(d.querySelector("video").playbackRate,1);
    play("loop"); assert.equal(v.loop,true);
    play("later"); assert.equal(v.currentTime,10);
    play("earlier"); assert.equal(v.currentTime,0);
    play("focus"); assert.ok(d.querySelector("style").textContent.includes("#secondary"));
    play("focus"); assert.equal(d.querySelector("style"),null);
    run({op:"reset"});assert.equal(v.playbackRate,1);
});
test("skip ranges wait for the media clock, undo pauses, navigation detaches",t=>{
    const {w,d,run}=fixture(t,"<video></video>");
    const v=d.querySelector("video"); Object.defineProperty(v,"duration",{value:100});
    const arm=()=>run({op:"segments",ranges:[[5,12],[30,40],[70,110]]});
    const at=n=>{v.currentTime=n;v.dispatchEvent(new w.Event("timeupdate"));return v.currentTime};
    arm(); assert.equal(at(3),3);assert.equal(at(6),12);
    run({op:"segments",mode:"undo"});assert.equal(v.currentTime,6);assert.equal(at(8),8);
    arm();assert.equal(at(31),40);assert.equal(at(91),91);
    w.history.pushState({},"","/watch?v=ZZZZZZZZZZZ");assert.equal(at(6),6);
});
test("per-document attenuation is isolated and reset restores original volume",t=>{
    const a=fixture(t,"<video></video><audio></audio>"), b=fixture(t,"<video></video>");
    a.d.querySelector("video").volume=.83;
    a.run({op:"gain",percent:50});
    assert.equal(a.d.querySelector("video").volume,.5);
    assert.equal(a.d.querySelector("audio").volume,.5);
    assert.equal(b.d.querySelector("video").volume,1);
    a.run({op:"reset"});assert.equal(a.d.querySelector("video").volume,.83);
});
test("gain stages reuse one route, skip cross-origin audio and restore unity",t=>{
    const {w,d,run}=fixture(t,'<video src="/test.mp4"></video><audio src="https://other.example.org/test.ogg"></audio>');
    const gains=[];let routes=0;
    w.AudioContext=class{
        state="running";
        createGain(){const gain={value:1};gains.push(gain);return {gain,connect(){}}}
        createMediaElementSource(){routes++;return {connect(){}}}
    };
    assert.match(run({op:"gain",percent:200}).notice,/1 of 2/);
    assert.equal(gains[0].value,2);
    run({op:"gain",percent:600});assert.equal(routes,1);assert.equal(gains[0].value,6);
    run({op:"reset"});assert.equal(gains[0].value,1);assert.equal(d.querySelector("audio").volume,1);
});

test("no title badge on missing native dislike controls, and skip track expires at navigation",t=>{
    const {w,d,run}=fixture(t,'<div id="movie_player"><video></video></div><div id="above-the-fold"><div id="title"></div></div>');
    Object.defineProperty(d.querySelector("video"),"duration",{value:200});
    run({op:"rating",likes:900,dislikes:15});
    assert.equal(d.querySelector('[role="note"]'),null);
    run({op:"segments",ranges:[[20,30],[160,180]]});
    assert.equal(d.querySelectorAll('#movie_player [role="img"] span').length,2);
    d.dispatchEvent(new w.Event("yt-navigate-start"));
    assert.equal(d.querySelector('[role="note"], #movie_player [role="img"]'),null);
});
test("A–B looping is independent of whole-video loop, and reset detaches both", t=>{
    const {w,d,run}=fixture(t,"<video></video>");const v=d.querySelector("video");
    const play=mode=>run({op:"playback",mode});
    v.currentTime=15;play("abStart");v.currentTime=27;play("abEnd");
    assert.equal(v.currentTime,15);
    v.currentTime=28;v.dispatchEvent(new w.Event("timeupdate"));assert.equal(v.currentTime,15);
    play("loop");assert.equal(v.loop,true);
    run({op:"reset"});assert.equal(v.loop,false);
    v.currentTime=30;v.dispatchEvent(new w.Event("timeupdate"));assert.equal(v.currentTime,30);
});
test("custom dark settings affect brightness, contrast, warmth and text",t=>{
    const {d,run}=fixture(t);
    run({op:"night",mode:"custom",tone:[87,110,15,125]});
    const css=d.querySelector("style").textContent;
    for(const text of ["brightness(87%)","contrast(110%)","sepia(15%)","font-size:125%"]) assert.ok(css.includes(text));
});

test("safe saved volume, late media, manual override and reset restore originals", t=>{
    const {w,d,run}=fixture(t,"<video></video>");
    const v=d.querySelector("video");
    v.volume=.9;
    run({op:"level",percent:50});
    assert.equal(v.volume,.5);
    const audio=d.body.appendChild(d.createElement("audio"));
    audio.dispatchEvent(new w.Event("loadedmetadata"));
    assert.equal(audio.volume,.5);
    run({op:"gain",percent:20});
    assert.equal(v.volume,.2);
    run({op:"reset"});
    assert.equal(v.volume,.9);
    assert.equal(audio.volume,1);
});

test("dynamic colors adapt to new content, preserve media and restore inline priorities",async t=>{
    const {w,d,run}=fixture(t,'<main style="background-color:white;color:rgb(10,10,10)!important"><img style="background-color:white"><form><p style="color:black">Keep</p></form></main>');
    const main=d.querySelector("main");
    run({op:"night",mode:"dynamic"});
    const p=d.createElement("p");p.style.color="black";main.appendChild(p);
    await new Promise(resolve=>w.setTimeout(resolve,70));
    assert.notEqual(main.style.backgroundColor,"white");assert.notEqual(p.style.color,"black");
    assert.equal(d.querySelector("form p").style.color,"black");assert.equal(d.querySelector("img").style.backgroundColor,"white");
    p.style.color="green";run({op:"night",mode:"off"});
    assert.equal(main.style.getPropertyPriority("color"),"important");
    assert.equal(main.style.backgroundColor,"white");assert.equal(p.style.color,"green");
});
test("local evening schedule transitions and stops",t=>{
    const {w,d,run}=fixture(t); let hour=17,tick;
    w.Date.prototype.getHours=()=>hour;
    w.setTimeout=f=>{tick=f;return 5};w.clearTimeout=id=>{assert.equal(id,5);tick=null};
    run({op:"night",mode:"evening"});assert.equal(d.querySelector("style"),null);
    hour=19;tick();assert.ok(d.querySelector("style"));
    hour=6;tick();assert.ok(d.querySelector("style"));
    hour=7;tick();assert.equal(d.querySelector("style"),null);
    run({op:"reset"});assert.equal(tick,null);
});
test("delayed open shadow CMP gets exactly one reviewed decision; ambiguous controls never activate",t=>{
    const {w,d,run}=fixture(t,'<div id="usercentrics-root"></div>');let tick,clicks=0;
    w.setInterval=f=>{tick=f;return 8};w.clearInterval=id=>{assert.equal(id,8);tick=null};
    run({op:"consent",mode:"reject"});
    const root=d.querySelector("div").attachShadow({mode:"open"});
    for(let i=0;i<2;++i){
        const b=root.appendChild(d.createElement("button"));
        b.dataset.testid="uc-deny-all-button";b.style.opacity=1;
        b.getClientRects=()=>[{}];b.onclick=()=>clicks++;
    }
    tick();assert.equal(clicks,0);
    root.lastChild.remove();tick();
    assert.equal(clicks,1);assert.equal(tick,null);
});
test("player keyboard guard, controls and preference cleanup",t=>{
    const {w,d,run}=fixture(t,'<video></video><input><div id="movie_player"><div class="ytp-chrome-controls"><button class="ytp-subtitles-button"></button></div></div>');
    let clicks=0, keys=null;
    const add=d.addEventListener.bind(d),remove=d.removeEventListener.bind(d);
    d.addEventListener=(type,fn,...args)=>{if(type==="keydown")keys=fn;add(type,fn,...args)};
    d.removeEventListener=(type,fn,...args)=>{if(type==="keydown"&&keys===fn)keys=null;remove(type,fn,...args)};
    const button=d.querySelector("button");button.getClientRects=()=>[{}];button.onclick=()=>clicks++;
    const v=d.querySelector("video");
    run({op:"playback",mode:"keys"});
    const e={isTrusted:true,altKey:true,shiftKey:true,code:"ArrowUp",preventDefault(){},composedPath:()=>[d.body,d]};
    keys({...e,isTrusted:false});keys({...e,composedPath:()=>[d.querySelector("input"),d]});
    assert.equal(v.playbackRate,1);
    keys(e);assert.equal(v.playbackRate,1.25);
    keys({...e,code:"KeyC"});assert.equal(clicks,1);
    run({op:"reset"});assert.equal(keys,null);
});
test("exact recipe paths and exclusions update after same-document navigation",t=>{
    const {w,d,run}=fixture(t,"<main></main>");
    const recipe={name:"Scoped",match:w.location.origin+"/wat*",exclude:[w.location.origin+"/watch/private*"],steps:[{mono:"main"},{space:"main"}]};
    run({op:"recipe",recipe});assert.ok(d.querySelector("style").textContent.includes("monospace"));
    const visit=path=>{w.history.pushState({},"",path);w.dispatchEvent(new w.PopStateEvent("popstate"))};
    visit("/watch/private/detail");assert.equal(d.querySelector("style"),null);
    visit("/watch");assert.ok(d.querySelector("style"));
    run({op:"reset"},{href:null});visit("/watch");assert.equal(d.querySelector("style"),null);
});

test("segment preferences distinguish timeline-only and automatic ranges",t=>{
    const {w,d,run}=fixture(t,'<div id="movie_player"><video></video></div>');
    const v=d.querySelector("video");
    Object.defineProperty(v,"duration",{value:80});
    assert.equal(run({op:"duration"}).duration,80);
    run({op:"segments",ranges:[[2,5]],marks:[[7,10]]});
    assert.equal(d.querySelectorAll('[role=img]').length,2);
    v.currentTime=3;v.dispatchEvent(new w.Event("timeupdate"));assert.equal(v.currentTime,5);
    v.currentTime=8;v.dispatchEvent(new w.Event("timeupdate"));assert.equal(v.currentTime,8);
    run({op:"segments",mode:"stop"});assert.equal(d.querySelectorAll('[role=img]').length,0);
});

function mediaFixture(t,source="/files/clip.m3u8") {
    const {w,d,run}=fixture(t,'<video src="'+source+'"></video>');
    const urls=[],downloads=[],blobs=[],revoked=[];
    const url=new URL(source,address).href;
    w.TextDecoder=TextDecoder;
    w.Blob=Blob;
    w.URL.createObjectURL=blob=>{blobs.push(blob);return "blob:https://www.youtube.com/synthetic";};
    w.URL.revokeObjectURL=u=>revoked.push(u);
    w.HTMLAnchorElement.prototype.click=function(){downloads.push(this.download)};
    const table=new Map();
    w.fetch=async (u,options)=>{
        urls.push([u,options]);
        const data=table.get(u);
        if(!data)throw Error("unexpected fixture request");
        if(typeof data==="function")return data(options);
        return {url:u,status:200,redirected:false,body:new ReadableStream({start(c){c.enqueue(data);c.close();}}),headers:new Headers()};
    };
    const prepare=()=>run({op:"transfer",url});
    const status=()=>run({op:"transferStatus"}).notice;
    const finish=async()=>{for(let i=0;i<15 && w.__enzimTool.transfer?.active;i++)await new Promise(r=>setImmediate(r));return status()};
    return {w,d,run,url,urls,downloads,blobs,revoked,table,prepare,status,finish};
}
test("finite clear TS playlist requests only sibling parts without credentials and cleans blob",async t=>{
    const f=mediaFixture(t);
    const part=i=>new URL("part"+i+".ts",f.url).href;
    f.table.set(f.url,Buffer.from("#EXTM3U\n#EXT-X-VERSION:3\n#EXTINF:4.2,\npart1.ts\n#EXTINF:3,\npart2.ts\n#EXT-X-ENDLIST"));
    for(let i=1;i<=2;++i){
        const bytes=Buffer.alloc(188);bytes[0]=0x47;bytes[3]=0x10;f.table.set(part(i),bytes);
    }
    assert.equal(f.urls.length,0);
    f.prepare();
    assert.match(await f.finish(),/Prepared video.ts/);
    assert.deepEqual(f.downloads,["video.ts"]);
    assert.equal(f.blobs[0].size,376);
    assert.deepEqual(f.urls.map(([u])=>u),[f.url,part(1),part(2)]);
    for(const [,o] of f.urls) {
        assert.equal(o.credentials,"omit");assert.equal(o.redirect,"error");assert.equal(o.mode,"same-origin");
        assert.equal(o.referrerPolicy,"no-referrer");
    }
    f.run({op:"reset"});assert.equal(f.revoked.length,1);
});
test("reject live, unsafe master, key, oversized, signed and cross-origin HLS before fetching parts",async t=>{
    for(const [entry,final] of [
        ["#EXTINF:3,\na.ts",false],
        ["#EXT-X-STREAM-INF:BANDWIDTH=200000\nhttps://other.example/other.m3u8",false],
        ['#EXT-X-KEY:METHOD=AES-128,URI="private"\n#EXTINF:4,\na.ts',true],
        ["#EXTINF:2100,\na.ts",true],
        ["#EXTINF:3,\na.ts?token=x",true],
        ["#EXTINF:3,\nhttps://other.example/a.ts",true],
        ["#EXTINF:3,\n../part.ts",true],
        ["#EXTINF:3,\na.ts\n#EXT-X-DISCONTINUITY",true],
    ]){
        const f=mediaFixture(t);
        f.table.set(f.url,Buffer.from("#EXTM3U\n"+entry+(final?"\n#EXT-X-ENDLIST":"")));
        f.prepare();assert.match(await f.finish(),/Could not/);
        assert.equal(f.urls.length,1);assert.equal(f.downloads.length,0);
    }
});
test("media cancellation aborts pending requests and never writes an encrypted packet",async t=>{
    const f=mediaFixture(t);
    f.table.set(f.url,({signal})=>new Promise((_,reject)=>signal.addEventListener("abort",()=>reject(Error("cancel")))));
    f.prepare();f.run({op:"cancelTransfer"});
    assert.equal(f.urls[0][1].signal.aborted,true);assert.match(await f.finish(),/cancelled/);
    const g=mediaFixture(t);
    g.table.set(g.url,Buffer.from("#EXTM3U\n#EXTINF:1,\na.ts\n#EXT-X-ENDLIST"));
    const bytes=Buffer.alloc(188);bytes[0]=0x47;bytes[3]=0xd0;
    g.table.set(new URL("a.ts",g.url).href,bytes);
    g.prepare();assert.match(await g.finish(),/Could not/);assert.equal(g.downloads.length,0);
});
test("MP3 frame validation, decoded PCM interleaving and WAV export",async t=>{
    const f=mediaFixture(t,"/music.mp3");
    const compressed=Buffer.alloc(417);compressed.set([0xff,0xfb,0x90,0]);
    f.table.set(f.url,compressed);
    let decoded=0;
    f.w.OfflineAudioContext=class{
        async decodeAudioData(bytes){
            assert.equal(bytes.byteLength,417);decoded++;
            return {length:2,numberOfChannels:2,sampleRate:44100,getChannelData:i=>i?[1,.5]:[-1,0]};
        }
    };
    f.prepare();assert.match(await f.finish(),/Prepared audio.wav/);
    const wave=Buffer.from(await f.blobs[0].arrayBuffer());
    assert.equal(wave.toString("ascii",0,4),"RIFF");assert.equal(wave.toString("ascii",8,12),"WAVE");
    assert.equal(wave.readUInt16LE(22),2);assert.equal(wave.readInt16LE(44),-32768);assert.equal(wave.readInt16LE(46),32767);
    f.table.set(f.url,Buffer.from("not audio"));
    f.prepare();assert.match(await f.finish(),/Could not/);assert.equal(decoded,1);assert.equal(f.downloads.length,1);
});
test("a transfer without native review or currently eligible source cannot fetch",async t=>{
    const f=mediaFixture(t);
    f.run({op:"transfer",url:f.url},{href:null});
    f.run({op:"transfer",url:"https://other.example/file.m3u8"});
    f.d.querySelector("video").setAttribute("data-drm","true");
    f.prepare();
    assert.equal(f.urls.length,0);
});

test("five point adjustments follow the actual page level and reset",t=>{
    const f=fixture(t,"<video></video>");
    const video=f.d.querySelector("video");video.volume=.6;
    f.run({op:"gain",delta:5});assert.equal(video.volume,.65);
    f.run({op:"gain",delta:-5});assert.equal(video.volume,.6);
    f.run({op:"gain",percent:2});f.run({op:"gain",delta:-5});assert.equal(video.volume,0);
    f.run({op:"reset"});assert.equal(video.volume,.6);
});

test("master HLS review fetches only the explicitly selected quality",async t=>{
    const f=mediaFixture(t);
    const child=new URL("sd/video.m3u8",f.url).href,part=new URL("part.ts",child).href;
    f.table.set(f.url,Buffer.from('#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-STREAM-INF:BANDWIDTH=200000,RESOLUTION=640x360,CODECS="avc1.42,mp4a.40"\nsd/video.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=1280x720\nhd/video.m3u8\n'));
    f.table.set(child,Buffer.from("#EXTM3U\n#EXTINF:3,\npart.ts\n#EXT-X-ENDLIST"));
    const bytes=Buffer.alloc(188);bytes[0]=0x47;bytes[3]=0x10;f.table.set(part,bytes);
    f.prepare();
    assert.match(await f.finish(),/Select one quality/);
    const choices=f.run({op:"transferStatus"});
    assert.deepEqual(Array.from(choices.variants),["640x360 · 200 kbps","1280x720 · 800 kbps"]);
    assert.equal(choices.source,f.url);assert.equal(f.urls.length,1);assert.equal(f.downloads.length,0);
    f.run({op:"transfer",url:f.url,variant:4});assert.equal(f.urls.length,1);
    f.run({op:"transfer",url:f.url,variant:0});
    assert.match(await f.finish(),/Prepared/);
    assert.deepEqual(f.urls.map(([u])=>u),[f.url,child,part]);
});
test("master reviews reject keys, alternate tracks, navigation, stale choices and nesting",async t=>{
    for(const text of [
        '#EXT-X-SESSION-KEY:METHOD=AES-128,URI="not-requested"\n#EXT-X-STREAM-INF:BANDWIDTH=1\nok.m3u8',
        '#EXT-X-STREAM-INF:BANDWIDTH=2,AUDIO="foreign"\nok.m3u8',
        '#EXT-X-STREAM-INF:BANDWIDTH=2\n../../ok.m3u8',
        '#EXT-X-STREAM-INF:BANDWIDTH=2\nok.m3u8?secret',
        '#EXT-X-STREAM-INF:BANDWIDTH=2\nclip.m3u8'
    ]){
        const f=mediaFixture(t);f.table.set(f.url,Buffer.from("#EXTM3U\n"+text));f.prepare();
        assert.match(await f.finish(),/Could not/);assert.equal(f.urls.length,1);
    }
    const f=mediaFixture(t);
    f.table.set(f.url,Buffer.from("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=2\nnested.m3u8"));
    f.table.set(new URL("nested.m3u8",f.url).href,Buffer.from("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=2\nthird.m3u8"));
    f.prepare();await f.finish();
    f.run({op:"transfer",url:f.url,variant:0});
    assert.match(await f.finish(),/Could not/);assert.equal(f.urls.length,2);
    f.prepare();await f.finish();f.run({op:"cancelTransfer"});
    f.run({op:"transfer",url:f.url,variant:0});assert.equal(f.urls.length,3);
    f.w.history.pushState({},"","/changed");
    assert.match(f.run({op:"transfer",url:f.url,variant:0}).notice,/changed/);
});
test("idle display rules wait for load and revocation cancels the queued style",t=>{
    const {w,d,run}=fixture(t,"<aside></aside>");
    Object.defineProperty(d,"readyState",{value:"loading",configurable:true});
    const recipe={name:"Quiet",match:w.location.origin+"/*",idle:true,steps:[{hide:"aside"}]};
    run({op:"recipe",recipe});assert.equal(d.querySelector("style"),null);
    run({op:"reset"});w.dispatchEvent(new w.Event("load"));assert.equal(d.querySelector("style"),null);
    run({op:"recipe",recipe});w.dispatchEvent(new w.Event("load"));assert.ok(d.querySelector("style"));
    run({op:"reset"});assert.equal(d.querySelector("style"),null);
});

test("custom schedule covers daytime and overnight, rejects invalid hours and resets", t => {
    const {w,d,run}=fixture(t);
    let hour=8, tick=null;
    w.Date.prototype.getHours=()=>hour;
    w.setTimeout=(f,delay)=>{assert.ok(delay>0 && delay<=3600000);tick=f;return 7};
    w.clearTimeout=id=>{assert.equal(id,7);tick=null};
    const set = hours=>run({op:"night",mode:"schedule",hours});
    const at = n=>{hour=n;tick();return !!d.querySelector("style")};
    assert.match(set([9,17]).notice,/09:00 to 17:00/);
    assert.equal(at(8),false);assert.equal(at(9),true);assert.equal(at(16),true);assert.equal(at(17),false);
    assert.match(set([20,5]).notice,/20:00 to 05:00/);
    assert.equal(at(19),false);assert.equal(at(20),true);assert.equal(at(0),true);assert.equal(at(5),false);
    for(const bad of [[7,7],[24,4],[-3,0],["5",6],[1.5,2],null,{}]) assert.match(set(bad).notice,/Invalid/);
    assert.equal(at(23),true);
    run({op:"night",mode:"off"});assert.equal(tick,null);assert.equal(d.querySelector("style"),null);
});
test("segment mute yields to listener changes and only restores its own mute",t=>{
    const {w,d,run}=fixture(t,'<div id="movie_player"><video></video></div>');
    const v=d.querySelector("video");
    Object.defineProperty(v,"duration",{value:80});
    const arm=()=>run({op:"segments",ranges:[],mutes:[[4,10],[9,12],[50,95]]});
    const at=(n,event="timeupdate")=>{v.currentTime=n;v.dispatchEvent(new w.Event(event));return v.muted};
    arm();assert.equal(at(3),false);assert.equal(at(4),true);assert.equal(at(11),true);
    assert.equal(at(12),false);assert.equal(at(70),false);
    assert.equal(at(5,"seeked"),true);
    v.muted=false;v.dispatchEvent(new w.Event("volumechange"));
    assert.equal(at(7),false);assert.equal(at(13),false);
    v.muted=true;assert.equal(at(6),true);assert.equal(at(20),true);
    v.muted=false;assert.equal(at(4),true);run({op:"segments",mode:"stop"});
    assert.equal(v.muted,false);assert.equal(d.querySelectorAll('[role=img]').length,0);
    for (const [target,event] of [[d,"yt-navigate-start"],[v,"emptied"]]) {
        arm();assert.equal(at(8),true);
        target.dispatchEvent(new w.Event(event));assert.equal(v.muted,false);assert.equal(at(6),false);
    }
});
test("custom playback speed follows the main video, then restores its initial rate", t=>{
    const {w,d,run}=fixture(t,"<video></video>");
    const v=d.querySelector("video");
    v.playbackRate=1.1;
    run({op:"playback",mode:"speed185"});
    assert.equal(v.playbackRate,1.85);
    v.playbackRate=1; v.dispatchEvent(new w.Event("loadedmetadata"));
    assert.equal(v.playbackRate,1.85);
    run({op:"reset"});assert.equal(v.playbackRate,1.1);
});

test("banner inspection never clicks or schedules, and ambiguous or faded hosts stay inert",t=>{
    const {w,d,run}=fixture(t,'<div id="onetrust-banner-sdk"><button id="onetrust-accept-btn-handler">Accept</button></div><div id="didomi-host"><button id="didomi-notice-agree-button">Accept</button></div>');
    let clicks=0,waiting=0;
    w.setInterval=()=>++waiting;
    w.clearInterval=()=>--waiting;
    for(const b of d.querySelectorAll("button")){b.getClientRects=()=>[{}];b.onclick=()=>clicks++}
    assert.match(run({op:"consent",mode:"inspect"}).notice,/No unambiguous/);
    assert.equal(waiting,0);
    run({op:"consent",mode:"accept"});assert.equal(clicks,0);
    run({op:"consent",mode:"stop"});
    d.querySelector("#didomi-host").remove();
    const host=d.querySelector("div");
    host.style.opacity="0";
    assert.match(run({op:"consent",mode:"inspect"}).notice,/No unambiguous/);
    host.style.opacity="1";
    assert.match(run({op:"consent",mode:"inspect"}).notice,/Visible controls: accept/);
    assert.equal(clicks,0); assert.equal(waiting,0);
});
test("image poster and selected responsive source are reviewable, not signed variants",t=>{
    const {d,run}=fixture(t,'<img src="/original.jpg"><video poster="/cover.jpg"></video><video data-drm poster="/protected.jpg"></video><video poster="/a.png?private"></video>');
    Object.defineProperty(d.querySelector("img"),"currentSrc",{value:"https://cdn.example.org/wide.jpg"});
    assert.deepEqual(Array.from(run({op:"images"}).urls),["https://cdn.example.org/wide.jpg","https://www.youtube.com/original.jpg","https://www.youtube.com/cover.jpg"]);
});
test("plain media links are reviewed after playing files and remain bounded",t=>{
    const {run}=fixture(t,'<a href="/news.mp3">Public track</a><a href="/signed.mp3?private">Private</a><a href="/notes.txt">Notes</a><a href="/blocked.mp4" data-drm>Protected</a><video src="/first.webm"></video>'+Array.from({length:36},(_,i)=>'<a href="/track'+i+'.ogg"></a>').join(""));
    const urls=Array.from(run({op:"media"}).urls);
    assert.equal(urls.length,16);
    assert.deepEqual(urls.slice(0,3),["https://www.youtube.com/first.webm","https://www.youtube.com/news.mp3","https://www.youtube.com/track0.ogg"]);
});
test("recorded player movement clamps, refuses ads, and removes layout effects",t=>{
    const {d,run}=fixture(t,'<video></video>');
    const v=d.querySelector("video"); let pauses=0;
    Object.defineProperty(v,"duration",{value:10});v.pause=()=>pauses++;
    const play=mode=>run({op:"playback",mode});
    play("prevFrame");assert.equal(v.currentTime,0);
    play("frame");assert.equal(v.currentTime,1/30);
    v.currentTime=10;play("frame");assert.equal(v.currentTime,10);assert.equal(pauses,3);
    v.classList.add("ad-showing");play("restart");assert.equal(v.currentTime,10);
    v.classList.remove("ad-showing");play("restart");assert.equal(v.currentTime,0);
    play("mirror");play("related");assert.equal(d.querySelectorAll("style").length,2);
    run({op:"reset"});assert.equal(d.querySelectorAll("style").length,0);
});
test("reviewed segment seek suspends skipping and rejects invalid previews",t=>{
    const {d,w,run}=fixture(t,'<video></video>');
    const v=d.querySelector("video");Object.defineProperty(v,"duration",{value:50});
    const preview=range=>run({op:"segments",mode:"preview",range});
    run({op:"segments",ranges:[[1,10]]});
    for(const bounds of [[-1,4],[12,2],[1,60],["1",3],null]){
        assert.match(preview(bounds).notice,/Cannot preview/);
    }
    v.currentTime=1;v.dispatchEvent(new w.Event("timeupdate"));assert.equal(v.currentTime,10);
    v.classList.add("ad-showing");preview([1,4]);assert.equal(v.currentTime,10);
    v.classList.remove("ad-showing");preview([1,4]);
    v.dispatchEvent(new w.Event("timeupdate"));assert.equal(v.currentTime,1);
});
test("volume shortcuts require a trusted chord, exclude editors, stop at unity and revoke",t=>{
    const {d,run}=fixture(t,'<audio></audio><input type=password>');
    const v=d.querySelector("audio");
    let keys=null;const add=d.addEventListener.bind(d),remove=d.removeEventListener.bind(d);
    d.addEventListener=(type,fn,...args)=>{if(type==="keydown")keys=fn;add(type,fn,...args)};
    d.removeEventListener=(type,fn,...args)=>{if(type==="keydown"&&keys===fn)keys=null;remove(type,fn,...args)};
    run({op:"gain",mode:"keys"});
    const e={isTrusted:true,altKey:true,shiftKey:true,code:"Minus",preventDefault(){},composedPath:()=>[d.body,d]};
    for(const override of [{repeat:true},{isTrusted:false},{ctrlKey:true},{composedPath:()=>[d.querySelector("input"),d]}])keys({...e,...override});
    assert.equal(v.volume,1);keys(e);assert.equal(v.volume,.95);
    assert.equal(d.querySelector('[role=status]').textContent,"Volume · 95%");
    keys({...e,code:"Equal"});keys({...e,code:"Equal"});assert.equal(v.volume,1);
    keys(e);run({op:"reset"});assert.equal(keys,null);assert.equal(v.volume,1);
});
test("paper and grayscale are exclusive, reversible reading themes",t=>{
    const {d,run}=fixture(t,"<main>Reader</main>");
    run({op:"night",mode:"gray"});assert.match(d.querySelector("style").textContent,/grayscale/);
    run({op:"night",mode:"paper"});const css=d.querySelector("style").textContent;
    assert.match(css,/color-scheme: light/);assert.doesNotMatch(css,/grayscale/);
    run({op:"night",mode:"off"});assert.equal(d.querySelector("style"),null);
});

test("package-authored controls use fixed units and clear exactly their styles on a new document",t=>{
    const {w,d,run}=fixture(t,"<main><article><p>Chapter one</p></article><aside>Related</aside></main><form><input type=password></form>");
    const settings=[
        ["textSize","p",132],["measure","article",60],["lineHeight","p",150],
        ["hide","aside",1],["wrap","pre",0],["letterSpacing","p",5]
    ].map(([effect,selector,value])=>({binding:{effect,selector},value}));
    assert.match(run({op:"panel",settings},{href:null}).notice,/applied/);
    const css=d.querySelector("style").textContent;
    for(const text of ["font-size:132%","max-width:60ch","line-height:150%","display:none","letter-spacing:0.05em","[role=dialog]","form *"]) assert.ok(css.includes(text),text);
    assert.ok(!css.includes("pre-wrap"));
    settings[0].value=139;
    run({op:"panel",settings});
    assert.equal(d.querySelectorAll("style").length,1);
    assert.ok(d.querySelector("style").textContent.includes("139%"));
    w.dispatchEvent(new w.Event("pagehide"));
    assert.equal(d.querySelectorAll("style").length,0);
});
test("panel actions reject unsafe ranges, foreign data, selectors and invalidated documents before touching styles",t=>{
    const {d,run}=fixture(t,"<p>Page</p>");
    const setting=(effect,selector,value)=>({binding:{effect,selector},value});
    const good=setting("hide","aside",1);
    for(const bad of [setting("textSize","p",181),setting("measure","p",35),setting("lineHeight","p",109),
        setting("letterSpacing","p",-1),setting("hide","p",2),setting("wrap","p",true),
        setting("hide","form",1),setting("hide","aside,.form",1),setting("toString","aside",1),null,{}]) {
        assert.match(run({op:"panel",settings:[good,bad]}).notice,/rejected/);
    }
    assert.match(run({op:"panel",settings:Array(7).fill(good)}).notice,/rejected/);
    assert.match(run({op:"panel",settings:[good]},{href:address+"&next=1"}).notice,/changed/);
    assert.equal(d.querySelector("style"),null);
});
test("recorded-video percentage seek requires finite duration, a current tab and an integer percentage",t=>{
    const {d,run}=fixture(t,"<video></video>");
    const v=d.querySelector("video");
    let duration=240;
    Object.defineProperty(v,"duration",{get:()=>duration});
    const move=percent=>run({op:"playback",mode:"position",percent});
    move(37);assert.equal(v.currentTime,88.8);
    for(const n of [-1,1.3,101,"50"])move(n);
    duration=Infinity;move(40);duration=240;
    d.body.classList.add("ad-showing");move(50);
    assert.equal(v.currentTime,88.8);
    d.body.classList.remove("ad-showing");move(0);assert.equal(v.currentTime,0);
});
test("volume nudges reflect the applied level without silently entering boost",t=>{
    const {d,run}=fixture(t,'<audio src="https://cdn.example/clip.mp3"></audio>');
    const a=d.querySelector("audio");
    a.volume=.98;
    assert.equal(run({op:"gain",delta:5}).appliedLevel,100);
    assert.equal(run({op:"gain",delta:-5}).appliedLevel,95);
    assert.equal(a.volume,.95);
    assert.equal(run({op:"reset"}).appliedLevel,null);
    assert.equal(a.volume,.98);
});
test("automatic theme removes the old treatment before preserving a dark page",t=>{
    const {d,run}=fixture(t,"<main>Reader</main>");
    d.body.style.backgroundColor="rgb(24, 28, 33)";
    run({op:"night",mode:"ink"});
    assert.match(run({op:"night",mode:"auto"}).notice,/Already dark/);
    assert.equal(d.querySelector("style"),null);
    d.body.style.backgroundColor="rgb(244, 246, 248)";
    assert.match(run({op:"night",mode:"auto"}).notice,/dynamic/);
    assert.ok(d.querySelector("style"));
    run({op:"reset"});assert.equal(d.querySelector("style"),null);
});
test("consent inspection stops a delayed choice, names only a known manager and never clicks",t=>{
    const {w,d,run}=fixture(t,'<div id="onetrust-banner-sdk"></div>');
    let click=0,waiting;
    w.setInterval=f=>{waiting=f;return 5;};
    w.clearInterval=()=>{waiting=null;};
    run({op:"consent",mode:"accept"});assert.ok(waiting);
    const b=d.createElement("button");b.id="onetrust-accept-btn-handler";b.onclick=()=>click++;
    b.getClientRects=()=>[{}];d.body.firstChild.append(b);
    assert.match(run({op:"consent",mode:"inspect"}).notice,/OneTrust · Visible controls: accept/);
    assert.equal(waiting,null);assert.equal(click,0);
});
test("subtitle discovery ignores protected parents, private queries and unsupported tracks",t=>{
    const {d,run}=fixture(t,'<video src="/v.mp4"><track kind="subtitles" src="/sub.vtt"><track kind="captions" src="/cc.vtt"><track kind="metadata" src="/meta.vtt"><track kind="subtitles" src="/extra.vtt?key=1"></video><video data-drm><track kind="captions" src="/encrypted.vtt"></video>');
    const list=()=>Array.from(run({op:"media"}).urls).map(u=>new URL(u).pathname);
    assert.deepEqual(list(),["/v.mp4","/sub.vtt","/cc.vtt"]);
    Object.defineProperty(d.querySelector("video"),"mediaKeys",{value:{}});
    assert.deepEqual(list(),[]);
});
test("fragmented MP4 rejects missing or repeated maps, alternate hosts, ranges and mixed formats before media requests",async t=>{
    const map='#EXT-X-MAP:URI="init.mp4"';
    for(const line of ["#EXTINF:1,\npart.m4s",map+"\n"+map+"\n#EXTINF:1,\npart.m4s",
        map+"\n#EXTINF:1,\npart.ts",map+"\n#EXTINF:1,\npart.m4s\n#EXTINF:1,\npart.ts",
        '#EXT-X-MAP:URI="https://elsewhere.test/init.mp4"\n#EXTINF:1,\npart.m4s',
        map+',BYTERANGE="200@0"\n#EXTINF:1,\npart.m4s',map+"\n#EXTINF:1,\npart.m4s?sig=0"]){
        const f=mediaFixture(t);
        f.table.set(f.url,Buffer.from("#EXTM3U\n"+line+"\n#EXT-X-ENDLIST"));
        f.prepare();assert.match(await f.finish(),/Could not/);
        assert.equal(f.urls.length,1);assert.equal(f.downloads.length,0);
    }
});
test("fragmented MP4 rejects incomplete boxes, protected sample descriptions, and broken fragments",async t=>{
    const box=(type,body="")=>{
        const b=Buffer.alloc(8+body.length);b.writeUInt32BE(b.length);b.write(type,4);b.write(body,8);return b;
    };
    for(const [suffix,broken] of [["sinf",false],["encv",false],["pssh",false],["senc",false],["",true],["",false]]){
        const f=mediaFixture(t);
        f.table.set(f.url,Buffer.from('#EXTM3U\n#EXT-X-MAP:URI="init.mp4"\n#EXTINF:1,\npart.m4s\n#EXT-X-ENDLIST'));
        const init=Buffer.concat([box("ftyp"),box("moov","mvextrak"+suffix)]);
        f.table.set(new URL("init.mp4",f.url).href,broken?init.subarray(0,init.length-1):init);
        f.table.set(new URL("part.m4s",f.url).href,Buffer.concat([box("moof","traf"),box("mdat")]));
        f.prepare();assert.match(await f.finish(),/Could not/);
        assert.equal(f.urls.length,suffix||broken?2:3);assert.equal(f.downloads.length,0);
    }
});

// Production, operation-sized hooks on a synthetic, network-disabled YouTube
// layout. jsdom cannot create a trusted click: capture the real listener and
// pass a test gesture only after proving .click() is rejected.
const playerFixture='<ytd-watch-flexy video-id="abc_123-X9Z"><div class="html5-video-player" id="movie_player"><video class="html5-main-video"></video><div class="ytp-chrome-bottom"><div class="ytp-progress-bar-container"><div class="ytp-progress-bar" role="slider"></div></div><div class="ytp-chrome-controls"><div class="ytp-left-controls"></div></div></div></div></ytd-watch-flexy>';
const reviewed={op:"segments",ranges:[[5,12],[11,16]],marks:[[30,37]],mutes:[[41,46]],tags:{skip:["sponsor","selfpromo"],mark:["intro"],mute:["interaction"]}};
function player(t){
    const f=fixture(t,playerFixture),{d,w}=f;
    const handlers=new Map(), listeners=w.EventTarget.prototype, add=listeners.addEventListener, remove=listeners.removeEventListener;
    listeners.addEventListener=function(name,handler,...args){
        if(name==="click"&&this instanceof w.HTMLButtonElement) handlers.set(this,handler);
        return add.call(this,name,handler,...args);
    };
    listeners.removeEventListener=function(name,handler,...args){
        if(name==="click"&&handlers.get(this)===handler) handlers.delete(this);
        return remove.call(this,name,handler,...args);
    };
    const video=d.querySelector("video");
    Object.defineProperty(video,"duration",{value:100,configurable:true});
    const press=(button,shiftKey=false)=>handlers.get(button)({isTrusted:true,shiftKey,preventDefault(){},stopPropagation(){}});
    const move=(n,v=video,event="timeupdate")=>{v.currentTime=n;v.dispatchEvent(new w.Event(event));return v.currentTime;};
    return {...f,video,press,move,handlers};
}
test("player timeline paints reviewed, category-labelled non-intercepting ranges and merges overlaps",t=>{
    const {d,run,move,video,press,handlers}=player(t);
    const second=player(t);
    run(reviewed);
    const bar=d.querySelector(".ytp-progress-bar");
    assert.equal(bar.querySelectorAll("[role=img]").length,3);
    const layers=Array.from(bar.querySelectorAll("[role=img]"),el=>({mode:el.dataset.enzimTrack,label:el.getAttribute("aria-label"),markers:Array.from(el.children,n=>({category:n.dataset.category,left:n.style.left,width:n.style.width,color:n.style.background}))}));
    assert.deepEqual(layers.flatMap(l=>l.markers.map(m=>m.category)),["sponsor","selfpromo","intro","interaction"]);
    assert.equal(layers[0].markers[0].left,"5%");
    assert.equal(Number.parseFloat(layers[0].markers[0].width).toFixed(2),"7.00");
    assert.ok([...bar.querySelectorAll("[role=img],span")].every(e=>e.style.pointerEvents==="none"));
    assert.equal(second.move(7),7);
    assert.equal(move(6),16);
    const panel=d.querySelector('[aria-label="SkipSponsor"]'),button=panel.querySelector("button");
    const view=()=>({time:video.currentTime,text:panel.querySelector("[role=status]").textContent,action:button.textContent,label:button.getAttribute("aria-label")});
    const automatic=view();
    assert.match(automatic.label,/Undo skip: Sponsor/);
    button.click();assert.equal(video.currentTime,16);
    press(button);assert.equal(video.currentTime,6);assert.ok(panel.hidden);
    assert.equal(move(7),7);assert.equal(move(13),13);assert.equal(move(23),23);
    assert.equal(move(6),16);assert.equal(move(32),32);
    const marked=view();
    assert.match(marked.label,/Skip once: Intro/);
    press(button);assert.equal(video.currentTime,37);
    const manual=view();
    if (process.env.ENZIM_PLAYER_EVIDENCE) fs.writeFileSync(process.env.ENZIM_PLAYER_EVIDENCE,JSON.stringify({fixture:"Offline DOM; simulated trusted listener",duration:100,layers,automatic,marked,manual},null,2));
    assert.equal(move(42),42);assert.equal(video.muted,true);
    run({op:"reset"});assert.equal(handlers.size,0);
    assert.equal(video.muted,false);assert.equal(bar.children.length,0);
    assert.ok(!panel.isConnected);assert.equal(move(6),6);
});
test("player adapters follow late bars, rebuilt controls and video replacement; revocation leaves no live hooks",async t=>{
    const {d,w,video,move,run,handlers}=player(t);
    const old=d.querySelector("#movie_player");
    const bar=d.querySelector(".ytp-progress-bar");bar.parentElement.remove();
    run(reviewed);
    assert.equal(old.querySelectorAll("[data-enzim-track]").length,3);
    old.append(bar);
    await new Promise(resolve=>setTimeout(resolve,95));
    assert.equal(bar.querySelectorAll("[data-enzim-track]").length,3);
    move(42);assert.ok(video.muted);
    video.dispatchEvent(new w.Event("emptied"));assert.equal(video.muted,false);
    const next=old.cloneNode(false);next.innerHTML='<video class="html5-main-video"></video><div class="ypcs-scrub-slider-slot ytu-player-controls"></div>';
    const current=next.firstChild;
    Object.defineProperty(current,"duration",{value:100});
    old.replaceWith(next);
    await new Promise(resolve=>setTimeout(resolve,95));
    assert.equal(move(7,video),7);assert.equal(video.muted,false);assert.equal(old.querySelectorAll("[role=img]").length,0);
    assert.equal(next.querySelectorAll(".ypcs-scrub-slider-slot [role=img]").length,3);
    assert.equal(move(7,current),16);
    d.dispatchEvent(new w.Event("yt-navigate-start"));
    assert.equal(move(6,current),6);assert.equal(handlers.size,0);
    next.innerHTML=old.innerHTML;
    await new Promise(resolve=>setTimeout(resolve,85));
    assert.equal(d.querySelectorAll("[data-enzim-track]").length,0);
});
test("player clock rejects ads, stale IDs, out-of-bounds seeks, buffering and cross-video SPA navigation",async t=>{
    const {d,w,video,move,run}=player(t);
    run(reviewed);
    const p=d.getElementById("movie_player");
    p.classList.add("ad-showing");assert.equal(move(6),6);assert.equal(d.querySelectorAll("[data-enzim-track]").length,0);
    p.classList.remove("ad-showing");p.parentElement.setAttribute("video-id","XXXXXXXXXXX");assert.equal(move(6),6);
    p.parentElement.setAttribute("video-id","abc_123-X9Z");
    Object.defineProperty(video,"seeking",{value:true,configurable:true});assert.equal(move(6),6);
    Object.defineProperty(video,"seeking",{value:false});
    Object.defineProperty(video,"duration",{value:4,configurable:true});assert.equal(move(6),6);
    Object.defineProperty(video,"duration",{value:100});
    Object.defineProperty(video,"seekable",{value:{length:1,start:()=>0,end:()=>8},configurable:true});assert.equal(move(6),6);
    Object.defineProperty(video,"seekable",{value:{length:1,start:()=>0,end:()=>99}});
    assert.equal(move(6,video,"seeked"),16);
    w.history.pushState({},"","/watch?v=XXXXXXXXXXX");
    assert.equal(move(6),6);
    d.dispatchEvent(new w.Event("yt-navigate-finish"));
    assert.equal(d.querySelectorAll("[data-enzim-track]").length,0);
    run(reviewed,{href:w.location.href,origin:"https://other.example.org"});assert.equal(move(6),6);
    w.history.replaceState({},"","/watch?v=abc_123-X9Z&v=XXXXXXXXXXX");
    assert.match(run(reviewed,{href:w.location.href}).notice,/one YouTube video/);
    assert.match(run(reviewed,{href:null}).notice,/one YouTube video/);
    assert.equal(move(6),6);
});
test("player speed button tracks native changes, respects trusted input, remounts once and cleans up",async t=>{
    const {d,w,run,press,video,handlers}=player(t);
    const toggle=()=>run({op:"playback",mode:"speedButton"});
    toggle();
    const bar=d.querySelector(".ytp-left-controls"), button=bar.firstChild;
    assert.equal(button.textContent,"1×");
    button.click();assert.equal(video.playbackRate,1);
    press(button);assert.equal(video.playbackRate,1.25);
    press(button,true);assert.equal(video.playbackRate,1);
    video.playbackRate=1.75;video.dispatchEvent(new w.Event("ratechange"));
    assert.equal(button.textContent,"1.75×");
    const clone=bar.cloneNode(false);bar.replaceWith(clone);
    await new Promise(resolve=>setTimeout(resolve,95));
    assert.equal(clone.children.length,1);assert.equal(clone.firstChild,button);
    toggle();assert.equal(handlers.size,0);assert.equal(clone.children.length,0);
    toggle();w.dispatchEvent(new w.Event("pagehide"));
    assert.equal(handlers.size,0);assert.equal(clone.children.length,0);
});

test("eligible painted backgrounds and secure media metadata join review without disclosing query or protected sources",t=>{
    const {d,run}=fixture(t,'<figure style="background-image:url(https://cdn.example.org/flower.png)"></figure><div hidden role=img style="background-image:url(https://cdn.example.org/private.png)"></div><figure style="background-image:url(https://cdn.example.org/secret.png?key=token)"></figure>');
    for (const n of d.body.children) n.getClientRects=()=>[{}];
    assert.deepEqual(Array.from(run({op:"images"}).urls),["https://cdn.example.org/flower.png"]);
    d.head.innerHTML='<meta property="og:audio" content="/clip.mp3"><meta property="og:video:secure_url" content="https://other.example.net/film.mp4"><meta property="og:video" content="/private.mp4?token=drop">';
    assert.deepEqual(Array.from(run({op:"media"}).urls),["https://www.youtube.com/clip.mp3","https://other.example.net/film.mp4"]);
    d.body.setAttribute("data-drm","");
    assert.equal(run({op:"media"}).urls.length,0);
});
test("consent inspection outlines two reviewed controls and restores authored styles without a click",t=>{
    const {d,run}=fixture(t,'<div id="onetrust-banner-sdk"><button id="onetrust-reject-all-handler"></button><button id="onetrust-accept-btn-handler"></button></div>');
    let clicks=0;
    for(const b of d.querySelectorAll("button")){b.getClientRects=()=>[{}];b.onclick=()=>clicks++;}
    const reject=d.querySelector("button");
    reject.style.outline="1px dotted blue";
    const original=reject.style.outline;
    run({op:"consent",mode:"inspect"});
    assert.notEqual(reject.style.outline,original);
    assert.notEqual(reject.style.outline,d.querySelector("button:last-child").style.outline);
    run({op:"consent",mode:"stop"});
    assert.equal(reject.style.outline,original);assert.equal(clicks,0);
});
test("tab attenuation follows replacement media but boost never follows and reset drops the listener",t=>{
    const {d,w,run}=fixture(t,'<video src="/intro.mp4"></video>');
    const insert=()=>{
        const item=d.createElement("audio");item.volume=.82;
        d.body.append(item);item.dispatchEvent(new w.Event("loadedmetadata"));return item;
    };
    run({op:"gain",percent:35});const next=insert();assert.equal(next.volume,.35);
    run({op:"reset"});assert.equal(next.volume,.82);assert.equal(insert().volume,.82);
    run({op:"gain",percent:400});assert.equal(insert().volume,.82);
});
test("display recipe can locate targets without applying the hide step or matching other paths",t=>{
    const {d,w,run}=fixture(t,'<aside>Keep visible</aside><form><aside>Form</aside><input type=password></form>');
    const recipe={name:"Focus",match:w.location.origin+"/watch",steps:[{hide:"aside"}]};
    const highlight=()=>run({op:"recipe",locate:true,recipe});
    assert.match(highlight().notice,/1 matching/);
    const css=d.querySelector("style").textContent;
    assert.ok(css.includes("outline")&&!css.includes("display:none"));
    recipe.exclude=[recipe.match];assert.match(highlight().notice,/Outside/);assert.equal(d.querySelector("style"),null);
    recipe.exclude=[];highlight();w.dispatchEvent(new w.Event("popstate"));
    assert.equal(d.querySelector("style"),null);
});
test("automatic Dark Pages yields to a site's theme switch and stops observing when turned off",async t=>{
    const {d,run}=fixture(t,'<main>Reader</main>');
    d.head.innerHTML='<style id="site">body{background:rgb(255,255,255)}html[data-theme=dark] body{background:rgb(18,18,18)}</style>';
    const active=()=>d.querySelectorAll("style:not(#site)").length;
    const change=async theme=>{d.documentElement.dataset.theme=theme;await new Promise(resolve=>setTimeout(resolve,200));};
    run({op:"night",mode:"auto"});assert.equal(active(),1);
    await change("dark");assert.equal(active(),0);
    await change("light");assert.equal(active(),1);
    run({op:"night",mode:"off"});await change("light");assert.equal(active(),0);
});

test("late player and delayed metadata honor recorded duration, then drop expired markers",async t=>{
    const {w,d,run}=fixture(t);
    const op={...reviewed,durations:{skip:[100,100],mute:[100],mark:[100]}};
    run(op);
    d.body.innerHTML=playerFixture;
    await new Promise(resolve=>setTimeout(resolve,95));
    const video=d.querySelector("video");
    const duration=value=>{ Object.defineProperty(video,"duration",{value,configurable:true}); video.dispatchEvent(new w.Event("durationchange")); };
    video.currentTime=6;
    duration(136);
    assert.equal(video.currentTime,6);assert.equal(d.querySelectorAll("[data-enzim-track]").length,0);
    assert.match(run({op:"segments",mode:"preview",range:[4,8],duration:100}).notice,/Cannot preview/);
    duration(100);assert.equal(video.currentTime,16);assert.equal(d.querySelectorAll("[data-enzim-track]").length,3);
    video.dispatchEvent(new w.Event("emptied"));
    video.currentTime=6;duration(100);assert.equal(video.currentTime,6);assert.equal(d.querySelectorAll("[data-enzim-track]").length,0);
    run({op:"reset"});d.body.innerHTML=playerFixture;
    await new Promise(resolve=>setTimeout(resolve,85));
    assert.equal(d.querySelectorAll("[data-enzim-track]").length,0);
});

const playerTools={op:"playback",mode:"playerTools"};
const estimate={op:"rating",likes:925,dislikes:42};
const actions='<ytd-watch-metadata><div id=actions><segmented-like-dislike-button-view-model><like-button-view-model><button aria-label="Like"><span class="yt-spec-button-shape-next__button-text-content" style="font-size:14px;font-weight:500;line-height:18px;font-family:Arial">11K</span></button></like-button-view-model><dislike-button-view-model><button aria-label="I dislike this" aria-pressed="false" aria-describedby="hint" style="width:48px"><span class="yt-spec-button-shape-next__icon"></span></button></dislike-button-view-model></segmented-like-dislike-button-view-model></div></ytd-watch-metadata>';
const renderTurn=()=>new Promise(resolve=>setTimeout(resolve,110));
test("compact dislike count waits for native controls, preserves votes, and restores the original button on revoke",async t=>{
    const {w,d,run}=player(t);
    const layout=d.querySelector("ytd-watch-flexy");
    layout.insertAdjacentHTML("beforeend","<div id=above-the-fold><div id=title></div></div>");
    run(estimate);
    assert.equal(d.querySelector("[role=note]"),null);
    layout.insertAdjacentHTML("beforeend",actions);
    const original=d.querySelector('dislike-button-view-model button');
    let clicks=0; original.addEventListener("click",()=>clicks++);
    original.focus();
    await renderTurn();
    const count=d.querySelector("[data-enzim-ryd]");
    assert.equal(count.parentElement,original);
    assert.equal(count.textContent,"42");
    assert.equal(count.style.pointerEvents,"none");
    assert.equal(count.style.fontSize,"14px");
    assert.match(count.getAttribute("aria-label"),/Return YouTube Dislike estimate/);
    assert.equal(d.activeElement,original);
    assert.equal(original.getAttribute("aria-label"),"I dislike this");
    assert.equal(original.getAttribute("aria-pressed"),"false");
    assert.equal(clicks,0);
    original.click(); assert.equal(clicks,1);
    assert.equal(d.querySelectorAll("#actions button").length,2);
    assert.equal(d.querySelector("#actions like-button-view-model button").textContent,"11K");
    run({...estimate,dislikes:18756});
    assert.equal(d.querySelectorAll("[data-enzim-ryd]").length,1);
    assert.equal(original.textContent,"18K");
    assert.ok(!count.isConnected);
    const replacement=d.querySelector("#actions").cloneNode(false);
    d.querySelector("#actions").replaceWith(replacement);
    replacement.innerHTML='<button aria-label="I dislike this">Dislike</button>';
    await renderTurn();
    assert.equal(original.style.width,"48px");
    assert.equal(original.getAttribute("aria-describedby"),"hint");
    assert.equal(replacement.firstChild.lastChild.textContent,"18K");
    const fresh=replacement.firstChild;
    fresh.style.setProperty("width","64px","important");
    layout.setAttribute("video-id","XXXXXXXXXXX");
    await renderTurn();assert.equal(d.querySelector("[role=note]"),null);
    assert.equal(fresh.style.width,"64px");
    layout.setAttribute("video-id","abc_123-X9Z");
    await renderTurn();assert.ok(d.querySelector("[role=note]"));
    w.history.pushState({},"","/watch?v=XXXXXXXXXXX");
    d.dispatchEvent(new w.Event("yt-navigate-finish"));
    assert.equal(d.querySelector("[role=note]"),null);
    assert.match(run(estimate).notice,/changed/);
    assert.equal(d.querySelector("[role=note]"),null);
});
test("rating skips missing, invalid, hidden or native counts and formats only returned data",t=>{
    const {w,d,run}=player(t);
    const layout=d.querySelector("ytd-watch-flexy");
    layout.insertAdjacentHTML("beforeend",actions);
    const native=d.querySelector("dislike-button-view-model button");
    for(const [lang,value,label] of [["en",0,"0"],["en",453491,"453K"],["en",1459333,"1.4M"],["fr-FR",1459333,"1,4 M"],["not_valid_!",996,"996"]]){
        d.documentElement.lang=lang;
        run({...estimate,dislikes:value});
        assert.equal(native.textContent.replace(/\s/g," "),label);
        assert.equal(native.querySelectorAll("[data-enzim-ryd]").length,1);
    }
    for (const n of [undefined,null,-1,42.1,"101"]) {
        run({...estimate,dislikes:n});
        assert.equal(native.textContent,"");
    }
    native.hidden=true;run(estimate);assert.equal(native.textContent,"");
    native.hidden=false;
    native.insertAdjacentHTML("beforeend",'<span class="yt-spec-button-shape-next__button-text-content">7K</span>');
    run(estimate);assert.equal(native.textContent,"7K");
    w.__enzimTool.dispose();assert.equal(native.textContent,"7K");
});
test("passive volume read is a one-shot, exact-document operation that never starts gain",t=>{
    const {w,d,run}=fixture(t,'<audio src="https://www.youtube.com/local.mp3"></audio>');
    const item=d.querySelector("audio");item.volume=.72;
    let contexts=0;
    w.AudioContext=class{constructor(){contexts++;this.state="running";this.destination={}}
        createGain(){return {gain:{value:1},connect(){}}}
        createMediaElementSource(){return {connect(){}}}
    };
    assert.equal(run({op:"readLevel"}).level,72);
    assert.equal(run({op:"readLevel"},{href:null}).level,null);
    assert.equal(run({op:"readLevel"},{href:address+"&different"}).level,undefined);
    assert.equal(contexts,0);
    run({op:"gain",percent:175});
    assert.equal(run({op:"readLevel"}).level,175);
    run({op:"reset"});assert.equal(run({op:"readLevel"}).level,72);
    assert.equal(contexts,1);
});
test("inline player loop and seek work together with Skip and Undo without adding a second speed control",async t=>{
    const {w,d,run,move,video,press,handlers}=player(t);
    d.querySelector("ytd-watch-flexy").insertAdjacentHTML("beforeend",actions);
    run(playerTools);run(estimate);run(reviewed);
    const group=d.querySelector('.ytp-left-controls [role=group]');
    const [back,loop,next]=group.children;
    assert.deepEqual([...group.children].map(c=>c.textContent),["−10","A–B","+10"]);
    assert.equal(video.playbackRate,1);move(20);next.click();assert.equal(video.currentTime,20);
    press(next);assert.equal(video.currentTime,30);
    press(back);assert.equal(video.currentTime,20);
    press(loop);assert.equal(loop.textContent,"Set B");
    move(26);press(loop);
    assert.equal(loop.textContent,"Stop");assert.equal(video.currentTime,20);
    assert.equal(move(28),20);
    press(loop);assert.equal(move(28),28);assert.equal(loop.textContent,"A–B");
    assert.equal(move(6),16);
    const undo=d.querySelector('[aria-label="SkipSponsor"] button');
    assert.match(undo.getAttribute("aria-label"),/Undo skip/);
    const snapshot={controls:[...group.children].map(c=>({name:c.textContent,aria:c.getAttribute("aria-label")})),badge:d.querySelector("dislike-button-view-model [data-enzim-ryd]").textContent,skip:undo.getAttribute("aria-label"),loop:{a:20,b:26,after:20}};
    if(process.env.ENZIM_YOUTUBE_EVIDENCE)fs.writeFileSync(process.env.ENZIM_YOUTUBE_EVIDENCE,JSON.stringify(snapshot,null,2));
    press(undo);assert.equal(video.currentTime,6);
    let pauses=0;video.pause=()=>{pauses++;};
    move(20);press(next,true);assert.equal(video.currentTime,20+1/30);assert.equal(pauses,1);
    const bar=group.parentElement, replacement=bar.cloneNode(false);
    bar.replaceWith(replacement);await renderTurn();
    assert.equal(replacement.firstChild,group);assert.equal(replacement.children.length,1);
    w.__enzimTool.dispose();
    assert.equal(handlers.size,0);
    assert.equal(d.querySelector("[role=note],[data-enzim-track],.ytp-left-controls [role=group]"),null);
    assert.equal(move(7),7);
});
test("player input rejects ads, stale SPA controls, nonseekable ranges and detached mount",async t=>{
    const {w,d,run,move,video,press,handlers}=player(t);
    run(playerTools);run(playerTools);
    assert.equal(handlers.size,3);
    const next=d.querySelector(".ytp-left-controls [role=group]").lastChild;
    const native=d.querySelector("#movie_player");
    move(40);native.classList.add("ad-showing");press(next);assert.equal(video.currentTime,40);
    native.classList.remove("ad-showing");
    Object.defineProperty(video,"seekable",{value:{length:1,start:()=>0,end:()=>43}});
    press(next);assert.equal(video.currentTime,40);
    move(10);press(next);assert.equal(video.currentTime,20);
    w.history.pushState({},"","/watch?v=XXXXXXXXXXX");
    press(next);assert.equal(video.currentTime,20);
    d.dispatchEvent(new w.Event("yt-navigate-start"));
    assert.equal(handlers.size,0);assert.ok(!next.isConnected);
    d.querySelector("video").remove();await renderTurn();
    assert.equal(handlers.size,0);
});
test("delayed YouTube video and control mount restores only current full-URL settings",async t=>{
    const {w,d,run}=fixture(t);
    run(playerTools);run(estimate);
    d.body.innerHTML=playerFixture;
    d.querySelector("ytd-watch-flexy").insertAdjacentHTML("beforeend",actions);
    Object.defineProperty(d.querySelector("video"),"duration",{value:100});
    await renderTurn();
    assert.equal(d.querySelectorAll('[role=group] button').length,3);
    assert.equal(d.querySelectorAll('#actions [role=note]').length,1);
    d.dispatchEvent(new w.Event("yt-navigate-start"));
    assert.equal(d.querySelectorAll('[role=group] button,#actions [role=note]').length,0);
    assert.match(run(estimate,{href:null}).notice,/No estimate/);
    assert.match(run(playerTools,{href:null}).notice,/one YouTube video/);
});
test("FastCMP top decline and main accept are outlined without making a choice",t=>{
    const {w,d,run}=fixture(t,'<div id="fast-cmp-container"><span class="fast-cmp-home-refuse top-refuse-btn"><button>Decline</button></span><article id="fast-cmp-home"><nav class="fast-cmp-layout-nav"><span class="fast-cmp-home-accept"><button>Accept</button></span></nav></article></div>');
    let clicks=0;
    for(const button of d.querySelectorAll("button")){
        button.getClientRects=()=>[{}];button.onclick=()=>clicks++;
    }
    const inspect=()=>run({op:"consent",mode:"inspect"}).notice;
    assert.match(inspect(),/FastCMP · Visible controls: accept, reject/);
    assert.equal(clicks,0);
    run({op:"consent",mode:"stop"});
    assert.ok([...d.querySelectorAll("button")].every(el=>!el.style.outline));
    const host=d.querySelector("#fast-cmp-container");
    const unsafe=d.createElement("section");unsafe.id="fast-cmp-paywall-home";
    host.append(unsafe);assert.match(inspect(),/No unambiguous/);unsafe.remove();
    host.id="unknown";assert.match(inspect(),/No unambiguous/);assert.equal(clicks,0);
    w.dispatchEvent(new w.Event("pagehide"));
});
test("multiple user script paths follow pushState, exclusions and independent revocation",t=>{
    const {w,d,run}=fixture(t,'<h1>Title</h1><p>Reader</p><form><p>Form</p></form>');
    const nav=new w.EventTarget();
    Object.defineProperty(w,"navigation",{value:nav});
    const recipe={name:"Quiet",match:w.origin+"/help/*",include:[w.origin+"/watch",w.origin+"/docs/*"],exclude:[w.origin+"/docs/private*"],early:true,steps:[{italic:"h1"},{bold:"p"},{justify:"p"}]};
    run({op:"recipe",recipe});
    const change=path=>{w.history.pushState({},"",path);nav.dispatchEvent(new w.Event("currententrychange"));};
    assert.match(d.querySelector("style").textContent,/font-style:italic/);
    assert.match(d.querySelector("style").textContent,/:not\(form /);
    change("/docs/private?q=ignore");assert.equal(d.querySelectorAll("style").length,0);
    change("/help/start");assert.equal(d.querySelectorAll("style").length,1);
    change("/docs/hello");assert.equal(d.querySelectorAll("style").length,1);
    change("/account");assert.equal(d.querySelectorAll("style").length,0);
    assert.match(run({op:"reset"}).notice,/changed/); // stale document reference rejected
    change("/docs/hello");assert.equal(d.querySelectorAll("style").length,1);
    assert.match(run({op:"reset"},{href:w.location.href}).notice,/cleared/);
    change("/docs/new");assert.equal(d.querySelectorAll("style").length,0);
});
test("an idle replacement retires the prior same-name sheet immediately",t=>{
    const {w,d,run}=fixture(t,'<p>Text</p>');
    Object.defineProperty(d,"readyState",{get:()=>"loading",configurable:true});
    const recipe={name:"Quiet",match:w.origin+"/*",steps:[{bold:"p"}]};
    run({op:"recipe",recipe});assert.ok(d.querySelector("style"));
    run({op:"recipe",recipe:{...recipe,idle:true,steps:[{italic:"p"}]}});
    assert.equal(d.querySelector("style"),null);
    run({op:"reset"});w.dispatchEvent(new w.Event("load"));
    assert.equal(d.querySelector("style"),null);
});

test("document start without a root or a stylesheet constructor waits, and revocation cancels the wait", async t=>{
    const {w,d,run}=fixture(t);
    const root=d.documentElement;
    root.remove();
    Object.defineProperty(w,"CSSStyleSheet",{value:undefined});
    const recipe={name:"Quiet",match:w.origin+"/*",early:true,steps:[{italic:"h1"}]};
    assert.match(run({op:"recipe",recipe}).notice,/Scheduled/);
    run({op:"reset"});
    d.append(root); await Promise.resolve();
    assert.equal(d.querySelector("style"),null);
    root.remove();
    assert.match(run({op:"recipe",recipe}).notice,/Scheduled/);
    d.append(root); await Promise.resolve();
    assert.match(d.querySelector("style").textContent,/font-style:italic/);
    run({op:"reset"}); assert.equal(d.querySelector("style"),null);
});

test("FastCMP inherited blank form frame is inspection-only; nothing can click it",t=>{
    const {w,d,run}=fixture(t,'<iframe id="fast-cmp-iframe"></iframe>');
    const frame=d.querySelector("iframe"),inside=frame.contentDocument;
    Object.defineProperty(frame.contentWindow,"origin",{value:w.origin,configurable:true});
    inside.body.innerHTML='<section id="fast-cmp-container"><form id="fast-cmp-form">'+
        '<span class="fast-cmp-home-refuse"><button type=button class="fast-cmp-button-secondary">Decline</button></span>'+
        '<article id="fast-cmp-home"><span class="fast-cmp-home-accept"><button type=button class="fast-cmp-button-primary">Allow</button></span></article>'+
        '</form></section>';
    let clicks=0;
    for(const node of [frame,...inside.querySelectorAll("button")]){
        node.getClientRects=()=>[{}];node.onclick=()=>clicks++;
    }
    const inspect=()=>run({op:"consent",mode:"inspect"}).notice;
    assert.match(inspect(),/FastCMP · Accept and reject highlighted/);
    const buttons=[...inside.querySelectorAll("button")];
    assert.ok(buttons.every(x=>x.style.outline));
    for(const mode of ["accept","reject"]){
        assert.match(run({op:"consent",mode}).notice,/Watching/);
        assert.equal(clicks,0);
        run({op:"consent",mode:"stop"});
    }
    assert.ok(buttons.every(x=>!x.style.outline));
    const refusal=()=>assert.match(inspect(),/No unambiguous/);
    frame.setAttribute("sandbox","");refusal();frame.removeAttribute("sandbox");
    frame.style.opacity="0";refusal();frame.style.opacity="";
    const other=d.createElement("iframe");other.id=frame.id;d.body.append(other);refusal();other.remove();
    const editable=inside.createElement("textarea");inside.body.append(editable);refusal();editable.remove();
    buttons[0].disabled=true;refusal();buttons[0].disabled=false;
    const fake=d.createElement("div");fake.id="didomi-host";d.body.append(fake);refusal();fake.remove();
    assert.match(inspect(),/FastCMP/);
    Object.defineProperty(frame.contentWindow,"origin",{value:"https://other.example.org",configurable:true});
    refusal();assert.equal(clicks,0);
    run({op:"reset"});assert.ok(buttons.every(x=>!x.style.outline));
});
test("suspended Web Audio never auto-boosts; a confirmed retry after startup can attach",async t=>{
    const {w,run}=fixture(t,'<video src="/test.mp4"></video>');
    let routes=0,amp={value:1};
    w.AudioContext=class {
        state="suspended";
        async resume(){await Promise.resolve();this.state="running";}
        createGain(){return {gain:amp,connect(){}};}
        createMediaElementSource(){routes++;return {connect(){}};}
    };
    const pending=run({op:"gain",percent:175});
    assert.match(pending.notice,/not ready/);
    assert.equal(Object.hasOwn(pending,"appliedLevel"),false);
    await Promise.resolve();
    assert.equal(routes,0);
    assert.equal(run({op:"gain",percent:175}).appliedLevel,175);
    assert.equal(routes,1);assert.equal(amp.value,1.75);
    run({op:"reset"});assert.equal(amp.value,1);
});
test("unavailable media routing is reported without changing the source",t=>{
    const {w,d,run}=fixture(t,'<video src="/test.mp4"></video>');
    const media=d.querySelector("video");media.volume=.42;
    assert.match(run({op:"gain",percent:175}).notice,/Web Audio routing/);
    w.AudioContext=class {state="running";};
    assert.match(run({op:"gain",percent:175}).notice,/Web Audio routing/);
    assert.equal(media.volume,.42);
});

// jsdom does not implement hit testing or layout. Stand in only for those
// APIs; a separate WPE test uses the real renderer and a controlled fixture.
function simulateLayout(d) {
    const buttons = [...d.querySelectorAll("button")];
    buttons.forEach((b,i)=>{
        b.getClientRects=()=>[{}];
        b.getBoundingClientRect=()=>({left:110*i+10,top:50,width:90,height:30});
    });
    d.elementFromPoint=(x,y)=>y===65 ? buttons.find((_,i)=>x===55+110*i) : null;
}
const cmp9='<section id="onetrust-banner-sdk"><button id="onetrust-accept-btn-handler">Accept all cookies</button><button id="onetrust-reject-all-handler">Reject all</button></section>';
const autoChoice=(run,mode="accept")=>run({op:"consent",mode},{href:null});
test("a saved choice acts without a popup exactly once, including reinjection or re-mount", t=>{
    for(const mode of ["accept","reject"]){
        const {d,run}=fixture(t,cmp9);
        const seen=[];
        d.addEventListener("click", e=>seen.push(e.target.id));
        simulateLayout(d);autoChoice(run,mode);autoChoice(run,mode);
        d.body.innerHTML=cmp9;simulateLayout(d);autoChoice(run,mode);
        assert.deepEqual(seen,[mode==="accept"?"onetrust-accept-btn-handler":"onetrust-reject-all-handler"]);
    }
});
test("saved choices refuse misleading, ambiguous, unrelated, covered or inactive targets",t=>{
    for (const kind of ["misnamed","ambiguous","missing","dupe","form","overlay","offscreen","hidden","inactive","formaction","label","unknown","frame","cross-origin","disabled","opacity","otherVendor"]){
        const {w,d,run}=fixture(t,cmp9);
        const yes=d.querySelector("button");
        simulateLayout(d);
        switch(kind){
            case "misnamed":yes.textContent="Accept purchase";break;
            case "ambiguous":yes.after(yes.cloneNode(true));break;
            case "missing":yes.nextSibling.remove();break;
            case "dupe":d.body.insertAdjacentHTML("beforeend",cmp9);break;
            case "form":yes.setAttribute("form","checkout");break;
            case "overlay":d.elementFromPoint=()=>d.body;break;
            case "offscreen":yes.getBoundingClientRect=()=>({left:3000,top:50,width:90,height:30});break;
            case "hidden":yes.hidden=true;break;
            case "inactive":Object.defineProperty(d,"hidden",{value:true});break;
            case "formaction":yes.setAttribute("formaction","/checkout");break;
            case "label":yes.setAttribute("aria-label","Accept terms");break;
            case "unknown":yes.parentElement.id="other-manager";break;
            case "frame":d.body.insertAdjacentHTML("beforeend",'<iframe id="fast-cmp-iframe"></iframe>');break;
            case "disabled":yes.setAttribute("aria-disabled","true");break;
            case "opacity":yes.parentElement.style.opacity="0.05";break;
            case "otherVendor":d.body.insertAdjacentHTML("beforeend",'<div id="didomi-host"></div>');break;
        }
        let count=0; d.addEventListener("click",()=>count++);
        const scope=kind==="cross-origin"?{origin:"https://other.example.org",href:null}:{href:null};
        run({op:"consent",mode:"accept"},scope);
        assert.equal(count,0,kind);
        w.__enzimTool?.dispose();
    }
});
test("delayed banners coalesce; navigation, stop, expiry and revoke cancel pending work", async t=>{
    for(const how of ["allow","pagehide","inspect","stop","navigate","expired","revoke"]){
        const {d,w,run}=fixture(t);
        const timers=new Map();let id=0,clicks=0;
        w.setTimeout=(f,ms)=>{timers.set(++id,{f,ms});return id};
        w.clearTimeout=i=>timers.delete(i);
        w.setInterval=()=>{throw Error("saved banner must not poll")};
        autoChoice(run);
        d.addEventListener("click",()=>clicks++);
        d.body.innerHTML=cmp9;simulateLayout(d);
        await Promise.resolve();
        const tick=[...timers.values()].find(x=>x.ms===120).f;
        const expiry=[...timers.values()].find(x=>x.ms===15000).f;
        assert.equal(timers.size,2);
        if(how==="revoke")w.__enzimTool.dispose();
        if(how==="navigate")w.history.pushState({},"","/changed");
        if(how==="stop"||how==="inspect")run({op:"consent",mode:how});
        if(how==="expired")expiry();
        if(how==="pagehide")w.dispatchEvent(new w.Event("pagehide"));
        tick();tick();
        assert.equal(clicks,how==="allow"?1:0,how);
        assert.ok(!w.__enzimTool?.has("banner"));
    }
});
test("the navigation event path has no per-recipe idle polling", t=>{
    const {w,d,run}=fixture(t);
    const nav=w.navigation=new w.EventTarget();
    w.setInterval=()=>{throw Error("navigation-aware scopes should not poll")};
    const rule={name:"Document",match:w.location.origin+"/watch",steps:[{bold:"article"}]};
    run({op:"recipe",recipe:rule},{href:null});
    assert.ok(d.querySelector("style"));
    w.history.pushState({},"","/other");
    nav.dispatchEvent(new w.Event("currententrychange"));
    assert.equal(d.querySelector("style"),null);
    run({op:"reset"},{href:w.location.href});
    w.history.pushState({},"","/watch");
    nav.dispatchEvent(new w.Event("currententrychange"));
    assert.equal(d.querySelector("style"),null);
});


test("a suspended boost waits for a trusted gesture on one unchanged same-origin item", async t=>{
    const {w,d,run}=fixture(t,'<video src="/test.mp4"></video>');
    const attach=w.Element.prototype.attachShadow;
    let box, routes=0;
    w.Element.prototype.attachShadow=function(options){box=attach.call(this,options);return box};
    w.AudioContext=class {
        state="suspended";
        async resume(){}
        createMediaElementSource(){routes++}
    };
    assert.match(run({op:"gain",percent:146}).notice,/Confirm/);
    const host=box.host;
    assert.equal(host.shadowRoot,null);
    box.querySelector("button").click();
    await Promise.resolve();
    assert.equal(routes,0);
    d.querySelector("video").dispatchEvent(new w.Event("emptied"));
    assert.equal(host.isConnected,false);
    run({op:"gain",percent:146});
    run({op:"reset"});
    assert.equal(box.host.isConnected,false);
    d.querySelector("video").src="https://other.example.org/video.mp4";
    run({op:"gain",percent:146});
    assert.equal(box.host.isConnected,false);
    assert.equal(routes,0);
});

test("ten path rules share the fallback poll and retire it on the last revoke",t=>{
    const {w,d,run}=fixture(t,"<main></main>");
    Object.defineProperty(w,"navigation",{value:undefined,configurable:true});
    const timers=new Map();let nextId=0;
    w.setInterval=(cb,delay)=>{assert.equal(delay,500);timers.set(++nextId,cb);return nextId};
    w.clearInterval=id=>timers.delete(id);
    const apply=(i,path)=>run({op:"recipe",recipe:{name:"News"+i,match:w.origin+path,steps:[{bold:"main"}]}},{href:null});
    for(let i=0;i<10;i++)apply(i,"/watch");
    assert.equal(timers.size,1);
    assert.equal(d.querySelectorAll("style").length,10);
    w.history.pushState({},"","/elsewhere");
    for(const f of timers.values())f();
    assert.equal(d.querySelectorAll("style").length,0);
    apply(2,"/elsewhere");
    assert.equal(d.querySelectorAll("style").length,1);
    assert.equal(timers.size,1);
    for(let i=0;i<10;i++)apply(i,"/*");
    assert.equal(timers.size,0);
    w.history.pushState({},"","/other");
    w.dispatchEvent(new w.Event("popstate"));
    assert.equal(d.querySelectorAll("style").length,10);
    run({op:"reset"},{href:w.location.href});
    assert.equal(d.querySelectorAll("style").length,0);
});

test("only an active A-B repeat subscribes to time updates; a replacement bar recovers",async t=>{
    const {w,d,run,video,press,move}=player(t);
    const add=video.addEventListener.bind(video),remove=video.removeEventListener.bind(video);
    const hooks=new Set();
    video.addEventListener=(name,fn,...args)=>{if(name==="timeupdate")hooks.add(fn);return add(name,fn,...args)};
    video.removeEventListener=(name,fn,...args)=>{if(name==="timeupdate")hooks.delete(fn);return remove(name,fn,...args)};
    run(playerTools);
    const bar=d.querySelector(".ytp-left-controls"),loop=bar.querySelectorAll("button")[1];
    assert.equal(hooks.size,0);
    move(1);press(loop);assert.equal(hooks.size,0);
    move(6);press(loop);assert.equal(hooks.size,1);
    assert.equal(move(7),1);
    press(loop);assert.equal(hooks.size,0);
    bar.remove();
    await new Promise(resolve=>w.setTimeout(resolve,80));
    d.querySelector(".ytp-chrome-controls").insertAdjacentHTML("beforeend",'<div class="ytp-left-controls"></div>');
    await new Promise(resolve=>w.setTimeout(resolve,90));
    assert.equal(d.querySelectorAll(".ytp-left-controls button").length,3);
    w.__enzimTool.dispose();
    assert.equal(hooks.size,0);
    assert.equal(d.querySelectorAll(".ytp-left-controls button").length,0);
});

test("discovery stops at sixteen results and preserves public media order",t=>{
    const {d,run}=fixture(t,Array.from({length:40},(_,i)=>'<img src="/'+i+'.jpg"><video src="/'+i+'.mp4"></video>').join(""));
    const query=d.querySelectorAll.bind(d);
    let lookups=0;
    d.querySelectorAll=(s)=>{lookups++;return query(s);};
    for (const [op,suffix] of [["media","mp4"],["images","jpg"]]){
        lookups=0;
        const result=run({op});
        assert.equal(lookups,1);
        assert.deepEqual(Array.from(result.urls),Array.from({length:16},(_,i)=>"https://www.youtube.com/"+i+"."+suffix));
    }
});

test("night scheduling sleeps until the hour and rechecks on page return",t=>{
    const {w,d,run}=fixture(t);
    let next;
    w.Date=class extends Date {
        constructor(arg){super(arg===undefined?new Date().setHours(20,20,0,0):arg);}
    };
    w.setInterval=()=>{throw new Error("No minute poll")};
    w.setTimeout=(f,delay)=>{next={f,delay};return 8};
    w.clearTimeout=()=>{next=null;};
    run({op:"night",mode:"schedule",hours:[21,8]});
    assert.equal(next.delay,2400000);
    assert.equal(d.querySelector("style"),null);
    const prior=next;
    w.dispatchEvent(new w.Event("pageshow"));
    assert.notEqual(prior,next);
    run({op:"reset"});
    w.dispatchEvent(new w.Event("pageshow"));
    d.dispatchEvent(new w.Event("visibilitychange"));
    assert.equal(next,null);
});

test("named themes keep a reviewed font scale and reject unbounded text before touching styles",t=>{
 const {d,run}=fixture(t,"<article>Body</article>");
 const night=(mode,size)=>run({op:"night",mode,size});
 night("warm",110);const before=[...d.querySelectorAll("style")].map(x=>x.textContent).join("");
 assert.match(before,/font-size:110%/);assert.match(before,/#211b18/);
 for(const invalid of [22,81,165,"100; color:red",null])assert.match(night("warm",invalid).notice,/Invalid reading size/);
 assert.equal([...d.querySelectorAll("style")].map(x=>x.textContent).join(""),before);
 night("off");assert(![...d.querySelectorAll("style")].some(x=>x.textContent.includes("font-size:110%")));
});

test("media metadata requires a complete protection check within the scan limit", t => {
    const {d,run}=fixture(t);
    d.head.innerHTML='<meta property="og:video" content="/preview.mp4">';
    d.body.innerHTML="<video></video>".repeat(385);
    assert.deepEqual(Array.from(run({op:"media"}).urls), []);
});
