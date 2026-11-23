pragma ComponentBehavior: Bound
import QtQuick

MessageBubble {
    id: bubble

    required property var message
    required property ChatView chatView
    property bool answerable: true
    signal menuAsked(Item at, real x, real y, string link)

    readonly property string kind: message.kind ?? "text"
    readonly property MessageMedia media: MessageMedia { message: bubble.message }
    readonly property bool picture: media.shown
    readonly property bool sticker: media.sticker
    readonly property bool big: !!message.big
    readonly property bool poll: kind === "poll" && (message.options ?? []).length > 0
    readonly property bool place: kind === "location" && (!!message.latitude || !!message.longitude || !!message.title)
    readonly property bool contact: kind === "contact" && ((message.contacts ?? []).length > 0 || !!message.title)
    readonly property bool document: kind === "document"
    readonly property bool link: kind === "text" && !!message.title
    readonly property bool voice: kind === "voice" || kind === "audio"
    readonly property bool card: place || contact || document || link
    readonly property bool wideCard: link && !!message.wide
    readonly property bool shownWide: picture || wideCard
    readonly property bool leadApart: sticker || (kind === "text" && big)
    readonly property bool named: chatView.group && !message.me && !message.run
    readonly property real pillsRowWidth: {
        let w = -pills.spacing
        for (let i = 0; i < pills.children.length; ++i)
            if (pills.children[i].implicitWidth > 0)
                w += pills.children[i].implicitWidth + pills.spacing
        return pills.visible ? Math.max(0, w) : 0
    }
    readonly property real maxWidth: shownWide ? middle.implicitWidth : chatView.wordsWidth

    mine: !!message.me
    bare: big || sticker
    contentWidth: Math.min(maxWidth, Math.max(lead.implicitWidth, middle.implicitWidth, words.implicitWidth,
                                              code.implicitWidth, pillsRowWidth, transcript.visible ? Tokens.messageWordsNarrow : 0))

    function linkUnder(from: Item, x: real, y: real): string {
        const onCard = link && middle.contains(middle.mapFromItem(from, x, y))
        return onCard ? message.href ?? "" : words.linkUnder(from, x, y)
    }
    function askMenu(from: Item, x: real, y: real): void { menuAsked(from, x, y, linkUnder(from, x, y)) }

    MessageLead {
        id: lead
        width: bubble.contentWidth
        message: bubble.message
        chatView: bubble.chatView
        named: bubble.named
        apart: bubble.leadApart
    }
    Loader {
        id: middle
        width: bubble.contentWidth
        active: bubble.picture || bubble.poll || bubble.card
        sourceComponent: bubble.picture ? (bubble.message.grid ? albumPart : shotPart)
                       : bubble.poll ? pollPart
                       : bubble.place ? placePart
                       : bubble.contact ? contactPart
                       : bubble.document ? documentPart
                       : linkPart
    }
    MessageWords {
        id: words
        width: bubble.contentWidth
        message: bubble.message
        chatView: bubble.chatView
        captionOnly: bubble.shownWide
        voice: bubble.voice
        kindGlyph: !bubble.picture && !bubble.poll && !bubble.card && !bubble.voice && bubble.kind !== "text"
        pollTotal: bubble.poll ? bubble.message.total ?? "" : ""
    }
    MessageTranscript {
        id: transcript
        width: bubble.contentWidth
        message: bubble.message
        chatView: bubble.chatView
    }
    PillButton {
        id: code
        visible: (bubble.message.code ?? "") !== ""
        text: copied ? "Copied" : `Copy ${bubble.message.code ?? ""}`
        tip: "Copy the code"
        property bool copied: false
        onClicked: {
            bubble.chatView.copy(bubble.message.code)
            copied = true
        }
    }
    ReactionPills {
        id: pills
        visible: (bubble.message.reaction_pills ?? []).length > 0
        width: bubble.contentWidth
        reactions: bubble.message.reaction_pills ?? []
        answerable: bubble.answerable
        onPicked: emoji => bubble.chatView.react(bubble.message.id, emoji)
        onWhoWanted: if (bubble.chatView.repliesOffered) bubble.chatView.askReactors(bubble.message, answer => pills.who = answer)
    }

    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        acceptedButtons: Qt.RightButton
        onTapped: (point, button) => bubble.askMenu(parent, point.position.x, point.position.y)
    }
    TapHandler {
        id: longPress
        acceptedDevices: PointerDevice.TouchScreen
        onLongPressed: bubble.askMenu(longPress.parent, longPress.point.position.x, longPress.point.position.y)
    }

    Component {
        id: shotPart
        MessageShot { message: bubble.message; chatView: bubble.chatView }
    }
    Component {
        id: albumPart
        MessageAlbum { message: bubble.message; chatView: bubble.chatView }
    }
    Component {
        id: pollPart
        MessagePoll { message: bubble.message; chatView: bubble.chatView }
    }
    Component {
        id: placePart
        PlaceCard { message: bubble.message; chatView: bubble.chatView }
    }
    Component {
        id: contactPart
        ContactCard { message: bubble.message; chatView: bubble.chatView }
    }
    Component {
        id: documentPart
        DocumentCard { message: bubble.message; chatView: bubble.chatView }
    }
    Component {
        id: linkPart
        LinkCard { message: bubble.message; chatView: bubble.chatView; wide: bubble.wideCard }
    }
}
