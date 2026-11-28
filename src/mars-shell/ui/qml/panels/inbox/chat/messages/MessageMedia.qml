pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    property var message: ({})

    readonly property string kind: message.kind ?? ""
    readonly property bool film: kind === "video"
    readonly property bool sticker: kind === "sticker"
    readonly property bool photo: kind === "image" || sticker
    readonly property bool shown: film || photo
    readonly property var viewable: ["image", "video"]
    readonly property string thumb: message.thumb ?? ""
    readonly property string file: fileOf(message)
    readonly property string still: stillOf(message)
    readonly property bool animatedFile: /\.gif$/i.test(file)

    function fileOf(shown: var): string {
        return shown.kind === "video" ? shown.poster ?? "" : shown.media || (shown.poster ?? "")
    }
    function stillOf(shown: var): string {
        const drawn = fileOf(shown)
        return drawn !== "" ? drawn : shown.thumb ?? ""
    }
}
