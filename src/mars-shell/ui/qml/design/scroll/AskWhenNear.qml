pragma ComponentBehavior: Bound
import QtQuick

NearView {
    id: asking

    required property CoreReplies from
    required property var args
    readonly property string key: asking.from.keyOf(asking.args)
    property string watched
    property var reply
    readonly property bool connected: Core.connected

    function follow(): void {
        asking.from.unwatch(asking.watched, asking)
        asking.watched = asking.key
        asking.from.watch(asking.key, asking)
        asking.reply = asking.from.replies[asking.key]
        asking.askIfNear()
    }
    function askIfNear(): void {
        if (asking.near)
            asking.from.ask(asking.args)
    }
    function lost(): void {
        asking.from.lost(asking.args)
    }
    function loaded(): void {
        asking.from.loaded(asking.args)
    }

    onNearChanged: askIfNear()
    onKeyChanged: follow()
    onConnectedChanged: if (connected) askIfNear()
    Component.onCompleted: follow()
    Component.onDestruction: if (asking.from) asking.from.unwatch(asking.watched, asking)
}
