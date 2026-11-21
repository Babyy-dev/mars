pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Sound panel
    required property Topic sinks
    name: "several"
    title: "Play on Several"

    readonly property string joiner: " + "
    readonly property var picked: panel.severalPicked
    readonly property var candidates: (sinks.list ?? []).filter(row => row.name !== panel.togetherNode)

    function descriptionOf(names: var): string {
        return candidates.filter(row => names.indexOf(row.name) >= 0).map(row => panel.sinkTitle(row)).join(joiner)
    }
    function toggle(name: string, on: bool): void {
        panel.severalPicked = on ? picked.concat([name]) : picked.filter(n => n !== name)
        const names = candidates.map(row => row.name).filter(n => picked.indexOf(n) >= 0)
        panel.playTogether(names, descriptionOf(names))
    }

    ScrollBox {
        width: parent.width
        maxHeight: Math.max(page.panel.mainHeight - Tokens.navHeight, Tokens.tallPageMaxHeight)

        Footer { text: "Switch on two or more outputs to play on all of them at once." }
        Group {
            width: parent.width
            Repeater {
                model: page.candidates
                SettingsRow {
                    id: choice
                    required property var modelData
                    required property int index
                    objectName: "sound.several." + index
                    title: page.panel.sinkTitle(modelData)
                    lead: modelData.glyph
                    indent: index > 0
                    trail: Component {
                        Switch {
                            objectName: "sound.several.switch." + choice.index
                            checked: page.picked.indexOf(choice.modelData.name) >= 0
                            onToggled: on => {
                                page.toggle(choice.modelData.name, on)
                                checked = Qt.binding(() => page.picked.indexOf(choice.modelData.name) >= 0)
                            }
                        }
                    }
                }
            }
        }
    }
}
