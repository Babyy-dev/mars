pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row
    required property SoundNames names
    required property string label
    required property string unit
    required property var range
    required property real current
    signal moved(real value)

    readonly property real low: range ? range[0] : 0
    readonly property real high: range ? range[1] : 1
    readonly property bool logScale: names.logScale(unit) && low > 0
    readonly property real fraction: logScale ? Math.log(current / low) / Math.log(high / low) : (current - low) / (high - low)
    property bool dragging: false
    property real dragged: 0

    function valueAt(share: real): real {
        const v = logScale ? low * Math.pow(high / low, share) : low + share * (high - low)
        return names.rounded(unit, v)
    }

    title: label
    size: "short"
    value: names.shown(unit, dragging ? dragged : row.current)
    valueNum: true
    below: Component {
        RowSlider {
            id: slider
            from: 0; to: 1; step: 0.01
            onDraggingChanged: row.dragging = dragging
            onMoved: share => {
                row.dragged = row.valueAt(share)
                row.moved(row.dragged)
            }
            Binding on value { value: row.fraction; when: !slider.dragging }
        }
    }
}
