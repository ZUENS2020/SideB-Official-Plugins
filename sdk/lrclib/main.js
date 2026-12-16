// The host grants one request per track. Keep album and duration local so a
// renamed compilation does not suppress valid matches.
const t = input.track;
const norm = s => typeof s === "string" ? s.normalize("NFKC").trim().toLowerCase().replace(/\s+/g, " ") : "";
if (!t || !norm(t.artist) || !norm(t.title) || !(t.seconds > 0 && t.seconds <= 3600)) return {};
if (input.response == null) {
    const query = "track_name=" + encodeURIComponent(t.title.trim()) + "&artist_name=" + encodeURIComponent(t.artist.trim());
    return {request:{domain:"lrclib.net",path:"/api/search?" + query}};
}
let payload;
try { payload = JSON.parse(input.response); } catch (_) { return {}; }
const rows = Array.isArray(payload) ? payload.slice(0,20) : [payload];
const hits = [];
const title = norm(t.title), artist = norm(t.artist), album = norm(t.album);
const live = s => /\blive\b|演唱会|演唱會|现场版|現場版|ライブ盤/.test(s);
for (const row of rows) {
    if (!row || row.instrumental || typeof row.syncedLyrics !== "string" ||
        norm(row.trackName) !== title || norm(row.artistName) !== artist ||
        !Number.isFinite(row.duration) || Math.abs(row.duration - t.seconds) > 2) continue;
    const record = norm(row.albumName);
    if (record && live(record) !== live(album) && !live(title)) continue;
    const text = row.syncedLyrics.trim();
    if (!/\[\d{1,3}:[0-5]\d(?:[.:]\d{1,3})?\]\s*[^\s\[]/.test(text)) continue;
    hits.push({text, same: !!album && album === record, delta: Math.abs(row.duration-t.seconds)});
}
hits.sort((a,b) => Number(b.same)-Number(a.same) || a.delta-b.delta);
const best = hits[0];
if (!best) return {};
if (hits.some(r => r.same === best.same && r.delta-best.delta < 0.25 && r.text !== best.text)) return {};
return {lyric: best.text};
