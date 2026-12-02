pragma ComponentBehavior: Bound
import QtQuick

ChoiceCard {
    id: card

    required property string name
    required property var colors

    readonly property list<string> strip: ["accent", "accent_alt", "red", "orange", "yellow", "green", "teal", "purple"]
    readonly property real padTop: 9
    readonly property real padBottom: 10
    readonly property real stripHeight: 9
    readonly property real stripGap: 7

    function role(name: string): color { return colors[name] ?? "transparent" }

    nameLine: label
    ground: card.role("bg")
    spinnerColour: card.role("fg")
    implicitWidth: Tokens.schemeCardWidth
    implicitHeight: padTop + label.implicitHeight + stripGap + stripHeight + padBottom

    Txt {
        id: label
        x: card.padX
        y: card.padTop
        width: card.nameEnd - x
        font.weight: Font.DemiBold
        elide: Text.ElideRight
        color: card.role("fg")
        text: card.name
    }
    Row {
        x: card.padX
        y: label.y + label.height + card.stripGap
        Repeater {
            model: card.strip
            RoundedBox {
                required property string modelData
                required property int index
                readonly property real end: card.stripHeight / 2
                width: (card.width - 2 * card.padX) / card.strip.length
                height: card.stripHeight
                topLeftRadius: index === 0 ? end : 0
                bottomLeftRadius: index === 0 ? end : 0
                topRightRadius: index === card.strip.length - 1 ? end : 0
                bottomRightRadius: index === card.strip.length - 1 ? end : 0
                color: card.role(modelData)
            }
        }
    }
}
