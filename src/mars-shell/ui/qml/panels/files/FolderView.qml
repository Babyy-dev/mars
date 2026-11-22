pragma ComponentBehavior: Bound
import QtQuick

Item {
    required property FileBrowser browser
    property int across: 1

    function reveal(index: int): void {}
    function itemAt(index: int): Item { return null }
    function key(event: KeyEvent): bool { return false }
}
