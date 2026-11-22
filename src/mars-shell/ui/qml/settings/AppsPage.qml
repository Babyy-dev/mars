pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var browser: appsTopic.data.browser ?? ({})
    readonly property bool hasBrowser: !!browser.installed
    readonly property bool followsTheme: !!browser.follow_theme
    readonly property bool translucent: !!browser.translucent
    readonly property bool sitesOn: !!browser.sites?.on
    readonly property var sites: browser.sites?.list ?? []

    function setBrowser(change: var, then: var): void {
        run("apps.browser", change, then)
    }

    Topic { id: appsTopic; name: "apps" }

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
                    checked: page.followsTheme
                    act: (on, done) => page.setBrowser({ follow_theme: on }, done)
                }
            }
        }
        SettingsRow {
            title: "Translucent"
            sub: "Fully after the browser restarts"
            enabled: page.followsTheme
            trail: Component {
                Switch {
                    checked: page.translucent
                    act: (on, done) => page.setBrowser({ translucent: on }, done)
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
                    checked: page.sitesOn
                    act: (on, done) => page.setBrowser({ sites: on }, done)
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
                        checked: siteRow.site.on
                        act: (on, done) => page.setBrowser({ site: { id: siteRow.site.id, on: on } }, done)
                    }
                }
            }
        }
    }
    Gap { height: Tokens.settingsPaneBottom }
}
