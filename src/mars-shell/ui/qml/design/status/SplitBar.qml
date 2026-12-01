pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: bar

    property var parts: []

    readonly property real thick: 22
    readonly property real corner: Tokens.small
    readonly property real gap: 2
    readonly property real least: 3
    readonly property real textPad: 8
    readonly property real legendGap: 10
    readonly property real legendSpacing: 18
    readonly property real swatch: 10
    readonly property real swatchCorner: 3
    readonly property real mediumAlpha: 0.62
    readonly property real lightAlpha: 0.36
    readonly property real plainAlpha: 0.1
    readonly property int firstShown: parts.findIndex(part => part.value > 0)
    readonly property int lastShown: parts.reduce((last, part, at) => part.value > 0 ? at : last, -1)
    readonly property var places: {
        const shown = parts.filter(part => part.value > 0)
        const total = shown.reduce((sum, part) => sum + part.value, 0)
        const room = width - gap * Math.max(0, shown.length - 1)
        let at = 0
        return parts.map(part => {
            if (!(part.value > 0))
                return { x: Math.min(at, width), width: 0 }
            const wide = Math.max(least, total > 0 ? room * part.value / total : 0)
            const place = { x: at, width: Math.min(wide, width - at) }
            at += wide + gap
            return place
        })
    }

    function fillOf(look: string): color {
        return look === "strong" ? Theme.accent
             : look === "medium" ? Theme.alpha(Theme.accent, mediumAlpha)
             : look === "light" ? Theme.alpha(Theme.accent, lightAlpha)
             : Theme.alpha(Theme.fg, plainAlpha)
    }
    function inkOf(look: string): color {
        return look === "strong" || look === "medium" ? Theme.bg : Theme.fg
    }

    implicitHeight: thick + (legend.visible ? legendGap + legend.implicitHeight : 0)

    Repeater {
        model: bar.parts.length
        Item {
            id: part
            required property int index
            readonly property var about: bar.parts[index] ?? ({})
            readonly property var place: bar.places[index] ?? ({ x: 0, width: 0 })
            readonly property real leftRadius: index === bar.firstShown ? bar.corner : 0
            readonly property real rightRadius: index === bar.lastShown ? bar.corner : 0
            x: start.value
            width: Math.max(0, end.value - start.value)
            height: bar.thick
            clip: true
            Spring { id: start; feel: Feels.glide; target: part.place.x }
            Spring { id: end; feel: Feels.glide; target: part.place.x + part.place.width }
            RoundedBox {
                width: part.width
                height: parent.height
                visible: part.about.look !== "hatched"
                topLeftRadius: part.leftRadius
                bottomLeftRadius: part.leftRadius
                topRightRadius: part.rightRadius
                bottomRightRadius: part.rightRadius
                color: bar.fillOf(part.about.look ?? "")
            }
            Hatch {
                width: part.place.width
                height: parent.height
                visible: part.about.look === "hatched"
                leftRadius: part.leftRadius
                rightRadius: part.rightRadius
            }
            Txt {
                x: bar.textPad
                height: parent.height
                visible: implicitWidth + 2 * bar.textPad <= part.place.width
                role: "caption"
                num: true
                font.weight: Font.DemiBold
                color: bar.inkOf(part.about.look ?? "")
                text: part.about.text ?? ""
            }
        }
    }

    Flow {
        id: legend
        y: bar.thick + bar.legendGap
        width: bar.width
        visible: bar.parts.length > 0
        spacing: bar.legendSpacing
        Repeater {
            model: bar.parts.length
            Row {
                id: entry
                required property int index
                readonly property var about: bar.parts[index] ?? ({})
                spacing: Tokens.controlGap
                Item {
                    width: bar.swatch
                    height: bar.swatch
                    anchors.verticalCenter: parent.verticalCenter
                    RoundedBox {
                        anchors.fill: parent
                        visible: entry.about.look !== "hatched"
                        radius: bar.swatchCorner
                        color: bar.fillOf(entry.about.look ?? "")
                    }
                    Hatch {
                        anchors.fill: parent
                        visible: entry.about.look === "hatched"
                        leftRadius: bar.swatchCorner
                        rightRadius: bar.swatchCorner
                    }
                }
                Txt {
                    role: "meta"
                    color: Theme.fg
                    text: entry.about.name ?? ""
                }
                Txt {
                    role: "meta"
                    num: true
                    text: entry.about.text ?? ""
                }
            }
        }
    }
}
