pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: steps

    property var lines: []

    spacing: Tokens.askStepGap

    Repeater {
        model: steps.lines
        Row {
            id: step
            required property var modelData
            required property int index
            width: steps.width
            Txt {
                width: Tokens.askStepNumber
                role: "strong"
                num: true
                color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
                text: String(step.index + 1)
            }
            ReadText {
                width: parent.width - Tokens.askStepNumber
                color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
                size: Tokens.secondary
                rich: true
                shown: step.modelData
                onLinkActivated: link => Launch.call("spawn.open", { uri: link }, Core.logged("inbox: open a link"))
            }
        }
    }
}
