pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: stage

    required property Item behind
    property string title
    property string sub
    property string caption
    property string said
    property int at: -1
    property int count: 0
    property bool fingersTurn: true
    property bool keptOpen: false
    property var actions: []
    property Item strip: null
    property rect media
    default property alias picture: pager.shown
    property alias before: pager.before
    property alias after: pager.after
    readonly property alias stripPlace: stripRoom
    readonly property real towardNext: pager.towardNext
    readonly property bool moving: entrance.moving || ground.moving
    readonly property bool covering: visible && ground.shownFully && !ground.leaving
    signal stepped(int by)
    signal scrolled(point pixels, point angle, bool phased, point at)
    signal dismissed()

    function turn(by: int): void {
        pager.turn(by)
    }
    function enter(): void {
        ground.enter()
        entrance.enter()
    }
    function leave(): void {
        ground.leave()
        entrance.leave()
    }
    function tappedInRoom(at: point): void {
        const onMedia = at.x >= media.x && at.x <= media.x + media.width && at.y >= media.y && at.y <= media.y + media.height
        if (!onMedia && !keptOpen)
            dismissed()
    }
    function onCaption(y: real): bool {
        return stage.caption !== "" && y >= captionLine.y && y <= captionLine.y + captionLine.height
    }

    readonly property real groundAlpha: 0.72
    readonly property real blurSigma: 16
    readonly property real blurShrink: 0.125
    readonly property real inkAlpha: 0.92
    readonly property real quietAlpha: 0.6
    readonly property real stepSize: 40
    readonly property real stepGlyph: 20
    readonly property real stepGap: 16
    readonly property real stepGround: 0.35
    readonly property real gutter: stepSize + 2 * stepGap
    readonly property real barPadY: 14
    readonly property real barPadSide: 24
    readonly property real actionGap: 8
    readonly property real wordsGap: 2
    readonly property real roomGap: 8
    readonly property real captionPadTop: 10
    readonly property real captionPadBottom: 6
    readonly property real stripBelow: 10
    readonly property real saidPadX: 16
    readonly property real saidPadY: 10
    readonly property real saidAlpha: 0.5
    readonly property real saidSize: 15
    readonly property real saidCorner: 20
    readonly property color ink: Qt.rgba(1, 1, 1, inkAlpha)

    Presence {
        id: ground
        anchors.fill: parent
        shrink: 1
        cache: false
        BlurredCopy {
            width: stage.width
            height: stage.height
            source: stage.visible ? stage.behind : null
            hidesSource: stage.covering
            sigma: stage.blurSigma
            shrink: stage.blurShrink
        }
        Rectangle {
            width: stage.width
            height: stage.height
            color: Qt.rgba(0, 0, 0, stage.groundAlpha)
        }
    }
    MouseArea {
        anchors.fill: parent
        onClicked: mouse => {
            if (!stage.onCaption(mouse.y) && !stage.keptOpen)
                stage.dismissed()
        }
    }
    Presence {
        id: entrance
        anchors.fill: parent

        Item {
            id: topBar
            width: stage.width
            height: Math.max(words.implicitHeight, buttons.height) + 2 * stage.barPadY
            Column {
                id: words
                x: stage.barPadSide
                anchors.verticalCenter: parent.verticalCenter
                width: buttons.x - x - stage.barPadSide
                spacing: stage.wordsGap
                Txt { width: parent.width; role: "title"; text: stage.title; color: stage.ink; elide: Text.ElideRight }
                Txt { width: parent.width; role: "sub"; num: true; text: stage.sub; color: Qt.rgba(1, 1, 1, stage.quietAlpha); elide: Text.ElideRight }
            }
            Row {
                id: buttons
                x: stage.width - width - stage.barPadSide
                anchors.verticalCenter: parent.verticalCenter
                spacing: stage.actionGap
                Repeater {
                    model: stage.actions
                    delegate: Button {
                        id: action
                        required property var modelData
                        objectName: modelData.name ?? ""
                        kind: "icon"
                        glyph: modelData.glyph
                        glyphColor: stage.ink
                        glyphSize: Tokens.glyph
                        activeFocusOnTab: false
                        onClicked: modelData.then()
                        HoverHandler { onHoveredChanged: hovered ? Tip.hover(action, action.modelData.tip) : Tip.leave(action) }
                    }
                }
            }
        }
        Item {
            id: room
            y: topBar.height + stage.roomGap
            width: stage.width
            height: captionLine.y - y - stage.roomGap
            Pager {
                id: pager
                anchors.fill: parent
                at: stage.at
                count: stage.count
                fingersTurn: stage.fingersTurn
                onStepped: by => stage.stepped(by)
                onScrolled: (pixels, angle, phased, at) => stage.scrolled(pixels, angle, phased, at)
                onTapped: at => stage.tappedInRoom(at)
            }
        }
        Repeater {
            model: [{ glyph: Tokens.glyphBack, shown: stage.at > 0, left: true, tip: "Before (Left)" },
                    { glyph: Tokens.glyphNext, shown: stage.at >= 0 && stage.at < stage.count - 1, left: false, tip: "After (Right)" }]
            delegate: Rectangle {
                id: step
                required property var modelData
                visible: modelData.shown
                x: modelData.left ? stage.stepGap : stage.width - width - stage.stepGap
                y: room.y + (room.height - height) / 2
                width: stage.stepSize
                height: stage.stepSize
                radius: width / 2
                color: Qt.rgba(0, 0, 0, stage.stepGround + (hover.hovered ? Tokens.hover : 0))
                Glyph { anchors.centerIn: parent; text: step.modelData.glyph; color: stage.ink; font.pixelSize: stage.stepGlyph }
                HoverHandler {
                    id: hover
                    cursorShape: Qt.PointingHandCursor
                    onHoveredChanged: hovered ? Tip.hover(step, step.modelData.tip) : Tip.leave(step)
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: stage.turn(step.modelData.left ? -1 : 1)
                }
            }
        }
        Rectangle {
            visible: stage.said !== ""
            anchors.centerIn: room
            width: saidWords.width + 2 * stage.saidPadX
            height: saidWords.height + 2 * stage.saidPadY
            radius: Math.min(height / 2, stage.saidCorner)
            color: Qt.rgba(0, 0, 0, stage.saidAlpha)
            Txt {
                id: saidWords
                anchors.centerIn: parent
                width: Math.min(implicitWidth, room.width - 2 * (stage.gutter + stage.saidPadX))
                text: stage.said
                color: "white"
                size: stage.saidSize
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
            }
        }
        Item {
            id: captionLine
            y: stripRoom.y - height
            width: stage.width
            height: stage.caption !== "" ? captionWords.implicitHeight + stage.captionPadTop + stage.captionPadBottom : 0
            Txt {
                id: captionWords
                x: stage.gutter
                y: stage.captionPadTop
                width: parent.width - 2 * stage.gutter
                text: stage.caption
                color: stage.ink
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WrapAtWordBoundaryOrAnywhere
            }
        }
        Item {
            id: stripRoom
            y: stage.height - height
            width: stage.width
            height: stage.strip && stage.strip.visible ? stage.strip.height + stage.stripBelow : stage.roomGap
        }
    }
}
