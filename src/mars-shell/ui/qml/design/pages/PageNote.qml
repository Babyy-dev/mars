import QtQuick

Txt {
    x: Tokens.pad
    width: parent ? parent.width - 2 * Tokens.pad : implicitWidth
    role: "sub"
    wrapMode: Text.Wrap
}
