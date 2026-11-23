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
    readonly property string file: film ? message.poster ?? "" : message.media || (message.poster ?? "")
    readonly property string still: file !== "" ? file : thumb
}
