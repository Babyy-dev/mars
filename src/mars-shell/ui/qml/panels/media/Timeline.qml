pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: timeline

    required property PlayClock clock
    required property bool canSeek
    required property color accent
    required property var levels
    required property bool hearing

    function clockText(seconds: real): string {
        const s = Math.max(0, Math.floor(seconds))
        const two = n => String(n).padStart(2, "0")
        const hours = Math.floor(s / 3600)
        return hours > 0 ? `${hours}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`
    }

    topPadding: Tokens.mediaSeekAbove

    Item {
        width: timeline.width
        height: seek.implicitHeight

        MusicWave {
            anchors.fill: parent
            lineY: seek.lineY
            levels: timeline.levels
            active: timeline.hearing
            played: seek.fraction
            color: timeline.accent
        }
        SeekBar {
            id: seek
            objectName: "media.seek"
            anchors.fill: parent
            enabled: timeline.canSeek
            length: timeline.clock.length
            value: timeline.clock.position
            color: timeline.accent
            onScrubbing: v => timeline.clock.scrub(v)
            onReleased: v => timeline.clock.seekTo(v, true)
        }
    }

    Item {
        width: timeline.width
        height: elapsed.implicitHeight
        Txt {
            id: elapsed
            role: "caption"
            num: true
            text: timeline.clockText(seek.shown)
        }
        Txt {
            anchors.right: parent.right
            role: "caption"
            num: true
            text: "-" + timeline.clockText(timeline.clock.length - seek.shown)
        }
    }
}
