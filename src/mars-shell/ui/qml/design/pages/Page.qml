pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page
    property string name: "main"
    property string title: ""
    property string backName: title
    property string backTo
    property Pages pages: null
    property Component trail: null
    default property alias content: body.data
    implicitHeight: body.childrenRect.height

    Item {
        id: navbar
        visible: page.title !== ""
        width: page.width
        height: page.title !== "" ? Tokens.navBarHeight : 0
        RoundedBox {
            id: backButton
            height: Tokens.navBarHeight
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
                Txt { height: parent.height; text: page.backTo === "" ? "" : page.pages.backNameOf(page); color: Theme.accent }
            }
            HoverHandler { id: backHover; cursorShape: Qt.PointingHandCursor }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.pages.stepBack() }
        }
        Txt {
            anchors.centerIn: parent
            width: Math.min(implicitWidth, parent.width - 2 * Math.max(backButton.width, trailer.width))
            elide: Text.ElideRight
            text: page.title
            font.weight: Font.DemiBold
        }
        Loader {
            id: trailer
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            sourceComponent: page.trail
            active: page.trail !== null
        }
    }
    Item {
        id: body
        y: navbar.visible ? Tokens.navHeight : 0
        width: page.width
        height: childrenRect.height
    }
}
