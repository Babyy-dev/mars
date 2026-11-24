pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: side

    required property FileBrowser browser
    property var sections: []
    property list<string> skipped: []
    default property alias tail: tailHolder.data
    property alias foot: bottomHolder.data
    readonly property real rowWidth: width - 2 * Tokens.pad

    ScrollBox {
        anchors.fill: parent
        anchors.margins: Tokens.pad
        anchors.bottomMargin: Tokens.pad + bottomHolder.height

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
            model: side.sections.filter(section => side.skipped.indexOf(section.kind) < 0)
            Column {
                id: section
                required property var modelData
                required property int index
                readonly property bool pinned: modelData.kind === "pinned"
                readonly property bool dropShown: pinned && !side.browser.carries
                width: side.rowWidth

                Header {
                    visible: section.modelData.title !== "" && (section.modelData.places.length > 0 || section.dropShown)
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
                        readonly property var arrivals: side.browser.arrivals.filter(each => each.place === (modelData.path ?? ""))
                        readonly property real arriving: arrivals.length === 0 ? -1
                            : arrivals.reduce((sum, each) => sum + (each.fraction ?? 0), 0) / arrivals.length
                        padX: Tokens.small
                        selected: placeDrop.hot || (modelData.path ?? "") === side.browser.folder && !side.browser.searching && !side.browser.elsewhere
                        onClicked: side.browser.goTo(modelData.path ?? "")
                        SideLabel {
                            glyph: Tokens.placeGlyph(placeRow.modelData.glyph)
                            text: placeRow.modelData.name
                            strong: placeRow.selected
                            RingButton {
                                id: placeRing
                                visible: placeRow.arriving >= 0
                                progress: placeRow.arriving
                                onClicked: side.browser.progressAsked(placeRing, "", placeRow.modelData.path ?? "")
                            }
                        }
                        FileCarry {
                            id: placeDrop
                            parent: placeRow
                            anchors.fill: parent
                            browser: side.browser
                            into: placeRow.modelData.path ?? ""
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
                    visible: section.dropShown
                    width: section.width
                    text: "Drag a folder here to keep it one click away"
                    onDropped: path => side.browser.pin(path)
                }
            }
        }
        Column {
            id: tailHolder
            width: side.rowWidth
        }
    }
    Item {
        id: bottomHolder
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Tokens.pad
        x: Tokens.pad
        width: side.rowWidth
        height: childrenRect.height
    }
}
