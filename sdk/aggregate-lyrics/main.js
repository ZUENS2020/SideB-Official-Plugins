// AGPL-3.0-only. Only send title + artist, then the selected public ID.
const net = "music.163.com", lrc = "lrclib.net";
const track = input.track;
const selected = input.sourceId === "netease" ? net : input.sourceId === "lrclib" ? lrc : null;
if (input.protocol !== 2 || !selected || !input.grants.includes(selected)) return {};
const norm = s => String(s || "").normalize("NFKC").toLowerCase().trim().replace(/\s+/g, " ");
const title = norm(track.title), artist = norm(track.artist);
if (!title || !artist || !(track.seconds > 0)) return {};
const enc = encodeURIComponent;
function query(domain, path, state) {
    return {sequence:true, request:{domain,path}, state};
}
if (!input.state) {
    if (selected === lrc) {
        return query(lrc, "/api/search?track_name="+enc(track.title)+"&artist_name="+enc(track.artist), "lrclib");
    }
    return query(net, "/api/search/get/web?s="+enc(track.title+" "+track.artist)+"&type=1&limit=20&offset=0", "search");
}
const data = input.response ? JSON.parse(input.response) : null;
function timed(s) {
    return typeof s === "string" && /(?:^|\n)\s*\[\d{1,3}:\d\d(?:[.:]\d+)?\]\s*[^\s[]/.test(s);
}
// A zero-length credit at the same timestamp would swallow the first sung word.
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
if (input.state === "song") {
    if (!data || data.code !== 200 || data.nolyric || data.uncollected) return {};
    const words = data.yrc && data.yrc.lyric;
    const line = data.lrc && data.lrc.lyric;
    const wordTimed = typeof words === "string" && /\[\d+,\d+\]\(\d+,\d+,\d+\)/.test(words);
    if (!wordTimed && !timed(line)) return {};
    const trans = (wordTimed && data.ytlrc && timed(data.ytlrc.lyric)) ? data.ytlrc.lyric : data.tlyric && data.tlyric.lyric;
    return {lyric:wordTimed ? dropCollidingCredits(words) : line, translation:timed(trans) ? trans : undefined};
}
const search = input.state === "search";
const rows = search ? data && data.result && data.result.songs : data;
const parts = s => s.split(/\s*[/、,;&]\s*/).filter(Boolean).sort();
const clean = s => norm(s).replace(/[「」『』"“”]/g, "").replace(/\s+/g, " ").trim();
const remaster = s => clean(s).replace(/\s*[(\[]?(?:\d{4}\s+)?remaster(?:ed)?(?: version)?(?: \d{4})?[)\]]?$/,"").trim();
const albumKey = s => remaster(s).replace(/\s+- single$/, "");
const live = s => /\blive\b|演唱会|演唱會|现场版|現場版|ライブ盤/.test(norm(s));
const wanted = parts(artist);
const record = albumKey(track.album);
let best, score = Infinity, tied = false;
for (const row of Array.isArray(rows) ? rows.slice(0,50) : []) {
    if (!row) continue;
    const name = norm(search ? row.name : row.trackName);
    if (!name || remaster(name) !== remaster(title)) continue;
    if (search && (!Number.isSafeInteger(row.id) || row.id <= 0)) continue;
    if (!search && (!timed(row.syncedLyrics) || row.instrumental)) continue;
    const names = search ? (row.artists || row.ar || []) : [{name:row.artistName}];
    if (!Array.isArray(names)) continue;
    const artists = names.map(a=>norm(a && a.name)).filter(Boolean);
    const credits = parts(artists.join("/"));
    if (!credits.length) continue;
    const duration = search ? (row.duration || row.dt)/1000 : row.duration;
    const delta = Math.abs(duration-track.seconds);
    if (!(duration > 0 && delta <= 3)) continue;
    const album = search ? (row.album || row.al || {}).name : row.albumName;
    if (album && !live(title) && live(album) !== live(track.album)) continue;
    const sameAlbum = record && record.replace(/\s/g,"") === albumKey(album).replace(/\s/g,"");
    const sameArtist = artists.includes(artist) || credits.join("|") === wanted.join("|") ||
        artists.some(a=>a.endsWith("("+artist+")"));
    if (name !== title && !(sameArtist && sameAlbum && delta <= 1)) continue;
    if (!sameArtist) {
        // Incomplete ensemble credits require a matching album and clock.
        const subset = sameAlbum && credits.length >= 2 && credits.every(x=>wanted.includes(x));
        // Localized cast listings can share a distinctive numbered release suffix.
        const suffix = record.match(/[a-z][a-z ]{7,}\s+\d{2,}$/);
        const localized = !search && /[^\x00-\x7f]/.test(artist) && /\bcv[:.]/.test(artists.join(" "))
            && suffix && albumKey(album).endsWith(" "+suffix[0]) && delta <= 0.1;
        if (delta > 0.5 || (!subset && !localized)) continue;
    }
    const rank = delta + (sameAlbum ? 0 : 4) + (sameArtist ? 0 : 8) + (name === title ? 0 : 2);
    if (rank < score) {best=row; score=rank; tied=false;}
    else if (rank === score) {
        // Multiple catalog IDs for the same recording are common.
        const duplicate = search && sameAlbum && sameArtist && name === title &&
            row.duration === best.duration && row.name === best.name &&
            norm((best.album || best.al || {}).name) === norm(album) &&
            JSON.stringify((best.artists || best.ar).map(a=>a.name)) === JSON.stringify(names.map(a=>a.name));
        if (search ? row.id !== best.id && !duplicate : row.syncedLyrics !== best.syncedLyrics) tied=true;
    }
}
if (!best && input.state === "lrclib" && Array.isArray(rows) && rows.length === 0 && wanted.length > 1)
    return query(lrc, "/api/search?track_name="+enc(track.title), "title");
if (!best || tied) return {};
if (!search) return {lyric:best.syncedLyrics};
return query(net, "/api/song/lyric?id="+best.id+"&lv=-1&kv=-1&tv=-1&yv=-1&ytv=-1", "song");
