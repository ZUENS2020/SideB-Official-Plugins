// SPDX-License-Identifier: AGPL-3.0-only
// Public lyrics only. Track duration and album stay on the device.
const domain = "music.163.com";
const track = input.track;
if (input.protocol !== 2 || input.sourceId !== "netease" || !input.grants?.includes(domain) || !track) return {};
const norm = s => typeof s === "string" ? s.normalize("NFKC").toLowerCase().trim().replace(/\s+/g, " ") : "";
const title = norm(track.title), artist = norm(track.artist);
if (!title || !artist || !(track.seconds > 0 && track.seconds <= 3600)) return {};
function query(path, state) {
    return {sequence:true, request:{domain, path}, state};
}
function song(id, next) {
    return query("/api/song/lyric?id="+id+"&lv=-1&kv=-1&tv=-1&yv=-1&ytv=-1", {id, next});
}
if (!input.state) {
    const keyword = encodeURIComponent(track.title+" "+track.artist);
    return query("/api/search/get/web?s="+keyword+"&type=1&limit=20&offset=0", "search");
}
if (input.response == null) return {};
let data;
try { data = JSON.parse(input.response); } catch (_) { return {reason:"invalid_response"}; }
if (!data || typeof data !== "object" || Array.isArray(data)) return {reason:"invalid_response"};
// NetEase can return HTTP 200 with a rejection in the JSON body at either step.
const code = Number(data.code);
if ([405,429,503].includes(code)) {
    const seconds = Number(data.retryAfter ?? data.retry_after);
    return Number.isSafeInteger(seconds) && seconds > 0
        ? {reason:"throttled",retry_after:seconds} : {reason:"throttled"};
}
if (data.code != null && code !== 200) return {reason:"invalid_response"};

function timed(s) {
    return typeof s === "string" && /(?:^|\n)\s*\[\d{1,3}:[0-5]\d(?:[.:]\d+)?\]\s*[^\s[]/.test(s);
}
// A zero-length credit at the same timestamp can swallow the first word.
function dropCollidingCredits(yrc) {
    const lines = yrc.split(/\r?\n/);
    const sung = new Set();
    for (const line of lines) {
        const row = /^\[(\d+),[1-9]\d*\]\(\d+,\d+,\d+\)/.exec(line);
        if (row) sung.add(row[1]);
    }
    return lines.filter(line => {
        const credit = /^\[(\d+),0\]\(\d+,0,\d+\)\s*(?:作词|作曲|编曲|制作人|词|曲)\s*[:：]/.exec(line);
        return !credit || !sung.has(credit[1]);
    }).join("\n");
}
if (input.state !== "search") {
    if (code !== 200) return {reason:"invalid_response"};
    const words = data.yrc?.lyric, line = data.lrc?.lyric;
    const wordTimed = typeof words === "string" && /\[\d+,\d+\]\(\d+,\d+,\d+\)/.test(words);
    const yt = data.ytlrc?.lyric, lt = data.tlyric?.lyric;
    const wordPair = wordTimed && timed(yt), linePair = timed(line) && timed(lt);
    const supplement = input.purpose === "translation";
    // Never pair unrelated clocks. Local LRCs most often match the line edition.
    if (!data.nolyric && !data.uncollected) {
        if (linePair && (supplement || !wordPair)) return {lyric:line, translation:lt};
        if (wordPair) return {lyric:dropCollidingCredits(words), translation:yt};
        if (!supplement && (wordTimed || timed(line))) return {lyric:wordTimed ? dropCollidingCredits(words) : line};
    }
    // A second, identical catalog entry may contain a missing translation.
    const next = input.state.next;
    if (Number.isSafeInteger(next) && next > 0 && next !== input.state.id) return song(next);
    if (supplement && (wordTimed || timed(line))) return {reason:"missing_translation"};
    if (!data.nolyric && !data.uncollected && (words || line)) return {reason:"invalid_timeline"};
    return {};
}

const parts = s => s.split(/\s*[/、,;&]\s*/).filter(Boolean).sort();
const clean = s => norm(s).replace(/[「」『』"“”]/g, "").replace(/\s+/g, " ").trim();
const remaster = s => clean(s).replace(/\s*[(\[]?(?:\d{4}\s+)?remaster(?:ed)?(?: version)?(?: \d{4})?[)\]]?$/,"").trim();
const albumKey = s => remaster(s).replace(/\s+- single$/, "").replace(/\s/g, "");
const live = s => /\blive\b|演唱会|演唱會|现场版|現場版|ライブ盤/.test(norm(s));
const wanted = parts(artist);
const record = albumKey(track.album);
const rows = data?.result?.songs;
if (!Array.isArray(rows) && data.result?.songCount !== 0) return {reason:"invalid_response"};
let best, duplicate, tied = false;
for (const row of Array.isArray(rows) ? rows.slice(0,20) : []) {
    if (!Number.isSafeInteger(row?.id) || row.id <= 0) continue;
    const name = norm(row.name);
    if (!name || remaster(name) !== remaster(title)) continue;
    const names = row.artists || row.ar;
    if (!Array.isArray(names)) continue;
    const artists = names.map(a => norm(a?.name)).filter(Boolean);
    const credits = parts(artists.join("/"));
    if (!credits.length) continue;
    const duration = row.duration || row.dt;
    const delta = Math.abs(duration/1000-track.seconds);
    if (!Number.isFinite(duration) || duration <= 0 || delta > 3) continue;
    const album = (row.album || row.al)?.name;
    if (album && !live(title) && live(album) !== live(track.album)) continue;
    const sameAlbum = record && record === albumKey(album);
    const sameArtist = artists.includes(artist) || credits.join("|") === wanted.join("|") ||
        artists.some(a => a.endsWith("("+artist+")"));
    if (name !== title && !(sameArtist && sameAlbum && delta <= 1)) continue;
    if (!sameArtist && !(sameAlbum && delta <= 0.5 && credits.length >= 2 && credits.every(x => wanted.includes(x)))) continue;
    const rank = delta + (sameAlbum ? 0 : 4) + (sameArtist ? 0 : 8) + (name === title ? 0 : 2);
    const edition = JSON.stringify([name, duration, norm(album), artists]);
    if (!best || rank < best.rank) {
        best = {id:row.id, rank, edition};
        duplicate = undefined;
        tied = false;
    } else if (rank === best.rank && row.id !== best.id) {
        if (sameAlbum && sameArtist && name === title && edition === best.edition) duplicate = row.id;
        else tied = true;
    }
}
return best && !tied ? song(best.id, duplicate) : {};
