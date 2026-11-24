pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: row

    required property Lens lens
    required property var code
    property bool spread: false
    readonly property int widestChars: 34
    readonly property var glyphs: ({ code: Tokens.glyphQr, link: Tokens.glyphLink, email: Tokens.glyphEmail, phone: Tokens.glyphPhone })
    readonly property bool opens: (code.uri ?? null) !== null

    spacing: 8

    Glyph { id: mark; text: row.glyphs[row.code.kind] ?? Tokens.glyphQr; anchors.verticalCenter: parent.verticalCenter }
    Txt {
        id: content
        anchors.verticalCenter: parent.verticalCenter
        text: row.code.text
        width: row.spread ? row.width - mark.width - copy.width - (open.visible ? open.width : 0) - row.spacing * (open.visible ? 3 : 2)
                          : Math.min(implicitWidth, measure.advanceWidth)
        elide: Text.ElideMiddle
        TextMetrics { id: measure; font: content.font; text: "0".repeat(row.widestChars) }
    }
    Button {
        id: open
        anchors.verticalCenter: parent.verticalCenter
        visible: row.opens
        rounded: true
        glyph: row.code.kind === "email" ? Tokens.glyphNewMail : Tokens.glyphEarth
        text: row.code.kind === "email" ? "Email" : "Open"
        onClicked: row.lens.act("open:" + row.code.uri)
    }
    Button {
        id: copy
        anchors.verticalCenter: parent.verticalCenter
        rounded: true
        glyph: Tokens.glyphCopy
        text: "Copy"
        onClicked: row.lens.act("copy:" + row.code.text)
    }
}
