pragma ComponentBehavior: Bound
import QtQuick

LockCanvas {
    id: lock

    onConnectedChanged: Shell.setShown("lock", connected)

    property Topic nowTopic: Topic { name: lock.connected ? "media.now" : "" }
    property Topic lyricsTopic: Topic { name: lock.connected ? "media.lyrics" : "" }
    property Topic wave: Topic { name: lock.connected && nowBar.playing ? "media.wave" : "" }
    property PlayClock clock: PlayClock { source: lock.nowTopic; following: lock.connected }

    NowBar {
        id: nowBar
        now: lock.nowTopic.data
        lyrics: lock.lyricsTopic.data
        levels: lock.wave.value ?? []
        position: lock.clock.position
        canSeek: lock.clock.known && lock.nowTopic.data.seekable === true && (lock.nowTopic.data.can ?? {}).seek === true
        onActed: cmd => Core.call("media.control", { cmd: cmd }, Core.logged("lock: " + cmd))
        onScrubbed: seconds => lock.clock.scrub(seconds)
        onReleased: seconds => lock.clock.seekTo(seconds, true)
    }
}
