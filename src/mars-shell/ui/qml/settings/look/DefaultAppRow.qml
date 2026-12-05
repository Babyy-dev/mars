pragma ComponentBehavior: Bound
import QtQuick

SettingsRow {
    id: row

    required property var role
    required property string kind
    required property var act

    readonly property string forAll: "*for-all"
    readonly property var apps: role.choices ?? []
    readonly property var currentApp: role.app ?? null
    readonly property string current: currentApp ? currentApp.id : ""
    readonly property var elsewhere: role.elsewhere ?? []
    readonly property bool mixed: elsewhere.length > 0 && current !== "" && !appPick.holding && !spreading.holding
    readonly property var shownApp: appPick.holding ? apps.find(app => app.id === appPick.shown) ?? null : currentApp

    function spread(): void {
        spreading.choose(true, (_, done) => row.act(row.current, done))
    }

    lead: Tokens.glyphApps
    iconNames: shownApp && shownApp.icon ? [shownApp.icon] : null
    value: !shownApp ? (apps.length > 0 ? "Not set" : "None installed")
        : shownApp.installed === false ? "Not installed" : shownApp.name
    sub: !mixed ? "" : elsewhere.length === 1 ? `Some ${kind} open in ${elsewhere[0].app.name}`
        : `Some ${kind} open in other apps`
    enabled: apps.length > 0
    busy: appPick.holding || spreading.holding
    pickOptions: apps.map(app => [app.name, app.id, "", app.icon ? [app.icon] : null])
        .concat(mixed ? [null, [`Use ${currentApp?.name ?? ""} for all ${kind}`, forAll]] : [])
    pickChosen: appPick.shown
    onPickMade: id => id === forAll ? spread() : appPick.choose(id, row.act)

    HeldPick { id: appPick; inEffect: row.current }
    HeldPick { id: spreading; inEffect: row.elsewhere.length === 0 }
}
