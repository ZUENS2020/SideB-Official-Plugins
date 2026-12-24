// SPDX-License-Identifier: AGPL-3.0-only
// The host checks the domain before each request, including the title-only retry.
const t = input.track;
const norm = s => typeof s === "string" ? s.normalize("NFKC").trim().toLowerCase().replace(/\s+/g, " ") : "";
if (input.protocol !== 2 || input.sourceId !== "lrclib" || input.purpose === "translation") return {};
if (!t || !norm(t.artist) || !norm(t.title) || !(t.seconds > 0 && t.seconds <= 3600)) return {};
function search(withArtist) {
    const title = "track_name=" + encodeURIComponent(t.title.trim());
    const artist = withArtist ? "&artist_name=" + encodeURIComponent(t.artist.trim()) : "";
    return {sequence:true, request:{domain:"lrclib.net", path:"/api/search?"+title+artist}, state:withArtist ? "artist" : "title"};
}
if (input.response == null && !input.state) return search(true);
if (input.response == null) return {};
let payload;
try { payload = JSON.parse(input.response); } catch (_) { return {reason:"invalid_response"}; }
if (!Array.isArray(payload) && typeof payload?.trackName !== 'string') return {reason:"invalid_response"};
const rows = Array.isArray(payload) ? payload.slice(0,50) : [payload];
const parts = s => s.split(/\s*[/、,;&]\s*/).filter(Boolean).sort();
const albumKey = s => norm(s).replace(/\s+- single$/, "");
const title = norm(t.title), artist = norm(t.artist), album = albumKey(t.album);
const wanted = parts(artist);
if (input.state === "artist" && !rows.length && wanted.length > 1) return search(false);
const live = s => /\blive\b|演唱会|演唱會|现场版|現場版|ライブ盤/.test(s);
const hits = [];
let untimed = false;
for (const row of rows) {
    if (!row || row.instrumental || typeof row.syncedLyrics !== "string" || norm(row.trackName) !== title ||
        !Number.isFinite(row.duration) || row.duration <= 0) continue;
    const delta = Math.abs(row.duration-t.seconds);
    if (delta > 2) continue;
    const record = albumKey(row.albumName);
    if (record && live(record) !== live(album) && !live(title)) continue;
    const same = !!album && album.replace(/\s/g,"") === record.replace(/\s/g,"");
    const performer = norm(row.artistName);
    const credits = parts(performer);
    const exact = performer === artist || credits.join("|") === wanted.join("|");
    if (!exact) {
        // Localized cast listings require a matching numbered release and clock.
        const suffix = album.match(/[a-z][a-z ]{7,}\s+\d{2,}$/);
        const cast = /[^\x00-\x7f]/.test(artist) && /\bcv[:.]/.test(performer)
            && suffix && record.endsWith(" "+suffix[0]) && delta <= 0.1;
        const subset = same && delta <= 0.5 && credits.length >= 2 && credits.every(x => wanted.includes(x));
        if (!cast && !subset) continue;
    }
    const text = row.syncedLyrics.trim();
    if (!/(?:^|\n)\s*\[\d{1,3}:[0-5]\d(?:[.:]\d{1,3})?\]\s*[^\s\[]/.test(text)) {
        untimed = true;
        continue;
    }
    hits.push({text, score:delta + (exact ? 0 : 8) + (same ? 0 : 4)});
}
hits.sort((a,b) => a.score-b.score);
const best = hits[0];
if (!best && untimed) return {reason:"invalid_timeline"};
if (!best || hits.some(r => r.score-best.score < 0.25 && r.text !== best.text)) return {};
return {lyric:best.text};
