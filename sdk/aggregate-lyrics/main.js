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
if (input.state === "song") {
    if (!data || data.code !== 200 || data.nolyric || data.uncollected) return {};
    const words = data.yrc && data.yrc.lyric;
    const line = data.lrc && data.lrc.lyric;
    const wordTimed = typeof words === "string" && /\[\d+,\d+\]\(\d+,\d+,\d+\)/.test(words);
    if (!wordTimed && !timed(line)) return {};
    const trans = (wordTimed && data.ytlrc && timed(data.ytlrc.lyric)) ? data.ytlrc.lyric : data.tlyric && data.tlyric.lyric;
    return {lyric:wordTimed ? words : line, translation:timed(trans) ? trans : undefined};
}
const search = input.state === "search";
const rows = search ? data && data.result && data.result.songs : data;
let best, score = Infinity, tied = false;
for (const row of Array.isArray(rows) ? rows.slice(0,50) : []) {
    if (!row || norm(search ? row.name : row.trackName) !== title) continue;
    if (search && (!Number.isSafeInteger(row.id) || row.id <= 0)) continue;
    if (!search && (!timed(row.syncedLyrics) || row.instrumental)) continue;
    const names = search ? (row.artists || row.ar || []) : [{name:row.artistName}];
    if (!Array.isArray(names)) continue;
    const artists = names.map(a=>norm(a && a.name)).filter(Boolean);
    const parts = s => s.split(/\s*[/、,;&]\s*/).sort().join("|");
    if (!artists.includes(artist) && parts(artists.join("/")) !== parts(artist) &&
        !artists.some(a=>a.endsWith("("+artist+")"))) continue;
    const duration = search ? (row.duration || row.dt)/1000 : row.duration;
    const delta = Math.abs(duration-track.seconds);
    if (!(duration > 0 && delta <= 3)) continue;
    const album = search ? (row.album || row.al || {}).name : row.albumName;
    const live = s => /\blive\b|演唱会|演唱會|现场版|現場版|ライブ盤/.test(norm(s));
    if (album && !live(title) && live(album) !== live(track.album)) continue;
    const rank = delta + (norm(track.album) && norm(album) === norm(track.album) ? 0 : 4);
    if (rank < score) {best=row; score=rank; tied=false;}
    else if (rank === score && (search ? row.id !== best.id : row.syncedLyrics !== best.syncedLyrics)) tied=true;
}
if (!best || tied) return {};
if (!search) return {lyric:best.syncedLyrics};
return query(net, "/api/song/lyric?id="+best.id+"&lv=-1&kv=-1&tv=-1&yv=-1&ytv=-1", "song");
