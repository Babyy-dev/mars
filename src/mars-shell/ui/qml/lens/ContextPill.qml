pragma ComponentBehavior: Bound
import QtQuick

Appear {
    id: context

    required property Lens lens
    required property rect around
    property var choices: []
    readonly property int edge: 16
    readonly property int above: 16
    readonly property int below: 22
    readonly property int topLimit: 84
    readonly property bool fitsAbove: around.y - above - height > topLimit
    signal chose(string name)

    x: Math.min(Math.max(around.x + around.width / 2 - width / 2, edge), lens.width - width - edge)
    y: fitsAbove ? around.y - above - height : around.y + around.height + below
    origin: fitsAbove ? Qt.point(0.5, 1) : Qt.point(0.5, 0)
    lift: fitsAbove ? 6 : -6
    shrink: 0.92

    Glass {
        pill: true
        packed: true
        inset: 4
        Row {
            spacing: 2
            Repeater {
                model: context.choices
                Button {
                    required property string modelData
                    objectName: "lens.context." + modelData
                    rounded: true
                    text: modelData
                    onClicked: context.chose(modelData)
                }
            }
        }
    }
}
