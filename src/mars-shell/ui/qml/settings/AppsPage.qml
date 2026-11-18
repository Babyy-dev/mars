pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page

    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    readonly property var browser: appsTopic.data.browser ?? ({})
    readonly property bool hasBrowser: !!browser.installed
    readonly property bool followsTheme: !!browser.follow_theme
    readonly property bool translucent: !!browser.translucent
    readonly property bool sitesOn: !!browser.sites?.on
    readonly property var sites: browser.sites?.list ?? []
    property string error

    function setBrowser(change: var, settled: var): void {
        error = ""
        Core.call("apps.browser", change, (ok, reply) => {
            settled()
            if (!ok)
                page.error = reply.msg ?? reply.code ?? ""
        })
    }

    Topic { id: appsTopic; name: "apps" }

    Txt {
        id: failure
        x: page.inset + Tokens.pad
        y: Tokens.settingsPaneX
        width: page.contentWidth - 2 * Tokens.pad
        visible: text !== ""
        role: "error"
        wrapMode: Text.Wrap
        text: page.error
    }
    FadeEdges {
        y: page.error !== "" ? failure.y + failure.implicitHeight : 0
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        ScrollBox {
            anchors.fill: parent
            maxHeight: height

            Gap { height: Tokens.settingsPaneX }
            Txt {
                x: page.inset + Tokens.pad
                width: page.contentWidth - 2 * Tokens.pad
                visible: appsTopic.ready && !page.hasBrowser
                role: "empty"
                text: "No apps"
            }
            Header { x: page.inset; width: page.contentWidth; text: "Browser"; first: true; visible: page.hasBrowser }
            SettingsGroup {
                x: page.inset
                width: page.contentWidth
                visible: page.hasBrowser
                SettingsRow {
                    title: "Follow theme"
                    trail: Component {
                        Switch {
                            id: followSwitch
                            checked: page.followsTheme
                            onToggled: on => page.setBrowser({ follow_theme: on }, () => followSwitch.checked = Qt.binding(() => page.followsTheme))
                        }
                    }
                }
                SettingsRow {
                    title: "Translucent"
                    sub: "Fully after the browser restarts"
                    enabled: page.followsTheme
                    trail: Component {
                        Switch {
                            id: translucentSwitch
                            checked: page.translucent
                            onToggled: on => page.setBrowser({ translucent: on }, () => translucentSwitch.checked = Qt.binding(() => page.translucent))
                        }
                    }
                }
                SettingsRow {
                    title: "Websites"
                    sub: "Recolour supported sites to match the theme"
                    visible: page.sites.length > 0
                    enabled: page.followsTheme
                    trail: Component {
                        Switch {
                            id: sitesSwitch
                            checked: page.sitesOn
                            onToggled: on => page.setBrowser({ sites: on }, () => sitesSwitch.checked = Qt.binding(() => page.sitesOn))
                        }
                    }
                }
                Repeater {
                    model: page.sites.length
                    SettingsRow {
                        id: siteRow
                        required property int index
                        readonly property var site: page.sites[index] ?? ({ id: "", name: "", on: false })
                        nested: true
                        title: site.name
                        enabled: page.sitesOn
                        trail: Component {
                            Switch {
                                id: siteSwitch
                                checked: siteRow.site.on
                                onToggled: on => page.setBrowser({ site: { id: siteRow.site.id, on: on } }, () => siteSwitch.checked = Qt.binding(() => siteRow.site.on))
                            }
                        }
                    }
                }
            }
            Gap { height: Tokens.settingsPaneBottom }
        }
    }
}
