pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property real position
    property real from: 0
    property real to: 1
    property real step: 0.01
    readonly property RowSlider slider: belowItem as RowSlider
    readonly property bool dragging: slider !== null && slider.dragging
    readonly property real shownPosition: slider !== null ? slider.shown : position
    signal slid(real position)
    signal released()

    size: "short"
    valueNum: true
    below: Component {
        RowSlider {
            id: rowSlider
            from: row.from
            to: row.to
            step: row.step
            onMoved: position => row.slid(position)
            onReleased: row.released()
            Binding on value { value: row.position; when: !rowSlider.dragging }
        }
    }
}
