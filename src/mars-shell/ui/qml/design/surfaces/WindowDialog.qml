pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: dialog

    property string title
    property bool isOpen: false
    property real cardWidth: Tokens.windowDialogWidth
    property Item firstFocus: null
    property Item returnTo: null
    property bool scrimDismisses: true
    default property alias content: body.data
    property alias buttons: buttonRow.data
    property alias leading: leadingRow.data
    signal dismissed()

    readonly property int underMenus: 900
    readonly property int buttonsAbove: 18

    function open(): void {
        const window = Window.window
        if (!window)
            return
        if (parent !== window.contentItem)
            parent = window.contentItem
        if (!isOpen)
            returnTo = window.activeFocusItem
        isOpen = true
        presence.enter()
        if (firstFocus)
            firstFocus.forceActiveFocus()
        else
            forceActiveFocus()
    }
    function close(): void {
        if (!isOpen)
            return
        isOpen = false
        presence.leave(null)
        const back = returnTo
        returnTo = null
        if (back)
            back.forceActiveFocus()
    }
    function shake(): void { shaker.play() }
    function dismiss(): void {
        if (!isOpen)
            return
        close()
        dismissed()
    }

    anchors.fill: parent
    z: underMenus
    visible: isOpen || presence.moving
    Keys.onPressed: event => {
        if (dialog.isOpen && event.key === Qt.Key_Escape) {
            dialog.dismiss()
            event.accepted = true
        }
    }

    Rectangle {
        anchors.fill: parent
        color: Qt.rgba(0, 0, 0, Tokens.scrimAlpha)
        opacity: dialog.isOpen ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: Tokens.layerFadeMs; easing.type: Easing.OutQuad } }
        MouseArea {
            anchors.fill: parent
            enabled: dialog.isOpen
            acceptedButtons: Qt.AllButtons
            hoverEnabled: true
            onPressed: {
                if (dialog.scrimDismisses)
                    Qt.callLater(dialog.dismiss)
            }
        }
    }

    Shake { id: shaker }

    Presence {
        id: presence
        transform: Translate { x: shaker.offset }
        anchors.centerIn: parent
        width: implicitWidth
        height: implicitHeight
        fitsCard: true
        holdAt: Qt.point(0.5, 0.5)
        Glass {
            padded: true
            inset: Tokens.settingsCardPad + Tokens.pad
            ground: 1
            Column {
                width: dialog.cardWidth
                spacing: Tokens.fieldGap
                Txt {
                    width: parent.width
                    role: "title"
                    wrapMode: Text.Wrap
                    text: dialog.title
                }
                Column {
                    id: body
                    width: parent.width
                    spacing: Tokens.fieldGap
                }
                Item {
                    width: parent.width
                    height: dialog.buttonsAbove + Math.max(buttonRow.height, leadingRow.height)
                    Row {
                        id: leadingRow
                        width: parent.width - buttonRow.width - Tokens.gap
                        anchors.left: parent.left
                        anchors.bottom: parent.bottom
                        spacing: Tokens.controlGap
                    }
                    Row {
                        id: buttonRow
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        spacing: Tokens.controlGap
                    }
                }
            }
        }
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; z: -1 }
    }
}
