pragma ComponentBehavior: Bound
import QtQuick
import Mars.Calculator

Flickable {
    id: strip

    signal inserted(string name)
    signal matrixPicked(string name, int rows, int columns, list<string> cells)
    signal menuAsked(VariableChip chip, real x, real y)

    implicitHeight: chips.count > 0 ? Tokens.calculatorVariableHeight + Tokens.calculatorStripBottom : 0
    contentWidth: row.implicitWidth
    contentHeight: height
    flickableDirection: Flickable.HorizontalFlick
    boundsBehavior: Flickable.StopAtBounds
    clip: true

    WheelSideways { flickable: strip }

    Row {
        id: row
        spacing: Tokens.calculatorVariableGap

        Repeater {
            id: chips
            model: Engine.variables

            VariableChip {
                id: chip
                required property string name
                required property string value
                required property int rows
                required property int columns
                required property list<string> cells

                variableName: name
                variableValue: value
                matrixRows: rows
                matrixColumns: columns
                onMenuAsked: (x, y) => strip.menuAsked(chip, x, y)
                onClicked: {
                    if (chip.isMatrix)
                        strip.matrixPicked(chip.name, chip.rows, chip.columns, chip.cells)
                    else
                        strip.inserted(chip.name)
                }
            }
        }
    }
}
