pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: strip

    required property FileBrowser browser
    property bool following: false
    readonly property int tileWidth: browser.zoomed(Tokens.pickerJustNowTile)
    readonly property int tilesFitting: Math.floor((width - leftPadding) / tileWidth)
    readonly property var fresh: recent.list.filter(file => file.fresh).slice(0, Math.min(Tokens.pickerJustNowMost, tilesFitting))

    height: following && fresh.length > 0 ? implicitHeight : 0
    visible: height > 0
    leftPadding: Tokens.groupGap
    bottomPadding: Tokens.pad

    Topic { id: recent; name: strip.following ? `files.recent/${strip.browser.filter}` : "" }

    Header { first: true; text: "Just now" }
    Row {
        Repeater {
            model: strip.fresh
            Item {
                id: tile
                required property var modelData
                width: strip.tileWidth
                height: column.implicitHeight + 2 * Tokens.relatedGap
                ChoiceTint {
                    anchors.fill: parent
                    chosen: strip.browser.isChosen(tile.modelData.path)
                    hovered: hover.hovered
                }
                Column {
                    id: column
                    y: Tokens.relatedGap
                    x: Tokens.relatedGap
                    width: tile.width - 2 * Tokens.relatedGap
                    spacing: Tokens.relatedGap
                    FilePicture {
                        anchors.horizontalCenter: parent.horizontalCenter
                        size: strip.browser.zoomed(Tokens.pickerJustNowPicture)
                        file: tile.modelData
                    }
                    Txt {
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        size: Tokens.caption
                        elide: Text.ElideMiddle
                        text: tile.modelData.name
                    }
                    Txt {
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        role: "caption"
                        text: Format.since(tile.modelData.modified)
                    }
                }
                HoverHandler { id: hover }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: strip.browser.chooseFile(tile.modelData)
                    onDoubleTapped: strip.browser.activated(tile.modelData.path)
                }
            }
        }
    }
}
