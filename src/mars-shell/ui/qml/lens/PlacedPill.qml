pragma ComponentBehavior: Bound
import QtQuick

Appear {
    id: pill

    required property Lens lens
    required property rect around
    property bool preferAbove: false
    readonly property int apart: 18
    readonly property bool fitsBelow: around.y + around.height + apart + height < lens.height - lens.footRoom
    readonly property bool fitsAbove: around.y - apart - height > lens.topLimit
    readonly property bool below: preferAbove ? !fitsAbove : fitsBelow

    x: Math.min(Math.max(around.x + around.width / 2 - width / 2, lens.edge), lens.width - width - lens.edge)
    y: Math.max(lens.edge, below ? around.y + around.height + apart : around.y - apart - height)
    origin: Qt.point(0.5, below ? 0 : 1)
    lift: below ? -Tokens.lensLift : Tokens.lensLift
    shrink: 0.92
}
