pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: barPlaces

    required property var places
    required property string shape
    required property bool solid
    required property Component piece
    property bool blurred: false
    readonly property alias layout: barLayout
    readonly property real room: Tokens.barHeight + barLayout.faces.roomAbove
    default property alias beneath: underPieces.data

    implicitHeight: room

    Item {
        id: band
        y: barLayout.faces.top
        width: barPlaces.width
        height: Tokens.barHeight

        Repeater {
            model: barLayout.faces
            delegate: BarGround {
                ground: barLayout.faces.ground
                blurred: barPlaces.blurred
            }
        }

        Item {
            id: underPieces
            anchors.fill: parent
        }

        BarLayout {
            id: barLayout
            anchors.fill: parent
            places: barPlaces.places
            spacing: Tokens.controlGap
            side: Tokens.barSide
            islandHeight: Tokens.barIslandHeight
            fillHeight: Tokens.barModuleHeight
            feel: Feels.glide
            landFeel: Tokens.springy(Feels.arrive)
            faces.shape: barPlaces.shape
            faces.solid: barPlaces.solid
            faces.glass: Tokens.glassAlpha
            faces.inset: Tokens.hyprGapsOut
            faces.corner: Tokens.barCorner
            onKeysChanged: order.follow(keys)
            Component.onCompleted: order.follow(keys)

            KeyOrder { id: order }

            Repeater {
                model: order
                delegate: barPlaces.piece
                onItemAdded: (index, item) => barLayout.adopt(order.get(index).key, item)
            }
        }
    }
}
