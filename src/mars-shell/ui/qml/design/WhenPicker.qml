pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: picker

    property string action: "Done"
    property real inset: 0
    property date when: firstChoice()
    readonly property bool ahead: Clock.minute > 0 && when.getTime() > Date.now()
    readonly property real dayMs: 86400000
    signal picked(real at)

    spacing: Tokens.pad

    function firstChoice(): date {
        const soon = new Date()
        soon.setMinutes(Math.ceil((soon.getMinutes() + 1) / Tokens.scheduleStepMinutes) * Tokens.scheduleStepMinutes + Tokens.scheduleLeadMinutes, 0, 0)
        return soon
    }
    function shifted(days: int, minutes: int): date {
        const next = new Date(when.getTime())
        next.setDate(next.getDate() + days)
        next.setMinutes(next.getMinutes() + minutes)
        return next
    }
    function dayWords(day: date): string {
        const today = new Date()
        const diff = Math.round((new Date(day).setHours(0, 0, 0, 0) - today.setHours(0, 0, 0, 0)) / dayMs)
        return diff === 0 ? "Today" : diff === 1 ? "Tomorrow" : Qt.formatDate(day, "ddd d MMM")
    }

    component Stepper: Row {
        id: stepper
        property string words
        signal stepped(int by)
        spacing: Tokens.chatMarkGap
        Button {
            kind: "icon"
            glyph: Tokens.glyphBack
            activeFocusOnTab: false
            onClicked: stepper.stepped(-1)
        }
        Txt {
            anchors.verticalCenter: parent.verticalCenter
            width: Tokens.whenStepperWords
            horizontalAlignment: Text.AlignHCenter
            num: true
            text: stepper.words
            WheelSteps { anchors.fill: parent; onStepped: by => stepper.stepped(-by) }
        }
        Button {
            kind: "icon"
            glyph: Tokens.glyphNext
            activeFocusOnTab: false
            onClicked: stepper.stepped(1)
        }
    }

    Row {
        id: steps
        x: picker.inset
        spacing: Tokens.pad
        Stepper {
            objectName: "when.day"
            words: picker.dayWords(picker.when)
            onStepped: by => picker.when = picker.shifted(by, 0)
        }
        Stepper {
            objectName: "when.time"
            words: Qt.formatTime(picker.when, "HH:mm")
            onStepped: by => picker.when = picker.shifted(0, by * Tokens.scheduleStepMinutes)
        }
    }
    Item {
        width: steps.width + 2 * picker.inset
        height: done.implicitHeight
        Txt {
            anchors.left: parent.left
            anchors.leftMargin: picker.inset
            anchors.verticalCenter: parent.verticalCenter
            visible: !picker.ahead
            role: "error"
            text: "That time has passed"
        }
        Button {
            id: done
            objectName: "when.done"
            anchors.right: parent.right
            anchors.rightMargin: picker.inset
            kind: "primary"
            enabled: picker.ahead
            text: picker.action
            onClicked: if (picker.when.getTime() > Date.now()) picker.picked(picker.when.getTime() / 1000)
        }
    }
}
