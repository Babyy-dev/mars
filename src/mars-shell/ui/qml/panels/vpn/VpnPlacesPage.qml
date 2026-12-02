pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Vpn panel
    readonly property VpnPlaceList placeList: places
    name: "places"
    title: "Server"

    VpnPlaceList {
        id: places
        width: parent.width
        panel: page.panel
        rows: page.panel.places
        chosen: page.panel.connecting ? page.panel.busy : (page.panel.s.here ?? "")
        working: page.panel.busy ?? ""
        onPicked: key => page.panel.pick(key)
        onAboutAsked: about => page.pages.enter(about)
    }
}
