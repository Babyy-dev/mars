pragma ComponentBehavior: Bound
import QtQuick

Txt {
    property string tone: "note"
    property int inset: Tokens.rowInset
    x: inset
    width: (parent ? parent.width : 200) - 2 * inset
    topPadding: Tokens.footerAbove
    wrapMode: Text.Wrap
    role: tone === "danger" ? "danger" : "sub"
}
