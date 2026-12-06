import QtQuick

HoverHandler {
    id: handler

    property string text
    property string keys
    property Item owner: parent
    property bool muted: false
    property bool pinned: false

    property bool spent: false
    readonly property bool wanted: (hovered || pinned) && !spent && text !== ""

    function show(): void {
        const mine = owner === parent && hovered
        Tip.hover(owner, text, keys, mine ? point.position.x : NaN, mine ? point.position.y : NaN)
    }

    onWantedChanged: wanted ? show() : Tip.leave(owner)
    onTextChanged: if (wanted) show()
    onKeysChanged: if (wanted) show()
    onMutedChanged: if (muted) spent = true
    onHoveredChanged: if (!hovered) spent = false
    onPointChanged: if (hovered && Tip.owner === owner && owner === parent) Tip.pointer = point.position
}
