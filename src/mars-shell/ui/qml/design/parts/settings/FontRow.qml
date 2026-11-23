pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property string family
    required property string preview
    required property bool near
    property bool applying: false
    property bool seen: false

    onNearChanged: seen = seen || near
    Component.onCompleted: seen = near

    title: family
    face: preview === "" ? family : loaded.status === FontLoader.Ready ? loaded.name : ""
    choice: true
    clickable: true
    busy: waiting.shown

    FontLoader {
        id: loaded
        source: row.seen ? row.preview : ""
    }
    Pending { id: waiting; active: row.applying || loaded.status === FontLoader.Loading }
}
