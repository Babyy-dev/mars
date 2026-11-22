pragma ComponentBehavior: Bound
import QtQuick

Fade {
    id: toast

    property string text
    property string actionText: "Undo"
    property bool shown: false
    signal undone()

    current: shown
    implicitWidth: card.implicitWidth
    implicitHeight: card.implicitHeight

    function offer(words: string): void {
        text = words
        shown = true
        dismissal.restart()
    }
    function dismiss(): void {
        shown = false
        dismissal.stop()
    }

    Timer { id: dismissal; interval: Tokens.undoToastMs; onTriggered: toast.shown = false }

    Glass {
        id: card
        pill: true
        packed: true
        padded: true
        width: implicitWidth
        height: implicitHeight

        Row {
            spacing: Tokens.controlGap
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                text: toast.text
            }
            Button {
                text: toast.actionText
                onClicked: {
                    toast.dismiss()
                    toast.undone()
                }
            }
        }
    }
}
