pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: barPlaces

    required property var places
    required property string background
    required property Component piece
    property bool blurred: false
    readonly property alias layout: barLayout
    default property alias beneath: underPieces.data

    BarGround {
        anchors.fill: parent
        kind: barPlaces.background
        blurred: barPlaces.blurred
    }

    Repeater {
        model: barLayout.islands
        delegate: BarIslandFace {
            required property rect box
            x: box.x
            y: box.y
            width: box.width
            height: box.height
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
        drawn: barPlaces.background === "islands"
        islandHeight: Tokens.barIslandHeight
        fillHeight: Tokens.barModuleHeight
        feel: Feels.glide
        landFeel: Tokens.springy(Feels.arrive)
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
