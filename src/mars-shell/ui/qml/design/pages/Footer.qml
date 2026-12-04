pragma ComponentBehavior: Bound
import QtQuick

Txt {
    property string tone: "note"
    property int inset: Tokens.rowInset
    x: inset
    width: Math.min((parent ? parent.width : 200) - 2 * inset, Tokens.readWidth)
    topPadding: Tokens.footerAbove
    wrapMode: Text.Wrap
    role: tone === "danger" ? "danger" : "sub"
}
