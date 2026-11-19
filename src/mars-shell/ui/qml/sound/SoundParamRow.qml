pragma ComponentBehavior: Bound
import QtQuick

SliderRow {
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

    function valueAt(share: real): real {
        const v = logScale ? low * Math.pow(high / low, share) : low + share * (high - low)
        return names.rounded(unit, v)
    }

    title: label
    position: fraction
    value: names.shown(unit, dragging ? valueAt(shownPosition) : current)
    onSlid: share => row.moved(row.valueAt(share))
}
