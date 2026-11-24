pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: head

    property string name
    property var screen: null
    property var face: null
    property bool reachable: true
    property var seen: null
    property string look
    property int battery: -1
    property bool charging: false
    property var seconds: null
    property bool low: false
    property bool critical: false
    property bool hot: false
    property var temperature: null
    property string link
    property string summary
    property bool open: false
    property string playing
    property Component trail: null
    readonly property string chargeNote: Format.charge(charging, seconds)
    readonly property real wordsX: picture.width + Tokens.deviceHeadGap
    readonly property bool looking: look === "looking" && !reachable
    signal toggled()
    signal lookAsked()

    readonly property real rowHeight: Math.max(picture.height, words.implicitHeight)
    implicitHeight: rowHeight

    Spring {
        id: reach
        feel: Feels.fade
        target: head.reachable ? 1 : Tokens.outOfReachAlpha
    }

    LookRings {
        x: picture.x + picture.drawn.x
        y: picture.y + picture.drawn.y
        width: picture.drawn.width
        height: picture.drawn.height
        corners: picture.corners
        running: head.looking
    }

    DeviceOutline {
        id: picture
        y: (head.rowHeight - height) / 2
        width: Tokens.devicePictureWidth
        height: Tokens.devicePictureHeight
        screen: head.screen
        face: head.face
        opacity: reach.value
    }

    Fade {
        x: picture.x
        y: picture.y
        width: picture.width
        height: picture.height
        current: !head.reachable

        TipHover {
            id: lookHover
            text: "Look again"
            cursorShape: Qt.PointingHandCursor
        }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: head.lookAsked()
        }
        Badge {
            x: picture.drawn.x + picture.drawn.width - width + Tokens.lookBadgeOut
            y: picture.drawn.y + picture.drawn.height - height + Tokens.lookBadgeOut
            small: true
            tone: "on"
            glyph: Tokens.glyphRefresh
            turning: head.looking
            lit: lookHover.hovered
        }
    }

    Column {
        id: words
        x: head.wordsX
        width: head.width - x
        y: (head.rowHeight - height) / 2

        Txt {
            id: title
            width: parent.width - trailLoader.width - Tokens.controlGap
            role: "title"
            elide: Text.ElideRight
            opacity: reach.value
            text: head.name
        }
        Item {
            visible: !head.reachable || head.battery >= 0
            width: parent.width
            height: Tokens.deviceLineGap + (head.reachable ? batteryLine.height : seenLine.height)
            Fade {
                y: Tokens.deviceLineGap
                width: parent.width
                current: head.reachable
                Flow {
                    id: batteryLine
                    width: parent.width
                    spacing: Tokens.controlGap
                    Item {
                        width: mark.width
                        height: charge.height
                        BatteryMark {
                            id: mark
                            anchors.verticalCenter: parent.verticalCenter
                            level: head.battery
                            charging: head.charging
                            low: head.low
                            critical: head.critical
                        }
                    }
                    Txt {
                        id: charge
                        role: "meta"
                        num: true
                        color: Theme.fg
                        text: head.battery + "%"
                    }
                    Txt {
                        visible: head.chargeNote !== ""
                        role: "meta"
                        num: true
                        text: "· " + head.chargeNote
                    }
                    Row {
                        visible: head.hot && head.temperature !== null
                        spacing: Tokens.warmGap
                        Txt { role: "meta"; text: "·" }
                        Glyph {
                            height: charge.height
                            text: Tokens.glyphThermometer
                            font.pixelSize: Tokens.secondary
                            color: Theme.orange
                        }
                        Txt {
                            role: "meta"
                            num: true
                            color: Theme.orange
                            text: head.temperature === null ? "" : "Warm · " + Format.degrees(head.temperature)
                        }
                    }
                }
            }
            Fade {
                y: Tokens.deviceLineGap
                width: parent.width
                current: !head.reachable
                Row {
                    id: seenLine
                    spacing: Tokens.controlGap
                    Glyph {
                        height: seenWords.height
                        text: Tokens.glyphLastSeen
                        font.pixelSize: Tokens.secondary
                        color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
                    }
                    Txt {
                        id: seenWords
                        role: "meta"
                        num: true
                        text: Format.seenOrLook(head.seen, head.reachable ? "" : head.look)
                    }
                }
            }
        }
        Grow {
            width: parent.width
            open: head.reachable && head.summary !== ""
            Column {
                width: parent.width
                topPadding: Tokens.deviceLineGap
                DisclosureLine {
                    width: parent.width
                    glyph: Tokens.linkGlyph(head.link)
                    text: head.summary
                    open: head.open
                    onToggled: head.toggled()
                }
            }
        }
        Grow {
            width: parent.width
            open: head.reachable && head.playing !== ""
            Column {
                width: parent.width
                topPadding: Tokens.deviceLineGap
                Row {
                    width: parent.width
                    spacing: Tokens.controlGap
                    Glyph {
                        id: note
                        anchors.verticalCenter: parent.verticalCenter
                        text: Tokens.glyphMusic
                        font.pixelSize: Tokens.secondary
                        color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
                    }
                    Txt {
                        width: parent.width - note.width - parent.spacing
                        role: "meta"
                        elide: Text.ElideRight
                        text: head.playing
                    }
                }
            }
        }
    }

    Loader {
        id: trailLoader
        x: head.width - width
        y: words.y + (title.height - height) / 2
        sourceComponent: head.trail
        active: head.trail !== null
    }
}
