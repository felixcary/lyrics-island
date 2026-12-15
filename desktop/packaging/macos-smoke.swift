// CI smoke test helper.
//   macos-smoke <audio file> <seconds to run>: a stand-in player that publishes a known song with a cover to
//     macOS Now Playing (MediaRemote), so the app under test has something to follow.
//   macos-smoke click: clicks where a first-run pill sits (top centre of the main screen) to expand the card.
//   macos-smoke click-window <w> <h> <dx> <dy>: clicks (dx, dy) inside the on-screen window sized w x h points.
import AppKit
import AVFoundation
import MediaPlayer

setvbuf(stdout, nil, _IONBF, 0)
let args = CommandLine.arguments

func click(_ x: Double, _ y: Double) {
    for type in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
        CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)?
            .post(tap: .cghidEventTap)
        usleep(80_000)
    }
    print("clicked at", x, y)
}

if args.count > 1 && args[1] == "click" {
    // First run places the pill 10 px under the menu bar, centred; aim into its upper half, clear of the
    // resize band along its bottom edge. CGEvent points are top-left based.
    _ = NSApplication.shared
    let screen = NSScreen.main!
    click(screen.frame.midX, screen.frame.maxY - screen.visibleFrame.maxY + 10 + 12)
    exit(0)
}

if args.count > 5 && args[1] == "click-window" {
    let n = args[2...5].map { Double($0) ?? 0 }
    // Window bounds are readable without screen-recording permission (titles aren't), so match by size.
    let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    for info in list {
        guard let dict = info[kCGWindowBounds as String], let r = CGRect(dictionaryRepresentation: dict as! CFDictionary),
              abs(r.width - n[0]) < 2, abs(r.height - n[1]) < 2 else { continue }
        print("window of", info[kCGWindowOwnerName as String] ?? "?", "at", r.origin)
        click(r.minX + n[2], r.minY + n[3])
        exit(0)
    }
    print("no window sized", n[0], "x", n[1])
    exit(1)
}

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

// A generated 600 px cover: diagonal gradient with a label, so it's easy to spot in the screenshots.
let cover = NSImage(size: NSSize(width: 600, height: 600), flipped: false) { rect in
    NSGradient(starting: NSColor(red: 0.95, green: 0.35, blue: 0.45, alpha: 1),
               ending: NSColor(red: 0.25, green: 0.30, blue: 0.85, alpha: 1))?.draw(in: rect, angle: -45)
    let label = NSAttributedString(string: "SMOKE", attributes: [
        .font: NSFont.boldSystemFont(ofSize: 120), .foregroundColor: NSColor.white,
    ])
    let s = label.size()
    label.draw(at: NSPoint(x: (rect.width - s.width) / 2, y: (rect.height - s.height) / 2))
    return true
}

// A song with synced lyrics on LRCLIB, 20 s in so a lyric line is current.
let center = MPNowPlayingInfoCenter.default()
center.nowPlayingInfo = [
    MPMediaItemPropertyTitle: "Never Gonna Give You Up",
    MPMediaItemPropertyArtist: "Rick Astley",
    MPMediaItemPropertyAlbumTitle: "Whenever You Need Somebody",
    MPMediaItemPropertyPlaybackDuration: 213.0,
    MPMediaItemPropertyArtwork: MPMediaItemArtwork(boundsSize: cover.size) { _ in cover },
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
