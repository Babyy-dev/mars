pragma ComponentBehavior: Bound
import QtQuick

SlideRow {
    id: actions
    required property CallCard card
    readonly property var call: card.call
    readonly property bool full: card.active && !card.collapsed
    readonly property real fullHeight: Tokens.roundControl + Tokens.roundControlCaptionGap + mic.captionHeight
    signal trayAsked(string which)

    spacing: card.collapsed ? Tokens.controlGap : Tokens.callControlGap

    component CallControl: SlideItem {
        id: slot
        property alias glyph: control.glyph
        property alias on: control.on
        property alias caption: control.caption
        property alias tip: control.tip
        property alias kind: control.kind
        property alias usable: control.enabled
        readonly property real captionHeight: control.captionHeight
        signal clicked()
        wide: actions.card.collapsed ? Tokens.roundControlCompact : Tokens.roundControl
        RoundControl {
            id: control
            compact: actions.card.collapsed && !slot.moving
            captioned: !actions.card.collapsed
            onClicked: slot.clicked()
        }
    }
    CallControl {
        id: mic
        present: !actions.card.ringing
        glyph: actions.call.muted ? Tokens.glyphMicOff : Tokens.glyphMic
        on: !!actions.call.muted
        caption: actions.call.muted ? "Muted" : "Mic"
        tip: actions.call.muted ? "Turn the microphone on" : "Mute the microphone"
        onClicked: actions.card.act("inbox.call_mute", { on: !actions.call.muted }, false)
    }
    CallControl {
        present: actions.card.active && !actions.card.bar
        glyph: actions.call.camera ? Tokens.glyphVideoCall : Tokens.glyphVideoOff
        on: !actions.call.camera && !!actions.call.video
        caption: !actions.call.camera && !!actions.call.video ? "Camera off" : "Camera"
        tip: actions.call.camera_note === "off" ? "Your camera is switched off with Fn+F11: it comes on with the key"
             : actions.call.camera_note === "silent" ? "Your camera isn't giving a picture"
             : actions.call.camera ? "Turn your camera off" : "Turn your camera on"
        onClicked: actions.card.act("inbox.call_camera", { on: !actions.call.camera }, false)
    }
    CallControl {
        present: actions.full
        glyph: Tokens.glyphShareScreen
        on: !!actions.call.sharing
        caption: actions.call.sharing ? "Sharing" : "Share"
        tip: actions.call.sharing ? "Stop sharing your screen" : "Share your screen or a window"
        onClicked: actions.card.act("inbox.call_share", { on: !actions.call.sharing }, false)
    }
    CallControl {
        present: actions.full && !!actions.call.group
        glyph: Tokens.glyphHand
        on: !!actions.call.hand
        caption: actions.call.hand ? "Hand up" : "Hand"
        tip: actions.call.hand ? "Lower your hand" : "Raise your hand"
        onClicked: actions.card.act("inbox.call_hand", { on: !actions.call.hand }, false)
    }
    CallControl {
        present: actions.full && !!actions.call.group
        glyph: Tokens.glyphReact
        caption: "React"
        tip: "React for everyone to see"
        onClicked: actions.trayAsked("reacting")
    }
    CallControl {
        present: actions.full
        glyph: Tokens.glyphAddPerson
        caption: "Add"
        tip: "Add someone to the call"
        onClicked: actions.trayAsked("adding")
    }
    CallControl {
        objectName: "inbox.call.decline"
        present: actions.card.ringing
        usable: !actions.card.holding
        kind: "stop"
        glyph: Tokens.glyphHangUp
        caption: "Decline"
        onClicked: actions.card.act("inbox.call_hang_up", {}, true)
    }
    CallControl {
        objectName: "inbox.call.answer"
        present: actions.card.ringing
        usable: !actions.card.holding
        kind: "go"
        glyph: actions.call.video ? Tokens.glyphVideoCall : Tokens.glyphVoiceCall
        caption: "Answer"
        onClicked: actions.card.act("inbox.call_answer", {}, true)
    }
    CallControl {
        objectName: "inbox.call.hang_up"
        present: !actions.card.ringing
        usable: !actions.card.holding
        kind: "stop"
        glyph: Tokens.glyphHangUp
        caption: actions.card.active ? "End" : "Cancel"
        tip: actions.card.active ? "Hang up" : "Cancel the call"
        onClicked: actions.card.act("inbox.call_hang_up", {}, true)
    }
}
