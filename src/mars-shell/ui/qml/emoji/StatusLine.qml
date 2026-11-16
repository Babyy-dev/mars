pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: status

    required property Emoji panel
    readonly property real inset: 6
    readonly property real lineTop: 2
    readonly property real lineHeight: 24
    readonly property real textWidth: width - 2 * inset - hintText.implicitWidth - inset

    readonly property string hint: {
        const c = panel.current
        if (panel.tray.length)
            return "↵ insert all   ⌫ undo"
        if (panel.tab === "kitchen" && panel.base === "")
            return "↵ mix it"
        if (c && c.kind === "mix")
            return "↵ paste sticker   ⌫ back"
        if (c && c.kind === "emoji")
            return (c.tones && c.tones.length ? "⌃T tone   " : "") + (c.mix ? "⌃K mix   " : "") + "⌃↵ more"
        return "⌃↵ pick more"
    }
    height: lineTop + lineHeight

    Txt {
        visible: status.panel.tray.length === 0
        x: status.inset
        y: status.lineTop
        height: status.lineHeight
        width: status.textWidth
        role: "meta"
        elide: Text.ElideRight
        text: status.panel.current ? status.panel.current.name : ""
    }
    Text {
        visible: status.panel.tray.length > 0
        x: status.inset
        y: status.lineTop
        height: status.lineHeight
        width: status.textWidth
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideLeft
        font.family: Tokens.fontEmoji
        font.pixelSize: Math.round(Tokens.glyph * Tokens.emojiScale)
        text: status.panel.tray.map(t => t.text).join("")
    }
    Txt {
        id: hintText
        x: status.width - status.inset - width
        y: status.lineTop
        height: status.lineHeight
        role: "caption"
        text: status.hint
    }
}
