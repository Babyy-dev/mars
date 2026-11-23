pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: pictures

    required property var call
    property real corner: 0
    property bool theirs: false
    property bool tiles: false
    property real tilesTop: 0
    property real tilesBottom: height
    property real tilesSide: 0
    readonly property var shown: tiles ? (call.pictures ?? []).slice(0, Tokens.callGroupPictures) : []
    readonly property int count: shown.length
    readonly property size theirFrame: their.frameSize
    readonly property int columns: count <= 1 ? 1 : 2
    readonly property int rows: count <= 2 ? 1 : 2

    function nameOf(person: string): string {
        const found = (call.people ?? []).find(entry => entry[0] === person)
        return found ? found[1] : ""
    }

    VideoFeed {
        id: their
        anchors.fill: parent
        visible: pictures.theirs
        source: pictures.theirs ? pictures.call.video_in : ""
        turn: pictures.call.turned ?? 0
        radius: pictures.corner
    }
    Grid {
        id: grid
        x: pictures.tilesSide
        y: pictures.tilesTop
        width: pictures.width - 2 * pictures.tilesSide
        height: pictures.tilesBottom - pictures.tilesTop
        visible: pictures.count > 0
        columns: pictures.columns
        spacing: Tokens.callTileGap
        Repeater {
            model: pictures.count
            VideoTile {
                required property int index
                readonly property var picture: pictures.shown[index] ?? []
                width: (grid.width - (pictures.columns - 1) * Tokens.callTileGap) / pictures.columns
                height: (grid.height - (pictures.rows - 1) * Tokens.callTileGap) / pictures.rows
                corner: Tokens.control
                source: picture[1] ?? ""
                turn: picture[2] ?? 0
                name: pictures.nameOf(picture[0] ?? "")
            }
        }
    }
}
