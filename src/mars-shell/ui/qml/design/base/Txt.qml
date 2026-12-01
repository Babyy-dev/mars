pragma ComponentBehavior: Bound
import QtQuick

Text {
    property bool num: false
    property bool mono: false
    property string role: ""
    readonly property real bodyAlpha: 0.75
    readonly property int emptyPadding: 24
    property real size: role === "emoji" ? Math.round(Tokens.emojiLarge * Tokens.emojiScale)
                       : role === "figure" ? Tokens.figure
                       : role === "display" ? Tokens.display
                       : role === "headline" ? Tokens.headline
                       : role === "title" || role === "empty" ? Tokens.title
                       : role === "sub" || role === "meta" || role === "header" || role === "minor" || role === "danger" ? Tokens.secondary
                       : role === "caption" ? Tokens.caption
                       : role === "body" ? Tokens.bodyClass
                       : Tokens.body
    readonly property bool _bold: role === "headline" || role === "title" || role === "strong" || role === "header"
    color: role === "sub" || role === "meta" || role === "header" ? Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
         : role === "caption" || role === "minor" || role === "empty" ? Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
         : role === "danger" ? Theme.red
         : role === "accent" ? Theme.accent
         : role === "body" ? Theme.alpha(Theme.fg, bodyAlpha)
         : Theme.fg
    font.family: role === "minor" || mono ? Tokens.fontMono : role === "emoji" ? Tokens.fontEmoji : Tokens.fontText
    font.pixelSize: Math.round(size * TextZoom.factor)
    font.weight: role === "figure" ? Font.Light
               : role === "display" || role === "nameUnread" ? Font.Bold : _bold ? Font.DemiBold : role === "name" ? Font.Medium : Tokens.weight
    font.features: num ? { "tnum": 1 } : {}
    padding: role === "empty" ? emptyPadding : 0
    renderType: Text.NativeRendering
    textFormat: Text.PlainText
    verticalAlignment: Text.AlignVCenter
}
