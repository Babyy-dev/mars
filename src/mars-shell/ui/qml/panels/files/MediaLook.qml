pragma ComponentBehavior: Bound
import QtQuick
import QtMultimedia

Column {
    id: media

    required property string path
    required property var file
    required property int size
    required property bool autoplay
    property bool started: autoplay
    readonly property bool playing: player.playbackState === MediaPlayer.PlayingState
    readonly property bool film: player.hasVideo

    function start(): void {
        started = true
        player.play()
    }

    spacing: Tokens.groupGap

    Item {
        anchors.horizontalCenter: parent.horizontalCenter
        width: media.size
        height: media.size

        VideoOutput {
            id: output
            anchors.fill: parent
            visible: media.film
            fillMode: VideoOutput.PreserveAspectFit
        }
        FilePicture {
            anchors.fill: parent
            visible: !media.film
            size: media.size
            large: true
            file: media.file
        }
        PlayButton {
            anchors.centerIn: parent
            shown: !media.started
            diameter: Tokens.previewPlay
            onBubble: true
            onClicked: media.start()
        }
    }
    PlayControls {
        width: media.width
        visible: media.started
        playing: media.playing
        busy: player.mediaStatus === MediaPlayer.LoadingMedia || player.mediaStatus === MediaPlayer.BufferingMedia
        position: player.position / 1000
        length: player.duration / 1000
        onToggled: media.playing ? player.pause() : player.play()
        onSeeked: seconds => player.setPosition(seconds * 1000)
    }
    MediaPlayer {
        id: player
        source: Shell.fileUrl(media.path)
        videoOutput: output
        audioOutput: media.playing ? sound : null
        onMediaStatusChanged: {
            if (mediaStatus === MediaPlayer.LoadedMedia && !media.started)
                pause()
            else if (mediaStatus === MediaPlayer.EndOfMedia)
                media.started = media.autoplay
        }
        Component.onCompleted: if (media.autoplay) play()
    }
    AudioOutput {
        id: sound
    }
}
