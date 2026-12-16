// Side B supplies metadata but no media path.
const artist = input.track?.artist?.split(" / ")[0]?.trim();
if (!artist) return { message: "所选歌曲没有艺人标签" };
return { message: "已筛选 " + artist, search: "artist:" + artist };
