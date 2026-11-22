pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: box

    property bool bright: true
    property bool isOpen: false
    readonly property bool showing: isOpen || boxLayer.shown
    property Item hero: null
    default property alias content: column.data
    readonly property int gap: 20

    function open(source: Item): void {
        const r = source.mapToItem(null, 0, 0, source.width, source.height)
        _source = Qt.rect(r.x, r.y, r.width, r.height)
        const window = source.Window.window as Window
        boxLayer.output = window?.screen ? window.screen.name : ""
        frost.output = boxLayer.output
        isOpen = true
        frost.show(() => {
            if (!box.isOpen)
                return
            boxLayer.shown = true
            growFromSource.restart()
        })
        if (bright)
            Core.send("display.boost", { on: true })
    }
    function close(): void {
        if (!isOpen)
            return
        isOpen = false
        if (bright)
            Core.send("display.boost", { on: false })
        frost.hide()
        spot.leave(() => { if (!box.isOpen) boxLayer.shown = false })
    }

    property rect _source

    function pointScalingOnto(from: rect, onto: rect, ratio: real): point {
        return Qt.point((onto.x - ratio * from.x) / (1 - ratio), (onto.y - ratio * from.y) / (1 - ratio))
    }

    Frost { id: frost }

    FocusAway {
        watching: box.isOpen
        onLeft: box.close()
    }

    Timer {
        id: growFromSource
        interval: 0
        onTriggered: {
            const heroRect = box.hero ? box.hero.mapToItem(spot, 0, 0, box.hero.width, box.hero.height) : null
            const ratio = heroRect && heroRect.width > 0 ? box._source.width / heroRect.width : 0
            if (ratio > 0 && ratio < 1) {
                spot.shrink = ratio
                spot.originPx = box.pointScalingOnto(heroRect, box._source, ratio)
            }
            spot.enter()
        }
    }

    LayerSurface {
        id: boxLayer
        name: "lightbox"
        layer: LayerSurface.Overlay
        anchors: LayerSurface.AnchorTop | LayerSurface.AnchorBottom | LayerSurface.AnchorLeft | LayerSurface.AnchorRight
        exclusiveZone: -1
        keyboard: LayerSurface.KeyboardExclusive

        FocusScope {
            width: boxLayer.width
            height: boxLayer.height
            focus: true
            Keys.onPressed: event => {
                if ([Qt.Key_Escape, Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space].indexOf(event.key) >= 0) {
                    box.close()
                    event.accepted = true
                }
            }
            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.AllButtons
                onReleased: box.close()
            }
            Presence {
                id: spot
                anchors.fill: parent
                Item {
                    width: spot.width
                    height: spot.height
                    Column {
                        id: column
                        anchors.centerIn: parent
                        spacing: box.gap
                    }
                }
            }
        }
    }
}
