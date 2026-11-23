pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: spoken

    required property string words
    required property real wordsX
    required property real shownWidth
    required property real slid
    required property real alpha
    required property real captionAmount
    required property real rowHeight
    required property real inset
    readonly property int textFade: 28
    readonly property int edgeFade: 14
    readonly property int captionIndent: 2
    readonly property real wordsAdvance: wordsMetrics.advanceWidth
    readonly property real captionAdvance: captionMetrics.advanceWidth

    TextMetrics { id: wordsMetrics; font: wordsText.font; text: spoken.words }
    TextMetrics { id: captionMetrics; font: wordsText.font; text: "Hands-free" }

    Item {
        id: wordsBox
        visible: spoken.shownWidth > 1 && spoken.words !== ""
        x: spoken.wordsX
        width: spoken.shownWidth
        height: spoken.rowHeight
        clip: true
        layer.enabled: true
        PixelSnap.active: true
        layer.effect: ShaderEffect {
            readonly property real slidBy: Math.max(0, spoken.slid)
            property real span: wordsBox.width
            property real leftFade: Math.min(0.45 * span, spoken.textFade)
            property real rightFade: Math.min(0.45 * span, spoken.edgeFade)
            property real leftAlpha: 1 - Tokens.unit(slidBy / spoken.textFade)
            property real rightAlpha: 1 - Tokens.unit((spoken.wordsAdvance - slidBy - span) / spoken.edgeFade)
            fragmentShader: "qrc:/shaders/fadeends.frag.qsb"
        }
        Txt {
            id: wordsText
            x: -Math.max(0, spoken.slid)
            height: spoken.rowHeight
            text: spoken.words
            font.weight: Font.DemiBold
            color: Theme.alpha(Theme.fg, 0.92 * Tokens.unit(spoken.alpha))
        }
    }

    Txt {
        visible: spoken.captionAmount > 0.01
        x: spoken.inset + spoken.captionIndent
        height: spoken.rowHeight
        text: "Hands-free"
        font.weight: Font.DemiBold
        color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha * Tokens.unit(spoken.captionAmount))
    }
}
