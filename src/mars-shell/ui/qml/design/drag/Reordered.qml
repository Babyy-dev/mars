pragma ComponentBehavior: Bound
import QtQuick

Translate {
    id: place
    required property Reorder order
    required property int index
    property bool sideways: false
    readonly property real along: order.held(index) ? order.offset : slide.value
    readonly property Spring slide: Spring {
        feel: place.order.landing(place.index) ? Tokens.springy(Feels.arrive) : Feels.glide
        target: place.order.rest(place.index)
    }

    x: sideways ? along : 0
    y: sideways ? 0 : along
    Component.onCompleted: order.worn[index] = place
    Component.onDestruction: {
        if (order.worn[index] === place)
            delete order.worn[index]
    }
}
