pragma ComponentBehavior: Bound
import QtQuick

Group {
    id: switches
    required property HotspotPage hotspot
    width: parent.width
    SettingsRow {
        size: "tall"
        title: "Personal Hotspot"
        titleStrong: true
        lead: switches.hotspot.glyphHotspot
        leadClass: switches.hotspot.isOn ? "badge on" : "badge"
        sub: switches.hotspot.sub()
        subNum: true
        busy: switches.hotspot.busy || switches.hotspot.asked !== ""
        trail: Component {
            Switch {
                objectName: "wifi.hotspot.power"
                id: hsSwitch
                checked: switches.hotspot.asked !== "" ? switches.hotspot.asked === "start" : switches.hotspot.running
                onToggled: on => {
                    switches.hotspot.power(on)
                    hsSwitch.checked = Qt.binding(() => switches.hotspot.asked !== "" ? switches.hotspot.asked === "start" : switches.hotspot.running)
                }
            }
        }
    }
    SettingsRow {
        visible: switches.hotspot.hs.vpn !== undefined
        title: "Through VPN"
        trail: Component {
            Switch {
                checked: !!switches.hotspot.hs.vpn
                onToggled: on => switches.hotspot.set({ vpn: on }, null)
            }
        }
    }
    SettingsRow {
        visible: switches.hotspot.hs.approve !== undefined
        title: "Approve New Devices"
        trail: Component {
            Switch {
                checked: !!switches.hotspot.hs.approve
                onToggled: on => switches.hotspot.set({ approve: on }, null)
            }
        }
    }
}
