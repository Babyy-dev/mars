import QtQuick

Txt {
    x: Tokens.pad
    width: parent ? Math.min(parent.width - 2 * Tokens.pad, Tokens.readWidth) : implicitWidth
    role: "sub"
    wrapMode: Text.Wrap
}
