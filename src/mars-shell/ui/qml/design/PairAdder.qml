pragma ComponentBehavior: Bound
import QtQuick

Group {
    id: adder
    property string first
    property string second
    signal added(string first, string second)
    width: parent ? parent.width : implicitWidth
    Item {
        width: adder.width
        height: Tokens.fieldHeight + 2 * Tokens.fieldGap
        Row {
            id: line
            x: Tokens.pad
            y: Tokens.fieldGap
            readonly property real fieldWidth: (adder.width - 2 * Tokens.pad - arrow.width - addButton.width - Tokens.fieldGap) / 2
            Field { id: firstField; width: line.fieldWidth; placeholder: adder.first; onAccepted: secondField.focusField() }
            Txt { id: arrow; role: "meta"; height: Tokens.fieldHeight; leftPadding: Tokens.fieldGap; rightPadding: Tokens.fieldGap; text: "→" }
            Field { id: secondField; width: line.fieldWidth; placeholder: adder.second; onAccepted: addButton.add() }
            Item { width: Tokens.fieldGap; height: 1 }
            Button {
                id: addButton
                kind: "primary"
                text: "Add"
                enabled: firstField.text.trim() !== "" && secondField.text.trim() !== ""
                onClicked: add()
                function add(): void {
                    if (!enabled) {
                        (firstField.text.trim() !== "" ? secondField : firstField).focusField()
                        return
                    }
                    adder.added(firstField.text.trim(), secondField.text.trim())
                    firstField.clear()
                    secondField.clear()
                    firstField.focusField()
                }
            }
        }
    }
}
