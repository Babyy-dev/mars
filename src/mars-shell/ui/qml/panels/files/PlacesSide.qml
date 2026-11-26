pragma ComponentBehavior: Bound
import QtQuick

RowGroup {
    id: side

    required property FileBrowser browser
    property var sections: []
    property list<string> skipped: []
    default property alias tail: tailHolder.data
    property alias foot: bottomHolder.data
    readonly property real rowWidth: width - 2 * Tokens.pad

    onMoved: row => {
        if (!side.holds(scroll, row))
            return
        const top = row.mapToItem(scroll.flick.contentItem, 0, 0).y
        scroll.intoView(top, top + row.height, true)
    }

    ScrollBox {
        id: scroll
        anchors.fill: parent
        anchors.margins: Tokens.pad
        anchors.bottomMargin: Tokens.pad + bottomHolder.height

        Item {
            visible: asking.name !== ""
            width: asking.width
            height: asking.height + Tokens.pad
            AskingAppLine {
                id: asking
                most: side.width - 2 * Tokens.pad
                name: side.browser.asker.name ?? ""
                icon: side.browser.asker.icon ?? ""
                title: side.browser.asker.title ?? ""
            }
        }

        Repeater {
            model: side.sections.filter(section => side.skipped.indexOf(section.kind) < 0)
            Item {
                id: section
                required property var modelData
                required property int index
                readonly property bool pinned: modelData.kind === "pinned"
                readonly property bool hintShown: pinned && !side.browser.carries && modelData.places.length === 0
                width: side.rowWidth
                height: rows.height

                DropZone {
                    anchors.fill: parent
                    bare: true
                    enabled: section.pinned && !side.browser.carries
                    onDropped: path => side.browser.pin(path)
                }
                Column {
                    id: rows
                    width: section.width

                    Header {
                        visible: section.modelData.title !== "" && (section.modelData.places.length > 0 || section.hintShown)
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
                            Accessible.name: placeRow.modelData.name
                            selected: placeDrop.hot || (modelData.path ?? "") === side.browser.folder && !side.browser.searching && !side.browser.elsewhere
                            onClicked: side.browser.goTo(modelData.path ?? "")
                            onMenuAsked: if (section.pinned) placeRow.offerUnpin(placeRow.width / 2, placeRow.height)
                            function offerUnpin(x: real, y: real): void {
                                side.browser.menu.popup(placeRow, x, y, [["Unpin", () => side.browser.unpin(placeRow.modelData.path)]], "")
                            }
                            NewWindowTap {
                                browser: side.browser
                                folder: placeRow.modelData.path ?? ""
                            }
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
                            SecondaryTap {
                                enabled: section.pinned
                                onAsked: (x, y) => placeRow.offerUnpin(x, y)
                            }
                        }
                    }
                    Txt {
                        visible: section.hintShown
                        width: section.width
                        leftPadding: Tokens.small
                        rightPadding: Tokens.small
                        horizontalAlignment: Text.AlignLeft
                        wrapMode: Text.Wrap
                        role: "caption"
                        text: "Drag a folder here, or right-click one and choose Pin to the sidebar"
                    }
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
