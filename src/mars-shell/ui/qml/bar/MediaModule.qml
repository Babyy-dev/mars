pragma ComponentBehavior: Bound
import QtQuick

Reveal {
    id: reveal

    required property Topic media
    required property bool locked
    readonly property alias module: mediaModule
    readonly property string status: media.data.status ?? ""
    readonly property bool on: (media.data.bar_label ?? "") !== "" && (status === "Playing" || status === "Paused")
    readonly property real titleMaxWidth: 240
    property string label: ""
    property string tip: ""
    property bool playing: false

    slideRight: true
    keepRoom: true
    open: on
    onOnChanged: refresh()

    function refresh(): void {
        if (!on)
            return
        label = media.data.bar_label
        playing = status === "Playing"
        const d = media.data
        tip = d.bar_tooltip ?? [d.raw_title ?? d.title, d.subtitle, d.identity].filter(x => x).join("\n")
    }

    Connections {
        target: reveal.media
        function onChanged() { reveal.refresh() }
    }

    BarModule {
        id: mediaModule
        status: false
        padding: 4
        iconShown: reveal.revealed
        opacity: reveal.playing ? 1 : Tokens.pausedAlpha
        tooltip: reveal.tip
        implicitWidth: mediaRow.implicitWidth + 2 * padding
        leftClick: () => Shell.dispatch("toggle", "media")
        middleClick: () => Core.call("media.control", { cmd: "play-pause" })
        wheelStep: direction => Core.call("media.control", { cmd: direction > 0 ? "next" : "previous" })
        Row {
            id: mediaRow
            x: mediaModule.padding
            height: parent.height
            Glyph {
                height: parent.height
                text: Tokens.glyphMusic
                color: Theme.fg
                font.pixelSize: Tokens.secondary
                rightPadding: Tokens.controlGap
            }
            Marquee {
                anchors.verticalCenter: parent.verticalCenter
                maxWidth: reveal.titleMaxWidth
                text: reveal.label
                running: reveal.playing && !reveal.locked
                font.pixelSize: Tokens.secondary
            }
        }
    }
}
