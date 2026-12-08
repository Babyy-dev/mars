pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: face

    required property string connector
    property string output
    property bool locked: false
    property bool blurred: false
    property Item backdrop: null
    property rect backdropArea
    readonly property Workspaces strip: itemOf("workspaces") as Workspaces
    readonly property var items: barPlaces.layout.items
    readonly property real room: barPlaces.room
    property var panelAnchors: ({})

    signal anchorPlaced(string panel, Item anchor, bool atEnd)

    function itemOf(id: string): Item {
        return items[id] ?? null
    }

    function centreOf(id: string): real {
        const item = itemOf(id)
        if (!item)
            return width / 2
        let centre = item.width / 2
        for (let at = item; at && at !== face; at = at.parent)
            centre += at.x
        return centre
    }

    function placeAnchor(panel: string): void {
        const anchor = panelAnchors[panel]
        if (anchor)
            anchorPlaced(panel, anchor, barItems.atEnd(panel))
    }

    Topic { id: barTopic; name: "bar" }

    HoverHandler {
        onPointChanged: Shell.setPointer(face.output, point.position.x)
    }

    BarItems {
        id: barItems
        locked: face.locked
        connector: face.connector
        ends: barPlaces.layout.ends
        onAnchorPlaced: (panel, anchor) => {
            face.panelAnchors[panel] = anchor
            face.placeAnchor(panel)
        }
    }

    BarPlaces {
        id: barPlaces
        anchors.fill: parent
        places: barTopic.data.places ?? ({})
        shape: barTopic.data.shape ?? ""
        solid: barTopic.data.solid ?? true
        blurred: face.blurred
        backdrop: face.backdrop
        backdropArea: face.backdropArea
        piece: barItems
    }

    Connections {
        target: barItems
        function onEndsChanged(): void {
            Object.keys(face.panelAnchors).forEach(panel => face.placeAnchor(panel))
        }
    }
}
