import QtQuick

MouseArea {
    id: grip
    required property Reorder order
    required property Item row
    required property int index
    required property int count
    property var spans: null
    property real startY

    width: Tokens.pad * 2 + ((row as SettingsRow)?.leadWidth ?? 0)
    height: row.height
    enabled: count > 1
    preventStealing: true
    cursorShape: !enabled ? undefined : pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor

    function pointerY(mouse: var): real {
        return mapToItem(row.parent, mouse.x, mouse.y).y
    }
    onPressed: mouse => {
        startY = pointerY(mouse)
        order.spans = spans ? spans() : []
        order.step = row.height
        order.begin(index, count)
    }
    onPositionChanged: mouse => {
        if (order.held(index))
            order.drag(pointerY(mouse) - startY)
    }
    onReleased: if (order.held(index)) order.release()
    onCanceled: order.clear()
}
