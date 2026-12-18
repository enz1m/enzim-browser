// Optional higher-fidelity offline test. FFmpeg is a lab-only codec adapter,
// never invoked by Enzim. Inputs come exclusively from the built-in generators.
"use strict";
const {test}=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs"), os=require("node:os"), path=require("node:path");
const {execFileSync}=require("node:child_process");
const {JSDOM}=require("jsdom");
const read=name=>fs.readFileSync(path.join(__dirname,"../src/extensions",name),"utf8");
const media=read("media.js"), source=read("action.js");
const origin="https://extensions.example.test";
function run(cwd,args,input) {
    return execFileSync("ffmpeg",["-nostdin","-loglevel","error","-threads","1",...args],{cwd,input,maxBuffer:2**21});
}
function fixture(t) {
    const dir=fs.mkdtempSync(path.join(os.tmpdir(),"enzim-clip-"));
    t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));
    return dir;
}
async function prepare(t,dir,file,decoder,variant) {
    const url=origin+"/"+file,href=origin+"/lab";
    const dom=new JSDOM('<a download href="'+url+'">My generated clip</a>',{url:href,runScripts:"outside-only"});
    const w=dom.window;
    t.after(()=>w.close());
    const requests=[];
    w.TextDecoder=TextDecoder;
    w.Blob=Blob;
    w.OfflineAudioContext=decoder;
    w.fetch=async (url,options)=>{
        const u=new URL(url);
        assert.equal(u.origin,origin);
        assert.match(u.pathname,/^\/(?:clip\.(?:mp3|flac|m3u8)|choices\.m3u8|init\.mp4|part\d+\.(?:ts|m4s))$/);
        assert.equal(options.credentials,"omit");
        assert.equal(options.redirect,"error");
        requests.push(u.pathname);
        const data=fs.readFileSync(path.join(dir,u.pathname.slice(1)));
        return {url,status:200,redirected:false,headers:new Headers({"content-length":String(data.length)}),
            body:new ReadableStream({start(c){c.enqueue(data);c.close();}})};
    };
    let blob,download;
    w.URL.createObjectURL=value=>{blob=value;return "blob:"+origin+"/fixture"};
    w.URL.revokeObjectURL=()=>{};
    w.HTMLAnchorElement.prototype.click=function(){download=this.download;};
    const args=JSON.stringify({href,origin,operations:[{op:"transfer",url}]});
    w.eval("("+source+")("+args+",("+media+"))");
    for(let i=0;i<60 && w.__enzimTool.transfer?.active;++i)await new Promise(r=>setImmediate(r));
    if (variant!==undefined) {
        assert.equal(blob,undefined);
        assert.equal(requests.length,1);
        assert.equal(w.__enzimTool.transfer.choices.length,2);
        const decision=JSON.stringify({href,origin,operations:[{op:"transfer",url,variant}]});
        w.eval("("+source+")("+decision+",("+media+"))");
        for(let i=0;i<60 && w.__enzimTool.transfer?.active;++i)await new Promise(r=>setImmediate(r));
    }
    assert.ok(blob,w.__enzimTool.transfer?.message);
    w.__enzimTool.dispose();
    return {data:Buffer.from(await blob.arrayBuffer()),requests,download};
}
test("a locally generated HLS VOD round-trips as a decodable two-part transport stream",async t=>{
    const dir=fixture(t);
    run(dir,["-f","lavfi","-i","color=c=teal:s=128x72:r=25:d=2","-c:v","mpeg2video","-threads","1",
        "-g","25","-f","hls","-hls_time","1","-hls_playlist_type","vod","-hls_segment_filename","part%d.ts","clip.m3u8"]);
    const {data,download,requests}=await prepare(t,dir,"clip.m3u8");
    assert.equal(download,"video.ts");
    assert.deepEqual(requests,["/clip.m3u8","/part0.ts","/part1.ts"]);
    assert.deepEqual(data,Buffer.concat(["part0.ts","part1.ts"].map(f=>fs.readFileSync(path.join(dir,f)))));
    fs.writeFileSync(path.join(dir,"choices.m3u8"),"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=200000,RESOLUTION=128x72\nclip.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=1000000,RESOLUTION=640x360\nnot-selected.m3u8\n");
    const reviewed=await prepare(t,dir,"choices.m3u8",undefined,0);
    assert.deepEqual(reviewed.data,data);
    assert.deepEqual(reviewed.requests,["/choices.m3u8",...requests]);
    const checksums=run(dir,["-protocol_whitelist","pipe","-f","mpegts","-i","pipe:0","-threads","1","-f","framemd5","pipe:1"],data);
    assert.equal(checksums.toString().split("\n").filter(line=>line.startsWith("0,")).length,50);
});
for (const format of ["mp3","flac"]) {
    test("actual "+format.toUpperCase()+" bytes to a valid PCM WAV through a test decoder",async t=>{
        const dir=fixture(t);
        const file="clip."+format;
        run(dir,["-f","lavfi","-i","sine=frequency=330:sample_rate=44100:duration=1","-filter:a","volume=0.1",
            "-ac","2","-c:a",format==="mp3"?"libmp3lame":"flac",file]);
        class Codec {
            async decodeAudioData(bytes){
                const raw=run(dir,["-protocol_whitelist","pipe","-f",format,"-i","pipe:0","-ar","44100","-ac","2",
                    "-f","f32le","pipe:1"],Buffer.from(bytes));
                const channels=[new Float32Array(raw.length/8),new Float32Array(raw.length/8)];
                for(let i=0;i<raw.length;i+=8)for(let c=0;c<2;++c) channels[c][i/8]=raw.readFloatLE(i+4*c);
                return {length:raw.length/8,numberOfChannels:2,sampleRate:44100,getChannelData:i=>channels[i]};
            }
        }
        const {data,download,requests}=await prepare(t,dir,file,Codec);
        assert.equal(download,"audio.wav");
        assert.deepEqual(requests,["/"+file]);
        assert.equal(data.toString("ascii",0,4),"RIFF");
        assert.equal(data.readUInt32LE(24),44100);
        const pcm=run(dir,["-protocol_whitelist","pipe","-f","wav","-i","pipe:0","-f","s16le","pipe:1"],data);
        assert.ok(pcm.length>=44100*4 && pcm.length<=46500*4);
        assert.deepEqual(pcm,data.subarray(44));
        assert.ok(pcm.some(byte=>byte!==0));
    });
}

test("a clear generated fMP4 HLS initialization map and two fragments decode as 50 frames",async t=>{
    const dir=fixture(t);
    run(dir,["-f","lavfi","-i","color=c=orange:s=128x72:r=25:d=2","-c:v","libx264","-threads","1",
        "-g","25","-f","hls","-hls_time","1","-hls_playlist_type","vod","-hls_segment_type","fmp4",
        "-hls_segment_filename","part%d.m4s","clip.m3u8"]);
    const {data,download,requests}=await prepare(t,dir,"clip.m3u8");
    assert.equal(download,"video.mp4");
    assert.deepEqual(requests,["/clip.m3u8","/init.mp4","/part0.m4s","/part1.m4s"]);
    const frames=run(dir,["-protocol_whitelist","pipe","-f","mov","-i","pipe:0","-threads","1","-f","framemd5","pipe:1"],data);
    assert.equal(frames.toString().split("\n").filter(line=>line.startsWith("0,")).length,50);
});
