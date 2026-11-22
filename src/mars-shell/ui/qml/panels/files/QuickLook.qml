pragma ComponentBehavior: Bound
import QtQuick

Lightbox {
    id: look

    required property FileLook looked
    property var file: ({})
    readonly property bool lookedHere: showing && looked.path === (file.path ?? "")
    readonly property var details: lookedHere ? looked.details : null
    readonly property string peek: lookedHere ? looked.peek : ""
    readonly property string facts: [details?.kind_text ?? Format.fileKind(file.kind ?? ""),
                                     file.size === null || file.size === undefined ? "" : Format.bytes(file.size),
                                     lookedHere ? looked.dimensions : ""]
                                    .filter(part => part !== "").join(" · ")

    bright: false

    function show(chosen: var, source: Item): void {
        file = chosen
        open(source)
    }

    FilePicture {
        id: picture
        anchors.horizontalCenter: parent.horizontalCenter
        visible: look.peek === ""
        size: Tokens.pickerQuickLook
        large: true
        file: look.looked.pictured(look.file)
    }
    Txt {
        anchors.horizontalCenter: parent.horizontalCenter
        visible: look.peek !== ""
        width: Tokens.pickerQuickLook
        mono: true
        role: "sub"
        wrapMode: Text.WrapAnywhere
        maximumLineCount: Tokens.pickerPeekLines
        elide: Text.ElideRight
        text: look.peek
    }
    Row {
        anchors.horizontalCenter: parent.horizontalCenter
        spacing: Tokens.iconGap
        Txt {
            id: name
            role: "strong"
            width: Math.min(implicitWidth, Tokens.pickerQuickLook)
            elide: Text.ElideMiddle
            text: look.file.name ?? ""
        }
        Txt {
            anchors.baseline: name.baseline
            role: "sub"
            text: look.facts
        }
    }
}
