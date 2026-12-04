pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: page

    property string error
    property string failedThing
    property string title
    property string glyph
    property bool titled: true
    property bool listShown: true
    property bool saveBarShown: false
    property real reach: 0
    property var lastSent: ({})
    default property alias rows: content.data
    property alias head: headBox.data
    property alias titleTrail: titleTrailBox.data
    property alias aside: asideBox.data
    readonly property ScrollBox scroller: list
    readonly property Item pin: pinBox
    readonly property real pinLine: edges.fade
    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    signal endReached()

    function run(verb: string, args: var, then: var): void {
        runFor(verb, verb, args, then)
    }
    function runFor(thing: string, verb: string, args: var, then: var): void {
        Core.call(verb, args, replyCallback(thing, then))
    }
    function launch(verb: string, args: var, then: var): void {
        Launch.call(verb, args, replyCallback(verb, then))
    }
    function replyCallback(thing: string, then: var): var {
        if (failedThing === thing)
            showFailure("", "")
        const sent = (lastSent[thing] ?? 0) + 1
        lastSent[thing] = sent
        return (ok, reply) => {
            if (then)
                then(ok, reply)
            if (!ok && page.lastSent[thing] === sent)
                page.showFailure(thing, Format.failure(reply))
        }
    }
    function showFailure(thing: string, failure: string): void {
        failedThing = thing
        error = failure
    }

    PageTitle {
        id: pageTitle
        x: page.inset + Tokens.pad
        y: Tokens.settingsPaneX
        visible: page.titled && page.title !== ""
        glyph: page.glyph
        text: page.title
    }
    Item {
        id: headBox
        x: page.inset
        y: pageTitle.visible ? pageTitle.y + pageTitle.height + (height > 0 ? Tokens.groupGap : 0) : Tokens.settingsPaneX
        width: page.contentWidth
        height: childrenRect.y + childrenRect.height
    }
    Txt {
        id: banner
        x: page.inset + Tokens.pad
        y: headBox.y + headBox.height
        width: Math.min(page.contentWidth - 2 * Tokens.pad, Tokens.readWidth)
        topPadding: Tokens.pad
        visible: text !== ""
        role: "danger"
        wrapMode: Text.Wrap
        text: page.error
    }
    FadeEdges {
        id: edges
        y: banner.y + (banner.visible ? banner.implicitHeight : 0)
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        hold: pinBox.height > 0 ? fade + pinBox.height : 0
        ScrollBox {
            id: list
            anchors.fill: parent
            maxHeight: height
            visible: page.listShown
            reach: page.reach
            onEndReached: page.endReached()
            Column {
                id: content
                x: page.inset
                width: page.contentWidth
                topPadding: pageTitle.visible ? Tokens.groupGap : 0
                bottomPadding: Tokens.settingsPaneBottom + (page.saveBarShown ? Tokens.saveBarRoom : 0)
            }
        }
    }
    MouseArea {
        y: edges.y
        width: page.width
        height: edges.hold
        enabled: edges.hold > 0
        acceptedButtons: Qt.AllButtons
        hoverEnabled: true
        Item {
            id: pinBox
            x: page.inset
            y: edges.fade
            width: page.contentWidth
            height: childrenRect.height
        }
    }
    Item {
        id: titleTrailBox
        x: page.inset + page.contentWidth - width
        y: pageTitle.y + (pageTitle.height - height) / 2
        width: childrenRect.x + childrenRect.width
        height: childrenRect.y + childrenRect.height
        visible: pageTitle.visible
    }
    Item {
        id: asideBox
        anchors.fill: parent
    }
}
