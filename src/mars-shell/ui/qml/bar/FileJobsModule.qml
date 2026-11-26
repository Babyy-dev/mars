pragma ComponentBehavior: Bound
import QtQuick

BarModule {
    id: module

    required property var summary
    readonly property int active: summary.active ?? 0
    readonly property int troubled: summary.troubled ?? 0

    tooltip: summary.asking ? "A copy is waiting for your answer"
           : active > 0 ? (active === 1 ? "1 file job running" : `${active} file jobs running`)
           : troubled === 1 ? "A file job ended with problems" : `${troubled} file jobs ended with problems`
    icon: Component {
        RingedGlyph {
            glyph: Tokens.glyphArriving
            glyphSize: module.glyphSize
            color: module.summary.asking || module.troubled > 0 ? Theme.orange : module.glyphColor
            progress: module.summary.fraction ?? 0
        }
    }
    leftClick: () => Shell.dispatch("toggle", "fileops")
}
