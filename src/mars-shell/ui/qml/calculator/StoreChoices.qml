pragma ComponentBehavior: Bound
import QtQuick
import Mars.Calculator

Column {
    id: choices

    required property string value
    required property VariableNaming naming
    signal chosen(string name)

    function chooseTyped(): void {
        const name = nameField.text.trim()
        if (name !== "")
            chosen(name)
    }

    width: letterGrid.implicitWidth
    spacing: Tokens.relatedGap

    Item {
        width: choices.width
        height: heading.implicitHeight

        Txt {
            id: heading
            role: "strong"
            text: "Save as"
        }
        Txt {
            x: heading.width + Tokens.gap
            width: choices.width - x
            role: "sub"
            num: true
            horizontalAlignment: Text.AlignRight
            elide: Text.ElideRight
            text: choices.value
        }
    }

    Grid {
        id: letterGrid
        columns: Tokens.calculatorLettersPerRow
        spacing: Tokens.calculatorLetterGap

        Repeater {
            model: choices.naming.letters

            LetterChoice {
                required property nameLetter modelData
                letter: modelData.letter
                taken: modelData.taken
                onPicked: choices.chosen(modelData.letter)
            }
        }
    }

    Row {
        spacing: Tokens.controlGap

        Field {
            id: nameField
            width: choices.width - saveButton.width - Tokens.controlGap
            focus: true
            placeholder: "Longer name, like rate"
            onAccepted: choices.chooseTyped()
        }
        Button {
            id: saveButton
            kind: "primary"
            text: "Save"
            enabled: nameField.text.trim() !== ""
            onClicked: choices.chooseTyped()
        }
    }
}
