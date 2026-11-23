pragma ComponentBehavior: Bound
import QtQuick

BarModule {
    id: module

    required property var summary
    readonly property int active: summary.active ?? 0

    tooltip: summary.asking ? "A copy is waiting for your answer"
           : active === 1 ? "1 file job running" : `${active} file jobs running`
    icon: Component {
        RingedGlyph {
            glyph: Tokens.glyphArriving
            glyphSize: module.glyphSize
            color: module.summary.asking ? Theme.orange : module.glyphColor
            progress: module.summary.fraction ?? 0
        }
    }
    leftClick: () => Shell.dispatch("toggle", "fileops")
}
