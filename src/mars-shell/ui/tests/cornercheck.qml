import QtQuick

Window {
    id: window

    readonly property var given: Qt.application.arguments.slice(-3)
    readonly property var shapes: JSON.parse(given[0])

    width: 1000
    height: 1000
    visible: true

    Rectangle {
        id: white

        width: 1
        height: 1
        color: "white"
        layer.enabled: true
        visible: false
    }

    Column {
        id: stack

        Repeater {
            model: window.shapes

            ShaderEffect {
                required property var modelData
                property var source: white
                property size size: Qt.size(width, height)
                property real radius: modelData[2]

                width: modelData[0]
                height: modelData[1]
                fragmentShader: "file://" + window.given[1]
            }
        }
    }

    Timer {
        interval: 500
        running: true
        onTriggered: stack.grabToImage(grab => {
            grab.saveToFile(window.given[2]);
            Qt.quit();
        })
    }
}
