pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: appCard

    required property var card
    property string kicker
    property bool wide: false
    signal aimed(Item source, list<Item> parts, real corner, string id)
    signal picked(Item source, list<Item> parts, real corner, string id)
    signal installAsked(string id)

    readonly property int wideHeight: 340
    readonly property int halfHeight: 280
    readonly property int wideIcon: 56
    readonly property int halfIcon: 48
    readonly property real wideWordsShare: 0.42
    readonly property real wideShotFrom: 0.44
    readonly property real halfShotFrom: 0.08
    readonly property int shotTop: 24
    readonly property int footSide: wide ? 28 : 20
    readonly property int footBottom: wide ? 26 : 18
    readonly property real shotAspect: 9 / 16
    readonly property real fadeFrom: 0.35
    readonly property real fadeTo: 0.8

    readonly property string shotUrl: card.shot?.url ?? ""
    property string shotPath
    readonly property BrandArt brand: BrandArt { colour: appCard.card.colour ?? "" }
    readonly property color art: brand.art
    readonly property color ink: brand.ink
    readonly property var row: ({ id: card.app, state: card.state, desktop: card.desktop })
    readonly property list<Item> parts: [lockup.iconItem, lockup.nameItem, lockup.summaryItem, button]

    function aim(): void {
        aimed(appCard, parts, Tokens.card, card.app)
    }
    function pick(): void {
        picked(appCard, parts, Tokens.card, card.app)
    }
    function fetchShot(): void {
        shotPath = ""
        const asked = shotUrl
        if (asked === "")
            return
        Core.call("store.shot", { url: asked }, (ok, reply) => {
            if (ok && asked === appCard.shotUrl)
                appCard.shotPath = reply.path
        })
    }

    onShotUrlChanged: fetchShot()
    Component.onCompleted: fetchShot()

    pressed: tap.pressed
    implicitHeight: wide ? wideHeight : halfHeight
    activeFocusOnTab: true
    Keys.onPressed: event => {
        if (ListKeys.activates(event)) {
            event.accepted = true
            appCard.pick()
        }
    }
    Accessible.role: Accessible.Button
    Accessible.name: card.name
    Accessible.onPressAction: appCard.pick()

    Rectangle {
        id: ground
        width: appCard.width
        height: appCard.height
        radius: Tokens.card
        color: appCard.art
    }

    ShotPicture {
        readonly property real from: appCard.width * (appCard.wide ? appCard.wideShotFrom : appCard.halfShotFrom)
        x: from
        y: appCard.shotTop
        width: appCard.wide ? appCard.width - from - Tokens.cardPad : appCard.width - 2 * from
        height: Math.min(width * appCard.shotAspect, appCard.height - y - Tokens.cardPad)
        path: appCard.shotPath
        blurhash: appCard.card.shot?.blurhash ?? ""
    }

    Rectangle {
        width: appCard.width
        height: appCard.height
        radius: Tokens.card
        gradient: Gradient {
            GradientStop { position: appCard.fadeFrom; color: Theme.alpha(appCard.art, 0) }
            GradientStop { position: appCard.fadeTo; color: appCard.art }
        }
    }

    Tint {
        width: appCard.width
        height: appCard.height
        radius: Tokens.card
        level: hover.hovered ? Tokens.hover : 0
        firm: tap.pressed ? Tokens.selected : 0
    }

    Item {
        id: foot
        x: appCard.footSide
        width: appCard.wide ? appCard.width * appCard.wideWordsShare : appCard.width - 2 * appCard.footSide
        height: Math.max(lockup.implicitHeight, button.implicitHeight)
        y: appCard.height - height - appCard.footBottom

        AppLockup {
            id: lockup
            width: button.visible ? button.x - Tokens.pad : foot.width
            anchors.verticalCenter: parent.verticalCenter
            icon: appCard.card.icon ?? ""
            name: appCard.card.name
            summary: button.stageLine !== "" ? button.stageLine : appCard.card.summary ?? ""
            kicker: appCard.kicker
            iconSize: appCard.wide ? appCard.wideIcon : appCard.halfIcon
            nameRole: appCard.wide ? "display" : "headline"
            ink: appCard.ink
        }

        AppButton {
            id: button
            x: foot.width - width
            anchors.verticalCenter: parent.verticalCenter
            row: appCard.row
            onInstallAsked: id => appCard.installAsked(id)
        }
    }

    TipHover { id: hover; parent: appCard.hits }
    TapHandler {
        id: tap
        parent: appCard.hits
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onPressedChanged: if (pressed) appCard.aim()
        onTapped: appCard.pick()
    }

    FocusRing {
        visible: appCard.activeFocus
        around: ground
        cornerRadius: Tokens.card
    }
}
