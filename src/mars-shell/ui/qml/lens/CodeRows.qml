pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: part

    required property Lens lens
    readonly property var codes: lens.selection ? lens.selection.codes : []
    readonly property int sectionAbove: 12
    readonly property int titleSide: 4

    visible: codes.length > 0
    topPadding: sectionAbove
    spacing: 4

    Repeater {
        model: part.codes
        CodeRow {
            required property var modelData
            x: part.titleSide
            width: part.width - 2 * part.titleSide
            lens: part.lens
            code: modelData
            spread: true
        }
    }
}
