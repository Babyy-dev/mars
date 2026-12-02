pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: view

    required property ScrollBox box
    required property Item item
    required property real ahead
    readonly property real top: view.box.topOf(view.item)
    readonly property bool near: view.top < view.box.viewBottom + view.ahead
                                 && view.top + view.item.height > view.box.viewTop - view.ahead
}
