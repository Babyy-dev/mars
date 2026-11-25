pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: holder

    required property Topic battery
    required property Topic awake
    readonly property alias module: power
    readonly property var info: battery.data
    readonly property bool shownNow: (info.present ?? false) && info.battery !== undefined
    readonly property color tone: Tokens.batteryTone(!!info.low, !!info.critical)
    readonly property real gapBefore: 4
    readonly property int cupSize: 13
    readonly property bool awakeOn: !!awake.data.on
    readonly property real awakeUntil: awake.data.until ?? 0
    readonly property string awakeTip: awakeUntil > 0 ? "Awake until " + Format.timeOfDay(new Date(awakeUntil * 1000))
                                                      : "Awake until you turn it off"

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
        icon: holder.awakeOn ? cup : null
        hasText: true
        text: holder.info.battery !== undefined ? holder.info.battery + "%" : ""
        glyphColor: holder.tone
        textColor: holder.tone
        tooltip: holder.awakeOn ? Format.laptopTooltip(holder.info) + "\n" + holder.awakeTip : Format.laptopTooltip(holder.info)
        leftClick: () => Shell.dispatch("toggle", "power")
    }

    Component {
        id: cup
        CoffeeCup {
            size: holder.cupSize
            level: (holder.info.battery ?? 0) / 100
            color: holder.tone
        }
    }
}
