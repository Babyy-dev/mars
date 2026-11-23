pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: holder

    required property Topic battery
    readonly property alias module: power
    readonly property var info: battery.data
    readonly property bool shownNow: (info.present ?? false) && info.battery !== undefined
    readonly property color tone: Tokens.batteryTone(!!info.low, !!info.critical)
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
        text: holder.info.battery !== undefined ? holder.info.battery + "%" : ""
        glyphColor: holder.tone
        textColor: holder.tone
        tooltip: Format.laptopTooltip(holder.info)
        leftClick: () => Shell.dispatch("toggle", "power")
    }
}
