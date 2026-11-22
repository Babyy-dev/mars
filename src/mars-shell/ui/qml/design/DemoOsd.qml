pragma ComponentBehavior: Bound
import QtQuick

Appear {
    id: osd

    required property string kind
    required property real level

    readonly property bool levelled: lastKind === "volume" || lastKind === "mute" || lastKind === "brightness"
    readonly property real pillWidth: 104
    readonly property real pillHeight: 22
    readonly property real track: 3
    readonly property real side: 9
    readonly property real glyphRoom: 22
    readonly property list<real> titleLines: [34, 22]
    readonly property bool playing: lastKind === "next" || lastKind === "previous" || lastKind === "play" || lastKind === "pause"
    readonly property var glyphs: ({
        volume: Tokens.glyphSound, mute: Tokens.glyphSoundMute, brightness: Tokens.glyphBrightness, mic: Tokens.glyphMic, "mic-off": Tokens.glyphMicOff,
        touchpad: Tokens.glyphTrackpad, "touchpad-off": Tokens.glyphTouchpadOff, next: Tokens.glyphSkipNext, previous: Tokens.glyphSkipPrevious,
        play: Tokens.glyphPlay, pause: Tokens.glyphPause
    })
    readonly property var words: ({ mic: "On", "mic-off": "Off", touchpad: "On", "touchpad-off": "Off" })
    property string lastKind

    shown: kind !== ""
    origin: Qt.point(0.5, 1)
    onKindChanged: if (kind !== "") lastKind = kind

    Spring { id: filled; feel: Feels.glide; target: osd.level }

    SketchSurface {
        implicitWidth: osd.pillWidth
        implicitHeight: osd.pillHeight
        radius: height / 2

        Glyph {
            x: osd.side
            anchors.verticalCenter: parent.verticalCenter
            text: osd.glyphs[osd.lastKind] ?? ""
            font.pixelSize: Tokens.secondary
            color: Theme.fg
        }
        SketchLine {
            id: track
            visible: osd.levelled
            x: osd.glyphRoom
            anchors.verticalCenter: parent.verticalCenter
            length: parent.width - x - osd.side
            thick: osd.track
            color: Theme.alpha(Theme.fg, Tokens.selected)
            SketchLine {
                length: track.length
                thick: track.thick
                color: osd.lastKind === "mute" ? Theme.alpha(Theme.fg, Tokens.tertiaryAlpha) : Theme.fg
                transform: Scale { xScale: Tokens.unit(filled.value) }
            }
        }
        Txt {
            visible: !osd.levelled
            x: osd.glyphRoom
            anchors.verticalCenter: parent.verticalCenter
            text: osd.words[osd.lastKind] ?? ""
            role: "caption"
            color: Theme.fg
        }
        Row {
            visible: osd.playing
            x: osd.glyphRoom
            anchors.verticalCenter: parent.verticalCenter
            spacing: osd.track
            Repeater {
                model: osd.titleLines
                SketchLine {
                    required property real modelData
                    anchors.verticalCenter: parent.verticalCenter
                    length: modelData
                    thick: osd.track
                }
            }
        }
    }
}
