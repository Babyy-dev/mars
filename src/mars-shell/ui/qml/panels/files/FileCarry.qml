pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: carry

    required property FileBrowser browser
    property var file: null
    property string into: ""
    property bool choosable: true
    readonly property bool hot: target.containsDrag && browser.refusedOver !== carry
    readonly property list<string> paths: !file || !lift.active ? [] : browser.isChosen(file.path) ? browser.chosen : [file.path]
    readonly property bool packed: browser.inArchive && (file?.path ?? "").startsWith(browser.archive.path + "/")

    function carriedFiles(): list<var> {
        const others = paths.length > 1 ? browser.chosenFiles.filter(row => row.path !== file.path) : []
        return [file].concat(others)
    }

    Drag.dragType: Drag.Automatic
    Drag.supportedActions: packed ? Qt.CopyAction : Qt.CopyAction | Qt.MoveAction | Qt.LinkAction
    Drag.proposedAction: packed ? Qt.CopyAction : Qt.LinkAction
    Drag.mimeData: ({ "text/uri-list": paths.map(path => Shell.fileUrl(path).toString()).join("\r\n") })
    Drag.imageSource: picture.url
    Drag.hotSpot: picture.hotSpot
    Drag.active: lift.active && picture.ready

    DragHandler {
        id: lift
        target: null
        enabled: carry.browser.lifts && carry.file !== null && carry.browser.renaming !== carry.file.path
        onActiveChanged: {
            if (active && carry.choosable && !carry.browser.isChosen(carry.file.path))
                carry.browser.chosen = [carry.file.path]
        }
    }
    CarriedPicture {
        id: picture
        wanted: lift.active
        files: lift.active ? carry.carriedFiles() : []
        count: carry.paths.length
    }
    DropArea {
        id: target
        anchors.fill: parent
        enabled: carry.browser.carries && carry.into !== ""
        keys: ["text/uri-list"]
        onEntered: drag => carry.browser.dropHovered(carry.into, drag, carry)
        onPositionChanged: drag => carry.browser.dropHovered(carry.into, drag, carry)
        onExited: carry.browser.dropLeft(carry)
        onDropped: drop => carry.browser.droppedOn(carry.into, drop)
    }
}
