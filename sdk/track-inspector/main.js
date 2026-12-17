// No global state and no APIs with side effects. Host actions are shown as
// native controls. Only a click by the user may execute one.
const badge = input.playback.playing ? "播放中" : input.queue.count ? "已暂停" : "";
if (input.event !== "ui.open") return {badge};
if (input.selection) return {title:"所选歌曲",summary:input.selection.count+" 首",rows:input.selection.tracks.slice(0,6).map(t=>({label:t.title.slice(0,22),value:t.artist.slice(0,30)}))};
if (input.group) return {title:input.group.name,summary:input.group.count+" 首"};
if (input.cache) return {title:"歌词缓存",summary:input.cache.count+" 个文件"};
if (input.target === "settings") {
    return {
        title: "资料库概览", summary: "本地歌曲与播放列表", badge,
        rows: [
            {label:"歌曲", value:String(input.library.tracks)},
            {label:"播放列表", value:String(input.library.playlists)},
            {label:"队列", value:String(input.queue.count)}
        ],
        actions:[{kind:"navigate",label:"查看歌曲",value:"songs"}]
    };
}
const song = input.track;
if (!song) return {title:"尚未选择歌曲",summary:"请选择本地歌曲后再打开信息卡。",actions:[{kind:"navigate",label:"主页",value:"home"}]};
const time = Math.round(song.seconds);
const show = text => String(text || "—").replace(/[\r\n\t]/g," ").slice(0,130);
const rows = [
    {label:"艺人", value:show(song.artist)},
    {label:"专辑", value:show(song.album)},
    {label:"时长", value:Math.floor(time/60)+":"+String(time%60).padStart(2,"0")},
    {label:"播放次数", value:String(song.plays)}
];
if (input.target !== "track") {
    rows.push({label:"歌词",value:input.lyrics.timed ? (input.lyrics.bilingual ? "双语时间轴":"同步时间轴") : input.lyrics.count ? "纯文本" : "未加载"});
}
const actions=[{kind:"navigate",label:"浏览专辑",value:"albums"}];
if (song.artist) actions.unshift({kind:"search",label:"同一艺人",value:"artist:"+show(song.artist)});
return {title:show(song.title).slice(0,68), summary:song.favorite ? "已加入喜欢的歌曲" : "曲目信息",badge,rows,actions};
