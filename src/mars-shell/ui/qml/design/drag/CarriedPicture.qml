pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: carried

    property bool wanted: false
    property var file: null
    property int count: 1
    property url url: ""
    property bool bare: false
    property bool shooting: false
    readonly property bool ready: url.toString() !== "" || bare
    readonly property point hotSpot: Qt.point(width / 2, height + raise)
    readonly property real raise: 6
    readonly property int pictureSide: 36
    readonly property int nameMost: 240
    readonly property int padX: 8
    readonly property int waitMs: 150
    readonly property real offStage: -100000

    x: offStage
    width: drawn.item?.width ?? 0
    height: drawn.item?.height ?? 0

    function take(): void {
        if (!drawn.item || ready || shooting)
            return
        shooting = true
        const asked = drawn.item.grabToImage(result => {
            carried.shooting = false
            if (carried.wanted)
                carried.url = result.url
        })
        if (!asked)
            bare = true
    }

    onWantedChanged: {
        if (wanted)
            return
        wait.stop()
        url = ""
        bare = false
        shooting = false
    }

    Timer { id: wait; interval: carried.waitMs; onTriggered: carried.take() }

    Loader {
        id: drawn
        active: carried.wanted && carried.file !== null
        onLoaded: wait.restart()
        sourceComponent: Rectangle {
            readonly property bool settled: !picture.expected || picture.shown
            onSettledChanged: if (settled) carried.take()
            Component.onCompleted: if (settled) Qt.callLater(carried.take)

            width: row.width + 2 * carried.padX
            height: carried.pictureSide + 2 * carried.padX
            radius: Tokens.control
            color: Theme.alpha(Theme.bg, Tokens.glassAlpha)
            border.width: 1
            border.color: Theme.alpha(Theme.fg, Tokens.hairlineAlpha)

            Row {
                id: row
                x: carried.padX
                anchors.verticalCenter: parent.verticalCenter
                spacing: Tokens.iconGap
                FilePicture {
                    id: picture
                    anchors.verticalCenter: parent.verticalCenter
                    file: carried.file
                    size: carried.pictureSide
                }
                Txt {
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(implicitWidth, carried.nameMost)
                    text: carried.file?.name ?? ""
                    elide: Text.ElideMiddle
                }
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: carried.count > 1
                    width: Math.max(height, number.implicitWidth + carried.padX)
                    height: number.implicitHeight + carried.padX / 2
                    radius: height / 2
                    color: Theme.accent
                    Txt {
                        id: number
                        anchors.centerIn: parent
                        role: "strong"
                        num: true
                        color: Theme.bg
                        text: carried.count
                    }
                }
            }
        }
    }
}
