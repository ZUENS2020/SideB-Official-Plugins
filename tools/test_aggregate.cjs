const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const run = new Function('input', fs.readFileSync(path.join(__dirname, '../sdk/aggregate-lyrics/main.js'), 'utf8'));
const track = {title:'Echo', artist:'A / B / C', album:'Night Sessions 03', seconds:240};
const row = {id:1, name:'Echo', artists:[{name:'A'}, {name:'B'}], album:{name:track.album}, duration:240000};
function search(t, ...songs) {
    return run({protocol:2, sourceId:'netease', grants:['music.163.com'], track:t,
        state:'search', response:JSON.stringify({result:{songs}})}).request;
}
assert.ok(search(track,row));
for (const override of [
    {duration:240800}, {artists:[{name:'A'}]}, {artists:[{name:'A'},{name:'D'}]},
    {album:{name:'Another'}}, {name:'Echo (Live)'}, {name:'Echo (Instrumental)'}
]) assert.equal(search(track,{...row,...override}),undefined);
const pair = {...track,artist:'A / B'};
assert.ok(search(pair,row,{...row,id:2}));
assert.ok(search(pair,{...row,name:'Echo (2021 Remastered Version)',duration:240500}));
assert.equal(search(pair,{...row,name:'Echo (Remastered)',duration:242000}),undefined);
assert.equal(search(pair,{...row,album:{name:'Live 2020'}}),undefined);
assert.equal(search(pair,row,{...row,id:2,artists:[{name:'B'},{name:'A'}]}),undefined);
const request = {protocol:2,sourceId:'lrclib',grants:['lrclib.net'],track:{...pair,artist:'甲 / 乙',album:'作品 Night Sessions 03'}};
const fallback=run({...request,state:'lrclib',response:'[]'});
assert.equal(fallback.request.path,'/api/search?track_name=Echo');
const song={trackName:'Echo', artistName:'Character (CV: Artist)',albumName:'Series Night Sessions 03',duration:240,syncedLyrics:'[00:01.00]Test'};
const match=(...rows)=>run({...request,state:fallback.state,response:JSON.stringify(rows)});
assert.equal(match(song).lyric,song.syncedLyrics);
for(const override of [{duration:241},{artistName:'Cover'},{albumName:'Other Night Sessions 04'},{instrumental:true}])
    assert.deepEqual(match({...song,...override}),{});
assert.deepEqual(match(song,{...song,syncedLyrics:'[00:02.00]Other'}),{});
assert.deepEqual(match(),{});
const credit = '[0,0](0,0,0) 作曲 : Artist';
const vocal = '[0,1200](0,500,0)Hello(500,700,0) world';
const yrc = lyric => run({protocol:2, sourceId:'netease', grants:['music.163.com'], track,
    state:'song', response:JSON.stringify({code:200, yrc:{lyric}})}).lyric;
assert.equal(yrc(credit+'\r\n'+vocal),vocal);
assert.equal(yrc(credit+'\n[800,500](800,500,0)Hello'),credit+'\n[800,500](800,500,0)Hello');
assert.equal(yrc('[0,0](0,0,0)Yeah\n'+vocal),'[0,0](0,0,0)Yeah\n'+vocal);
console.log('Aggregate matching checks passed');
