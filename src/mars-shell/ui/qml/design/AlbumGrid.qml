pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: grid

    property int count: 0
    property real across: 0
    readonly property real gap: 2
    readonly property real reach: 6
    readonly property real tallShare: 1.3
    readonly property int shownMost: 4
    readonly property int shown: Math.min(count, shownMost)
    readonly property real half: Math.floor((across - gap) / 2)
    readonly property real pairHeight: Math.round(half * tallShare)
    readonly property string more: count > shownMost ? `+${count - shownMost}` : ""

    implicitWidth: across
    implicitHeight: shown === 2 ? pairHeight : 2 * half + gap

    function spot(index: int): rect {
        if (shown === 2)
            return Qt.rect(index * (half + gap), 0, half, pairHeight)
        if (shown === 3)
            return index === 0 ? Qt.rect(0, 0, across, half) : Qt.rect((index - 1) * (half + gap), half + gap, half, half)
        return Qt.rect((index % 2) * (half + gap), Math.floor(index / 2) * (half + gap), half, half)
    }
    function moreOn(index: int): string { return index === shownMost - 1 ? more : "" }
}
