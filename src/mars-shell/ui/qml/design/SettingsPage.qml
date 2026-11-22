pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: page

    property string error
    property string title
    property string glyph
    property bool titled: true
    property bool listShown: true
    property real reach: 0
    default property alias rows: list.rows
    property alias head: headBox.data
    property alias aside: asideBox.data
    readonly property ScrollBox scroller: list
    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    signal endReached()

    function failure(reply: var): string {
        return reply.msg ?? reply.code ?? ""
    }
    function run(verb: string, args: var, then: var): void {
        error = ""
        Core.call(verb, args, (ok, reply) => {
            if (then)
                then(ok, reply)
            if (!ok)
                page.error = page.failure(reply)
        })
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
        y: pageTitle.visible ? pageTitle.y + pageTitle.height + (height > 0 ? Tokens.groupGap : 0) : Tokens.settingsPaneX
        width: page.width
        height: childrenRect.y + childrenRect.height
    }
    Txt {
        id: banner
        x: page.inset + Tokens.pad
        y: headBox.y + headBox.height
        width: page.contentWidth - 2 * Tokens.pad
        topPadding: Tokens.pad
        visible: text !== ""
        role: "danger"
        wrapMode: Text.Wrap
        text: page.error
    }
    FadeEdges {
        y: banner.y + (banner.visible ? banner.implicitHeight : 0)
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        ScrollBox {
            id: list
            anchors.fill: parent
            maxHeight: height
            visible: page.listShown
            reach: page.reach
            onEndReached: page.endReached()
            Item {
                visible: pageTitle.visible
                width: 1
                height: visible ? Tokens.groupGap : 0
            }
        }
    }
    Item {
        id: asideBox
        anchors.fill: parent
    }
}
