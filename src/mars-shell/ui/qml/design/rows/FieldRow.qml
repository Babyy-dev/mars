pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    property alias text: entry.text
    property alias placeholder: entry.placeholder
    signal accepted()
    signal edited()

    function setText(text: string): void { entry.setText(text) }
    function focusField(): void { entry.focusField() }

    editing: true
    editAligned: true

    Field {
        id: entry
        parent: row.editSlot
        kind: "inline"
        textAlign: 1
        accessibleName: row.title
        width: row.editSlot.width
        anchors.verticalCenter: row.editSlot.verticalCenter
        onAccepted: row.accepted()
        onEdited: row.edited()
    }
}
