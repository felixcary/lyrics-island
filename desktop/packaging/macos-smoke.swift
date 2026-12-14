// CI smoke test: a stand-in player that publishes a known song to macOS Now Playing (MediaRemote),
// so the app under test has something to follow. Usage: macos-smoke <audio file> <seconds to run>
import AppKit
import AVFoundation
import MediaPlayer

setvbuf(stdout, nil, _IONBF, 0)
let args = CommandLine.arguments
let app = NSApplication.shared
app.setActivationPolicy(.accessory)

// Real audio output makes this process the system's now-playing app.
var player: AVAudioPlayer?
do {
    player = try AVAudioPlayer(contentsOf: URL(fileURLWithPath: args[1]))
    player?.numberOfLoops = -1
    player?.volume = 0.05
    print("audio playing:", player?.play() ?? false)
} catch {
    print("audio failed:", error)
}

// A song with synced lyrics on LRCLIB, 20 s in so a lyric line is current.
let center = MPNowPlayingInfoCenter.default()
center.nowPlayingInfo = [
    MPMediaItemPropertyTitle: "Never Gonna Give You Up",
    MPMediaItemPropertyArtist: "Rick Astley",
    MPMediaItemPropertyAlbumTitle: "Whenever You Need Somebody",
    MPMediaItemPropertyPlaybackDuration: 213.0,
    MPNowPlayingInfoPropertyElapsedPlaybackTime: 20.0,
    MPNowPlayingInfoPropertyPlaybackRate: 1.0,
]
center.playbackState = .playing

let commands = MPRemoteCommandCenter.shared()
for (name, cmd) in [
    ("play", commands.playCommand), ("pause", commands.pauseCommand),
    ("toggle", commands.togglePlayPauseCommand), ("next", commands.nextTrackCommand),
    ("previous", commands.previousTrackCommand),
] {
    cmd.isEnabled = true
    _ = cmd.addTarget { _ in
        print("command received:", name)
        return .success
    }
}

DispatchQueue.main.asyncAfter(deadline: .now() + (Double(args[2]) ?? 60)) { exit(0) }
app.run()
