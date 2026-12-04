pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: clock

    required property Topic source
    property bool following: false
    property real position: 0
    property bool scrubbing: false
    property real seekTarget: 0

    readonly property var now: source.data
    readonly property real length: now.length ?? 0
    readonly property bool known: length > 0 && now.position !== undefined && now.position !== null
    readonly property bool canSeek: known && now.seekable === true && (now.can ?? {}).seek === true
    readonly property bool playing: now.rate === 1
    readonly property bool holding: hold.running

    function reported(): real {
        const since = playing ? (Date.now() - now.position_ts) / 1000 : 0
        return Math.max(0, Math.min(length, now.position + since))
    }

    function sync(): void {
        if (holding || scrubbing)
            return
        position = known ? reported() : 0
        roll()
    }

    function roll(): void {
        run.stop()
        if (!following || !playing || !known || scrubbing)
            return
        run.from = position
        run.to = length
        run.duration = Math.max(0, (length - position) * 1000)
        run.start()
    }

    function scrub(seconds: real): void {
        scrubbing = true
        run.stop()
        position = seconds
    }

    function seekTo(seconds: real, atOnce: bool): void {
        scrubbing = false
        position = Math.max(0, Math.min(length, seconds))
        hold.restart()
        seekTarget = position
        if (atOnce)
            commitSeek()
        else
            settle.restart()
        roll()
    }

    function commitSeek(): void {
        settle.stop()
        Core.call("media.seek", { pos: seekTarget }, Core.logged("media: seek"))
        hold.restart()
    }

    onFollowingChanged: sync()

    property Connections changes: Connections {
        target: clock.source
        function onChanged() { clock.sync() }
    }

    property NumberAnimation run: NumberAnimation {
        target: clock
        property: "position"
    }

    property Timer hold: Timer {
        interval: Tokens.mediaSeekHoldMs
        onTriggered: clock.sync()
    }

    property Timer anchor: Timer {
        interval: Tokens.mediaClockAnchorMs
        repeat: true
        running: clock.following && clock.playing && clock.known && !clock.scrubbing
        onTriggered: clock.sync()
    }

    property Timer settle: Timer {
        interval: Tokens.mediaSeekSettleMs
        onTriggered: clock.commitSeek()
    }
}
