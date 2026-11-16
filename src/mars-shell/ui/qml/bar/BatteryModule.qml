pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: holder

    required property Topic battery
    readonly property alias module: power
    readonly property var info: battery.data
    readonly property bool shownNow: (info.present ?? false) && info.capacity !== undefined
    readonly property color tone: info.critical ? Theme.red : info.warning ? Theme.yellow : Theme.fg
    readonly property real gapBefore: 4

    visible: shownNow
    width: power.width + gapBefore
    height: power.height

    BarModule {
        id: power
        x: holder.gapBefore
        status: false
        padding: 4
        iconShown: holder.shownNow
        glyph: holder.info.glyph ?? ""
        hasText: true
        text: holder.info.capacity !== undefined ? holder.info.capacity + "%" : ""
        glyphColor: holder.tone
        textColor: holder.tone
        tooltip: holder.info.tooltip ?? ""
        leftClick: () => Shell.dispatch("toggle", "power")
    }
}
