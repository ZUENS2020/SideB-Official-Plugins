const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const execute = new Function('input', fs.readFileSync(path.join(__dirname,'../sdk/lrclib/main.js'),'utf8'));
const run = input => execute({protocol:2,sourceId:'lrclib',...input});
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
assert.deepEqual(run({track,response:'<error>'}),{reason:'invalid_response'});
assert.deepEqual(run({track,response:'[]'}),{});
assert.deepEqual(run({track,response:JSON.stringify([{...row,syncedLyrics:'no timing'}])}),{reason:'invalid_timeline'});

{
const pair={title:'Echo',seconds:240};
const request = {protocol:2,sourceId:'lrclib',grants:['lrclib.net'],track:{...pair,artist:'甲 / 乙',album:'作品 Night Sessions 03'}};
const fallback=run({...request,state:'artist',response:'[]'});
assert.equal(fallback.request.path,'/api/search?track_name=Echo');
const song={trackName:'Echo', artistName:'Character (CV: Artist)',albumName:'Series Night Sessions 03',duration:240,syncedLyrics:'[00:01.00]Test'};
const match=(...rows)=>run({...request,state:fallback.state,response:JSON.stringify(rows)});
assert.equal(match(song).lyric,song.syncedLyrics);
for(const override of [{duration:241},{artistName:'Cover'},{albumName:'Other Night Sessions 04'},{instrumental:true}])
    assert.deepEqual(match({...song,...override}),{});
assert.deepEqual(match(song,{...song,syncedLyrics:'[00:02.00]Other'}),{});
assert.deepEqual(match(),{});
}
assert.deepEqual(run({track, purpose:'translation'}), {});
assert.deepEqual(run({track, sourceId:'netease'}), {});
assert.deepEqual(run({track, state:'title', response:null}), {});
assert.equal(match(row,{...alt,duration:102.05}), undefined);
console.log('LRCLIB matching and isolation checks passed');
