pragma ComponentBehavior: Bound
import QtQuick

Item {
    property bool wide: true
    width: 1
    height: wide ? Tokens.groupGap : Tokens.pad
}
