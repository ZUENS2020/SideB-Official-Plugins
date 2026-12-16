const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const run = new Function('input', fs.readFileSync(path.join(__dirname,'../sdk/lrclib/main.js'),'utf8'));
const track = {title:'夜色 & Ω', artist:'歌手', album:'专辑', seconds:102};
const query = run({track}).request;
assert.equal(query.domain,'lrclib.net');
assert.equal(query.path,'/api/search?track_name='+encodeURIComponent(track.title)+'&artist_name='+encodeURIComponent(track.artist));
const row={trackName:track.title,artistName:track.artist,duration:102,albumName:'合集',syncedLyrics:'[00:02.00]Test'};
const match=(...rows)=>run({track,response:JSON.stringify(rows)}).lyric;
assert.equal(match(row),row.syncedLyrics);
for(const invalid of [{duration:109},{instrumental:true},{trackName:'夜色'}, {albumName:'Live 2020'}, {artistName:'Other'}, {syncedLyrics:'text'}, {syncedLyrics:'[00:00.00]'}]) {
 assert.equal(match({...row,...invalid}),undefined);
}
const alt={...row,syncedLyrics:'[00:03.00]Other'};
assert.equal(match(row,alt),undefined);
assert.equal(match(row,{...alt,albumName:track.album}),alt.syncedLyrics);
assert.deepEqual(run({track,response:'<error>'}),{});
console.log('LRCLIB checks passed');
