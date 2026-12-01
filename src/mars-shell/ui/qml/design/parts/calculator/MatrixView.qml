pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: view

    property int columns: 1
    property list<string> cells
    property real textSize: Tokens.headline
    property color ink: Theme.fg

    implicitWidth: opening.width + grid.implicitWidth + closing.width + 2 * Tokens.calculatorMatrixColumnGap
    implicitHeight: grid.implicitHeight

    MatrixBracket {
        id: opening
        height: view.height
        ink: view.ink
    }

    Grid {
        id: grid
        x: opening.width + Tokens.calculatorMatrixColumnGap
        columns: Math.max(1, view.columns)
        columnSpacing: Tokens.calculatorMatrixColumnGap
        horizontalItemAlignment: Grid.AlignRight

        Repeater {
            model: view.cells

            Txt {
                required property string modelData
                text: modelData
                size: view.textSize
                num: true
                color: view.ink
            }
        }
    }

    MatrixBracket {
        id: closing
        x: view.width - width
        height: view.height
        closing: true
        ink: view.ink
    }
}
