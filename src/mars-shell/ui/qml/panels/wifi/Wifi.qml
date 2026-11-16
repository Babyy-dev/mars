pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: wifi
    name: "wifi"
    end: true
    contentReady: wifiCard.ready

    onOpening: words => wifiCard.reset(words)
    onClosing: wifiCard.leave()
    onKeyPressed: event => {
        if (event.key === Qt.Key_Escape && wifiCard.stepBack())
            event.accepted = true
    }

    WifiCard {
        id: wifiCard
        following: wifi.inUse
        isOpen: wifi.isOpen
        onCloseAsked: wifi.close()
    }
}
