pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: result

    property int columns: 1
    property list<string> cells
    property bool live: false
    property string saveName
    property real least: 0
    signal saveAsked()

    implicitHeight: Math.max(least, view.implicitHeight)

    function settle(): void { settler.play() }

    Settle {
        id: settler
        width: result.width
        height: result.height

        Button {
            id: save
            visible: result.saveName !== "" && !result.live
            anchors.verticalCenter: parent.verticalCenter
            filled: true
            text: `Save as ${result.saveName}`
            activeFocusOnTab: false
            onClicked: result.saveAsked()
        }

        Flickable {
            id: room
            readonly property real start: save.visible ? save.width + Tokens.gap : 0
            x: start
            width: result.width - start
            height: result.height
            contentWidth: Math.max(width, view.implicitWidth)
            contentHeight: height
            flickableDirection: Flickable.HorizontalFlick
            boundsBehavior: Flickable.StopAtBounds
            clip: contentWidth > width

            MatrixView {
                id: view
                x: room.contentWidth - width
                anchors.verticalCenter: parent.verticalCenter
                width: implicitWidth
                height: implicitHeight
                columns: result.columns
                cells: result.cells
                ink: result.live ? Theme.alpha(Theme.fg, Tokens.tertiaryAlpha) : Theme.fgBright
            }

            WheelSideways { flickable: room }
        }
    }
}
