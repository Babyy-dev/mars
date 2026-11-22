pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: side

    required property FileBrowser browser
    property var sections: []

    ScrollBox {
        anchors.fill: parent
        anchors.margins: Tokens.pad

        Item {
            visible: asking.name !== ""
            width: asking.width
            height: asking.height + Tokens.pad
            AskingAppLine {
                id: asking
                name: side.browser.asker.name ?? ""
                icon: side.browser.asker.icon ?? ""
                title: side.browser.asker.title ?? ""
            }
        }

        Repeater {
            model: side.sections
            Column {
                id: section
                required property var modelData
                required property int index
                readonly property bool pinned: modelData.kind === "pinned"
                width: side.width - 2 * Tokens.pad

                Header {
                    visible: section.modelData.title !== ""
                    height: visible ? implicitHeight : 0
                    first: section.index === 0
                    inset: Tokens.small
                    text: section.modelData.title
                }
                Repeater {
                    model: section.modelData.places
                    ListRow {
                        id: placeRow
                        required property var modelData
                        padX: Tokens.small
                        selected: (modelData.path ?? "") === side.browser.folder && !side.browser.searching
                        onClicked: side.browser.goTo(modelData.path ?? "")
                        Row {
                            spacing: Tokens.iconGap
                            Glyph { width: Tokens.iconSize; text: Tokens.placeGlyph(placeRow.modelData.glyph); font.pixelSize: Tokens.iconSize }
                            Txt {
                                text: placeRow.modelData.name
                                width: Math.min(implicitWidth, side.width - 4 * Tokens.pad - Tokens.iconSize)
                                elide: Text.ElideRight
                            }
                        }
                        TapHandler {
                            acceptedButtons: Qt.RightButton
                            enabled: section.pinned
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: (point, button) => side.browser.menu.popup(placeRow, point.position.x, point.position.y,
                                                                                 [["Unpin", () => side.browser.unpin(placeRow.modelData.path)]], "")
                        }
                    }
                }
                DropZone {
                    visible: section.pinned
                    width: section.width
                    text: "Drag a folder here to keep it one click away"
                    onDropped: path => side.browser.pin(path)
                }
            }
        }
    }
}
