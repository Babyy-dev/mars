pragma ComponentBehavior: Bound
import QtQuick

DarkStage {
    id: stage

    required property CallCard card
    readonly property var call: card.call
    signal trayAsked(string which)

    readonly property bool video: card.moving
    readonly property bool group: !!call.group
    readonly property bool theirsShown: video && !group && !!call.their_video && !!call.video_in
    readonly property bool tiled: video && group && pictures.count > 0
    readonly property bool faceShown: !theirsShown && !tiled
    readonly property bool oursOn: (!!call.camera || !!call.sharing) && !!call.video_out
    readonly property real aspect: tiled ? Tokens.callGroupAspect : theirsShown && pictures.theirFrame.width > 0
        ? Math.max(Tokens.callAspectMin, Math.min(Tokens.callAspectMax, pictures.theirFrame.width / pictures.theirFrame.height))
        : Tokens.callWideAspect
    readonly property real narrowest: Math.max(Tokens.callMinWidth, actions.implicitWidth + 2 * Tokens.callStagePad)
    readonly property real expandedWidth: card.chosenWidth > 0 ? card.chosenWidth : aspect < 1 ? Tokens.callTallWidth : Tokens.callVideoWidth
    readonly property real targetWidth: !video ? Math.max(Tokens.callVoiceWidth, actions.implicitWidth + 2 * Tokens.callStagePad)
                                      : card.collapsed ? Tokens.callCompactWidth : Math.max(narrowest, expandedWidth)
    readonly property real targetHeight: video ? targetWidth / aspect
                                       : face.implicitHeight + actions.implicitHeight + 3 * Tokens.callStagePad
    readonly property real controlsTop: height - actions.height - Tokens.callStagePad

    function settle(): void {
        wide.jump(targetWidth)
        tall.jump(targetHeight)
    }
    function follow(contentWidth: real): void {
        wide.jump(contentWidth)
        tall.jump(contentWidth / aspect)
    }

    width: Math.round(wide.value)
    height: Math.round(tall.value)
    radius: Tokens.callStageCorner

    Spring { id: wide; feel: Feels.glide; target: stage.targetWidth }
    Spring { id: tall; feel: Feels.glide; target: stage.targetHeight }

    PhotoBackdrop {
        anchors.fill: parent
        visible: stage.faceShown
        corner: stage.radius
        picture: stage.call.picture ?? ""
    }
    CallPictures {
        id: pictures
        anchors.fill: parent
        call: stage.call
        corner: stage.radius
        theirs: stage.theirsShown
        tiles: stage.video && stage.group
        tilesTop: stage.card.collapsed ? Tokens.callTileGap : head.y + head.height + Tokens.callStagePad
        tilesBottom: stage.card.collapsed ? stage.height - Tokens.callTileGap : stage.controlsTop - Tokens.callStagePad
        tilesSide: Tokens.callStageCorner - Tokens.control
    }
    Scrim {
        anchors.left: parent.left
        anchors.right: parent.right
        height: Tokens.roundControl * 2
        radius: stage.radius
        visible: stage.theirsShown
    }
    Scrim {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: stage.height - stage.controlsTop + Tokens.roundControl
        radius: stage.radius
        fromBottom: true
        visible: stage.theirsShown || (stage.tiled && stage.card.collapsed)
    }
    CallFace {
        id: face
        x: Tokens.callStagePad
        y: stage.video ? Math.max(Tokens.callStagePad, (stage.controlsTop - height) / 2) : Tokens.callStagePad
        width: stage.width - 2 * Tokens.callStagePad
        visible: stage.faceShown
        call: stage.call
        line: lineWords.text
        small: stage.card.collapsed
    }
    CallHead {
        id: head
        x: Tokens.callStagePad
        y: Tokens.callStagePad
        width: stage.width - 3 * Tokens.callStagePad - Tokens.roundControlCompact
        current: !stage.faceShown && !stage.card.collapsed
        name: stage.call.name ?? ""
        line: lineWords.text
    }
    Fade {
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Tokens.callStagePad
        width: sizing.width
        height: sizing.height
        current: stage.video
        RoundControl {
            id: sizing
            objectName: "inbox.call.size"
            compact: true
            captioned: false
            glyph: stage.card.collapsed ? Tokens.glyphExpand : Tokens.glyphCollapse
            tip: stage.card.collapsed ? "Make the call bigger" : "Make the call small"
            onClicked: stage.card.setCollapsed(!stage.card.collapsed)
        }
    }
    Fade {
        readonly property real across: Math.max(Tokens.callSelfMin, stage.width * Tokens.callSelfShare)
        x: stage.width - width - Tokens.callStagePad
        y: stage.controlsTop - height - Tokens.callStagePad
        width: across
        height: Math.round(across / (stage.aspect < 1 ? 1 / Tokens.callWideAspect : Tokens.callWideAspect))
        current: stage.video && !stage.card.collapsed
        SelfView {
            anchors.fill: parent
            source: stage.video && stage.oursOn ? stage.call.video_out : ""
            mirror: !stage.call.sharing
            offWords: stage.call.camera_note === "off" ? "Camera key off" : stage.call.camera_note === "silent" ? "No picture" : "Camera off"
            tip: stage.call.camera_note === "off" ? "Your camera is switched off with Fn+F11: it comes on with the key"
                 : stage.call.camera_note === "silent" ? "Your camera isn't giving a picture" : ""
        }
    }
    CallActions {
        id: actions
        anchors.horizontalCenter: parent.horizontalCenter
        y: stage.controlsTop
        card: stage.card
        onTrayAsked: which => stage.trayAsked(which)
    }
    CallLine {
        id: lineWords
        call: stage.call
        now: stage.card.now
        service: stage.call.service_name ?? ""
    }
}
