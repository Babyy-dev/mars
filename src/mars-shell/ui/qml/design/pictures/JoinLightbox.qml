pragma ComponentBehavior: Bound
import QtQuick

Lightbox {
    id: lightbox

    property var rows: []
    property string name
    property string password
    property string note

    hero: bigTile

    QrTile {
        id: bigTile
        anchors.horizontalCenter: parent.horizontalCenter
        rows: lightbox.rows
        times: Tokens.qrBig
    }
    QrCaption {
        anchors.horizontalCenter: parent.horizontalCenter
        name: lightbox.name
        password: lightbox.password
        note: lightbox.note
    }
}
