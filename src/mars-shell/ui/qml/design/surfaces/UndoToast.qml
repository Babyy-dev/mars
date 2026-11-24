pragma ComponentBehavior: Bound
import QtQuick

Appear {
    id: toast

    property string text
    property string actionText: "Undo"
    signal undone()

    origin: Qt.point(0.5, 1)
    lift: Tokens.saveBarLift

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
