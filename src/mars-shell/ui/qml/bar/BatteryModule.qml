pragma ComponentBehavior: Bound
import QtQuick

BarModule {
    id: power

    required property Topic battery
    required property Topic awake
    readonly property Item module: power
    readonly property var info: battery.data
    readonly property bool shownNow: (info.present ?? false) && info.battery !== undefined
    readonly property color tone: Tokens.batteryTone(!!info.low, !!info.critical)
    readonly property bool awakeOn: !!awake.data.on
    readonly property real awakeUntil: awake.data.until ?? 0
    readonly property string awakeTip: awakeUntil > 0 ? "Awake until " + Format.timeOfDay(new Date(awakeUntil * 1000))
                                                      : "Awake until you turn it off"

    BarLayout.extraBefore: Tokens.barBatteryGap
    visible: shownNow
    status: false
    iconShown: shownNow
    glyph: info.glyph ?? ""
    icon: awakeOn ? cup : null
    hasText: true
    text: info.battery !== undefined ? info.battery + "%" : ""
    glyphColor: tone
    textColor: tone
    tooltip: awakeOn ? Format.laptopTooltip(info) + "\n" + awakeTip : Format.laptopTooltip(info)
    leftClick: () => Shell.dispatch("toggle", "power")

    Component {
        id: cup
        CoffeeCup {
            size: Tokens.barCupSize
            level: (power.info.battery ?? 0) / 100
            color: power.tone
        }
    }
}
