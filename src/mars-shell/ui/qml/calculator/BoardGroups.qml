pragma ComponentBehavior: Bound
import QtQuick
import Mars.Calculator

ScrollBox {
    id: board

    required property Keypad keypad
    readonly property int columns: Math.max(1, Math.floor((width + Tokens.calculatorGroupGap) / (Tokens.calculatorGroupLeast + Tokens.calculatorGroupGap)))
    readonly property real groupWidth: (width - (columns - 1) * Tokens.calculatorGroupGap) / columns

    Grid {
        columns: board.columns
        columnSpacing: Tokens.calculatorGroupGap
        rowSpacing: Tokens.pad

        Repeater {
            model: board.keypad.groups

            Column {
                id: group
                required property keyBlock modelData
                width: board.groupWidth
                spacing: Tokens.padKeyInset

                Txt {
                    x: Tokens.padKeyInset
                    role: "header"
                    text: group.modelData.name
                }
                KeyGrid {
                    width: group.width
                    height: implicitHeight
                    keypad: board.keypad
                    block: group.modelData
                }
            }
        }
    }
}
