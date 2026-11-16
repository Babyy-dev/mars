pragma ComponentBehavior: Bound
import QtQuick
import QtMultimedia

Item {
    id: voice

    required property ChatView chatView
    property string messageId
    readonly property bool playing: player.playbackState === MediaPlayer.PlayingState
    readonly property real duration: player.duration
    readonly property real share: duration > 0 ? player.position / duration : 0
    readonly property string remaining: clock(playing || player.position > 0 ? duration - player.position : duration)

    function clock(ms: real): string {
        const seconds = Math.max(0, Math.floor(ms / 1000))
        return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`
    }
    function toggle(message: var): void {
        if (messageId === message.id) {
            playing ? player.pause() : player.play()
            return
        }
        stop()
        if (!message.media) {
            chatView.act("fetch", { message: message.id })
            return
        }
        messageId = message.id
        player.source = "file://" + message.media
        player.play()
        if (message.kind === "voice" && !message.me)
            chatView.act("played", { message: message.id })
    }
    function stop(): void {
        player.stop()
        player.source = ""
        messageId = ""
    }

    MediaPlayer {
        id: player
        audioOutput: AudioOutput {}
        onMediaStatusChanged: if (mediaStatus === MediaPlayer.EndOfMedia) voice.stop()
        onErrorOccurred: voice.stop()
    }
}
