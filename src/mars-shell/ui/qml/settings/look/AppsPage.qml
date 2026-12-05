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
    readonly property bool coreConnected: Core.connected
    readonly property var roleNames: ({ browser: "Web browser", mail: "Mail", files: "Files", terminal: "Terminal",
        text: "Text editor", images: "Images", video: "Video", music: "Music", pdf: "PDF" })
    property var roles: []
    readonly property var namedRoles: roles.filter(known => roleNames[known.role] !== undefined)

    function setBrowser(change: var, then: var): void {
        run("apps.browser", change, then)
    }
    function readRoles(): void {
        if (!coreConnected)
            return
        run("handlers.roles", {}, (ok, reply) => {
            if (ok)
                page.roles = reply.roles ?? []
        })
    }
    function setRole(role: string, app: string, done: var): void {
        runFor(`default.${role}`, "handlers.set_role", { role: role, app: app }, (ok, reply) => {
            done(ok, reply)
            if (ok)
                page.readRoles()
        })
    }

    Component.onCompleted: readRoles()
    onCoreConnectedChanged: readRoles()
    Topic { id: appsTopic; name: "apps" }
    aside: Menu { id: menu }

    Header { text: "Default apps"; first: true; visible: page.namedRoles.length > 0 }
    SettingsGroup {
        visible: page.namedRoles.length > 0
        Repeater {
            model: page.namedRoles
            DefaultAppRow {
                id: roleRow
                required property var modelData
                title: page.roleNames[roleRow.modelData.role]
                current: roleRow.modelData.current ?? ""
                apps: roleRow.modelData.choices ?? []
                pickMenu: menu
                act: (app, done) => page.setRole(roleRow.modelData.role, app, done)
            }
        }
    }
    PageNote {
        visible: appsTopic.ready && !page.hasBrowser && page.namedRoles.length === 0
        role: "empty"
        text: "No apps"
    }
    Header { text: "Browser"; first: page.namedRoles.length === 0; visible: page.hasBrowser }
    SettingsGroup {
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
}
