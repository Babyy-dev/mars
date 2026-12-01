pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: tile

    required property var wallpaper
    required property real aspect
    property string name
    property real barShare: 0
    property bool chosen: false
    property bool aimed: false
    property bool lifted: false
    property bool dimmed: false
    property bool shown: true
    property bool device: false
    property var screen: null
    property var face: null
    readonly property real corner: device ? outline.corner : Tokens.small
    readonly property real pictureWidth: Tokens.tilePicture
    readonly property real pictureHeight: Math.round(Tokens.tilePicture / aspect)
    readonly property real nameAbove: 14
    readonly property real namePad: 6
    readonly property real nameBelow: 5

    function arrive(): void {
        presence.enter()
    }

    visible: shown || presence.moving
    onShownChanged: shown ? presence.enter() : presence.leave(null)

    Spring { id: lift; feel: Feels.press; target: tile.lifted ? 1 : 0 }

    Presence {
        id: presence
        width: tile.width
        height: tile.height

        Item {
            id: body
            width: tile.width
            height: tile.height
            scale: 1 + Tokens.tileLift * lift.value

            Shadow {
                card: body
                radius: tile.corner
                layers: Tokens.shadowPacked
                room: Tokens.shadowLiftedRoom
                opacity: 1 - lift.value
            }
            Shadow {
                card: body
                radius: tile.corner
                layers: Tokens.shadowLifted
                room: Tokens.shadowLiftedRoom
                opacity: lift.value
            }
            RoundedBox {
                anchors.fill: parent
                visible: !tile.device
                radius: tile.corner
                color: Theme.bgAlt
            }
            DeviceOutline {
                id: outline
                anchors.fill: parent
                visible: tile.device
                screen: tile.screen
                face: tile.face
                label: tile.name
            }
            WallpaperPicture {
                visible: !tile.device
                width: tile.pictureWidth
                height: tile.pictureHeight
                wallpaper: tile.wallpaper
                radius: tile.corner * tile.pictureWidth / Math.max(body.width, 1)
                transform: Scale {
                    xScale: body.width / tile.pictureWidth
                    yScale: body.height / tile.pictureHeight
                }
            }
            BarStrip {
                visible: tile.barShare > 0
                width: body.width
                height: Math.max(Tokens.barStripLeast, Math.round(body.height * tile.barShare))
                topLeftRadius: tile.corner
                topRightRadius: tile.corner
            }
            RoundedBox {
                anchors.fill: parent
                visible: tile.dimmed
                radius: tile.corner
                color: Theme.alpha(Theme.bg, Tokens.tileDim)
            }
            Scrim {
                visible: !tile.device && tile.name !== "" && body.width >= Tokens.tileNameLeast
                width: body.width
                height: label.implicitHeight + tile.nameAbove + tile.nameBelow
                anchors.bottom: parent.bottom
                fromBottom: true
                strength: Tokens.pictureLabelAlpha
                radius: 0
                bottomLeftRadius: tile.corner
                bottomRightRadius: tile.corner
                StageLabel {
                    id: label
                    x: tile.namePad
                    y: tile.nameAbove
                    width: parent.width - 2 * tile.namePad
                    horizontalAlignment: Text.AlignHCenter
                    size: Tokens.caption
                    font.weight: Font.Medium
                    renderType: Text.QtRendering
                    text: tile.name
                }
            }
            RingEdge {
                anchors.fill: parent
                visible: !tile.device
                radius: tile.corner
                color: Theme.alpha(Theme.fg, Tokens.divider)
            }
            ChosenRing {
                corner: tile.corner
                chosen: tile.chosen
                aimed: tile.aimed
            }
        }
    }
}
