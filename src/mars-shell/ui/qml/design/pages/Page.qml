pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page
    property string name: "main"
    property string title: ""
    property Pages pages: null
    default property alias content: body.data
    implicitHeight: body.childrenRect.height
    signal back()

    Item {
        id: navbar
        visible: page.title !== ""
        width: page.width
        height: page.title !== "" ? 28 : 0
        RoundedBox {
            id: backButton
            height: 28
            width: backRow.implicitWidth + 12
            radius: Tokens.control
            color: backHover.hovered ? Theme.alpha(Theme.fg, Tokens.hoverBare) : Theme.alpha(Theme.fg, 0)
            Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
            Row {
                id: backRow
                x: 4
                height: parent.height
                spacing: 2
                Glyph { height: parent.height; text: Tokens.glyphBack; color: Theme.accent; font.pixelSize: Tokens.body }
                Txt { height: parent.height; text: page.pages ? page.pages.backLabel : ""; color: Theme.accent }
            }
            HoverHandler { id: backHover; cursorShape: Qt.PointingHandCursor }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: { page.back(); if (page.pages) page.pages.back() } }
        }
        Txt {
            anchors.centerIn: parent
            width: Math.min(implicitWidth, parent.width - 2 * backButton.width)
            elide: Text.ElideRight
            text: page.title
            font.weight: Font.DemiBold
        }
    }
    Item {
        id: body
        y: navbar.visible ? Tokens.navHeight : 0
        width: page.width
        height: childrenRect.height
    }
}
