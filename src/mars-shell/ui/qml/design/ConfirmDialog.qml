pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: dialog

    property string title
    property string text
    property string action
    property bool isOpen: false
    property var whenConfirmed: null
    signal cancelled()

    readonly property int cardWidth: 380
    readonly property int buttonsAbove: 18

    function ask(heading: string, words: string, actionName: string, then: var): void {
        const whole = Window.window ? Window.window.contentItem : null
        if (whole && parent !== whole)
            parent = whole
        title = heading
        text = words
        action = actionName
        whenConfirmed = then
        isOpen = true
        presence.enter()
        confirmButton.forceActiveFocus()
    }
    function finish(confirmed: bool): void {
        if (!isOpen)
            return
        isOpen = false
        presence.leave(null)
        const then = whenConfirmed
        whenConfirmed = null
        if (confirmed && then)
            then()
        else
            cancelled()
    }

    anchors.fill: parent
    z: 1000
    visible: isOpen || presence.moving
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape) {
            dialog.finish(false)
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
            acceptedButtons: Qt.AllButtons
            hoverEnabled: true
            onPressed: dialog.finish(false)
        }
    }

    Presence {
        id: presence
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
                Txt {
                    width: parent.width
                    role: "sub"
                    wrapMode: Text.Wrap
                    text: dialog.text
                }
                Item {
                    width: parent.width
                    height: dialog.buttonsAbove + buttons.height
                    Row {
                        id: buttons
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        spacing: Tokens.controlGap
                        Button {
                            kind: "plain"
                            filled: true
                            text: "Cancel"
                            onClicked: dialog.finish(false)
                        }
                        Button {
                            id: confirmButton
                            kind: "primary"
                            text: dialog.action
                            onClicked: dialog.finish(true)
                        }
                    }
                }
            }
        }
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; z: -1 }
    }
}
