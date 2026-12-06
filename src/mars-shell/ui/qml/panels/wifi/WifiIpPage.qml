pragma ComponentBehavior: Bound
import QtQuick

WifiAddressPage {
    id: page
    name: "ip"
    title: "Configure IP"
    verb: "wifi.configure_ip"
    saved: panel.netSettings.ip ?? ({})
    filled: !manual || (address.text.trim() !== "" && mask.text.trim() !== "" && router.text.trim() !== "")
    changed: manual !== !!saved.manual
        || (manual && (address.text.trim() !== (saved.address ?? "") || mask.text.trim() !== (saved.mask ?? "") || router.text.trim() !== (saved.router ?? "")))

    onDrafted: {
        const live = panel.detailJoined ? panel.link.live ?? ({}) : ({})
        const from = saved.manual ? saved : live
        address.setText(from.address ?? "")
        mask.setText(from.mask ?? "")
        router.setText(from.router ?? "")
    }
    onEntered: if (manual) address.focusField()
    onPicked: wantsManual => {
        if (wantsManual)
            address.focusField()
    }
    onSaveAsked: send({ address: address.text.trim(), mask: mask.text.trim(), router: router.text.trim() })

    Gap {}
    Group {
        width: parent.width
        FieldRow {
            id: address
            objectName: "wifi.ip.address"
            title: "IP Address"
            placeholder: "Required"
            onEdited: page.edit()
            onAccepted: mask.focusField()
        }
        FieldRow {
            id: mask
            objectName: "wifi.ip.mask"
            title: "Subnet Mask"
            placeholder: "Required"
            onEdited: page.edit()
            onAccepted: router.focusField()
        }
        FieldRow {
            id: router
            objectName: "wifi.ip.router"
            title: "Router"
            placeholder: "Required"
            onEdited: page.edit()
            onAccepted: page.save()
        }
    }
}
