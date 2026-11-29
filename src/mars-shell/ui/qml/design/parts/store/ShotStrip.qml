pragma ComponentBehavior: Bound
import QtQuick

Flickable {
    id: strip

    required property var shots
    property string colour
    readonly property color ground: colour !== "" ? colour : Theme.alpha(Theme.fg, Tokens.fill)
    property bool load: false
    signal picked(int index)

    readonly property int shownAtOnce: 2
    readonly property real defaultAspect: 16 / 10
    readonly property real firstAspect: shots.length > 0 ? aspectOf(shots[0]) : defaultAspect
    readonly property real shotHeight: Math.round((width - (shownAtOnce - 1) * Tokens.storeShotGap) / shownAtOnce / firstAspect)

    function aspectOf(shot: var): real {
        return shot.w > 0 && shot.h > 0 ? shot.w / shot.h : defaultAspect
    }

    visible: shots.length > 0
    implicitHeight: shots.length > 0 ? shotHeight : 0
    contentWidth: pictures.implicitWidth
    contentHeight: height
    flickableDirection: Flickable.HorizontalFlick
    boundsBehavior: Flickable.StopAtBounds
    clip: true

    Row {
        id: pictures
        spacing: Tokens.storeShotGap

        Repeater {
            model: strip.shots

            Item {
                id: shot

                required property var modelData
                required property int index
                property string path
                readonly property bool wanted: strip.load

                function fetch(): void {
                    if (!wanted || path !== "")
                        return
                    Core.call("store.shot", { url: modelData.url }, (ok, reply) => {
                        if (ok)
                            shot.path = reply.path
                    })
                }

                onWantedChanged: fetch()
                Component.onCompleted: fetch()

                width: Math.round(strip.shotHeight * strip.aspectOf(modelData))
                height: strip.shotHeight

                Rectangle {
                    anchors.fill: parent
                    visible: !picture.arrived
                    radius: Tokens.inner
                    color: strip.ground
                }

                ShotPicture {
                    id: picture
                    anchors.fill: parent
                    path: shot.path
                    blurhash: shot.modelData.blurhash ?? ""
                }

                HoverHandler { cursorShape: Qt.PointingHandCursor }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: strip.picked(shot.index)
                }
            }
        }
    }
}
