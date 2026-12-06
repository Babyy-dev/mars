pragma ComponentBehavior: Bound
import QtQuick

WholeTextEdit {
    id: read

    property string shown
    property bool rich: false
    property bool markdown: false
    property bool mono: false
    property color linkColor: Theme.accent
    property real size: Tokens.body
    readonly property string pageStyle: {
        const base = font.pixelSize
        const scaled = factor => Math.round(base * factor)
        const gap = scaled(0.75)
        return `<style>
            a { color: ${linkColor}; text-decoration: none; }
            p, ul, ol, pre, blockquote, table { margin-top: 0px; margin-bottom: ${gap}px; }
            h1, h2, h3, h4, h5, h6 { font-weight: 600; margin-top: ${scaled(1.1)}px; margin-bottom: ${scaled(0.4)}px; }
            h1 { font-size: ${scaled(1.55)}px; } h2 { font-size: ${scaled(1.3)}px; } h3 { font-size: ${scaled(1.12)}px; }
            h4, h5, h6 { font-size: ${base}px; }
            li { margin-bottom: ${scaled(0.2)}px; }
            pre { white-space: pre-wrap; margin-left: ${scaled(0.6)}px; font-family: '${Tokens.fontMono}'; font-size: ${scaled(0.9)}px; }
            code { font-family: '${Tokens.fontMono}'; font-size: ${scaled(0.92)}px; }
            blockquote { margin-left: ${gap}px; }
            th, td { padding: ${scaled(0.3)}px ${scaled(0.5)}px; }
            th { font-weight: 600; }
        </style>`
    }

    text: markdown ? pageStyle + shown
        : rich ? `<style>a { color: ${linkColor}; } img { vertical-align: middle; }</style>${shown}`
        : shown
    textFormat: markdown || rich ? TextEdit.RichText : TextEdit.PlainText
    readOnly: true
    selectByMouse: true
    activeFocusOnPress: false
    wrapMode: TextEdit.WrapAtWordBoundaryOrAnywhere
    color: Theme.fg
    selectionColor: Tokens.selection
    selectedTextColor: Theme.fg
    font.family: mono ? Tokens.fontMono : Tokens.fontText
    font.pixelSize: Math.round(size * TextZoom.factor)
    font.weight: Tokens.weight
    renderType: Text.NativeRendering

    function linkUnder(from: Item, x: real, y: real): string {
        const point = mapFromItem(from, x, y)
        return visible ? read.linkAt(point.x, point.y) : ""
    }

    onSelectedTextChanged: if (selectedText !== "" && !activeFocus) forceActiveFocus()
    Keys.onEscapePressed: event => {
        event.accepted = selectedText !== ""
        deselect()
    }

    HoverHandler { cursorShape: read.hoveredLink !== "" ? Qt.PointingHandCursor : Qt.IBeamCursor }
}
