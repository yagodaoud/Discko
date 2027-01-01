// Tests for the YouTube Music classification and bridge on macOS.
// To run:
//   swiftc -swift-version 5 mac/YouTubeMusic.swift mac/Music.swift mac/AppleMusic.swift mac/Event.swift mac/Language.swift mac/tests/main.swift -o /tmp/discko-yt-tests && /tmp/discko-yt-tests && rm /tmp/discko-yt-tests
import AppKit

private func check(_ cond: Bool, _ msg: String) {
    if !cond { fputs("FAIL: \(msg)\n", stderr); exit(1) }
}

// 1. Decoding JSON from recorded MediaRemote samples
let sample = """
{"clients":[
  {"bundle":"app.zen-browser.zen","name":"Zen","pid":83470,"playing":true,"title":"Nude","artist":"Radiohead - Topic","album":"In Rainbows","duration":255.0,"elapsed":40.0,"timestamp":1000.0,"rate":1.0,"mediaType":"kMRMediaRemoteMediaTypeAudio","artId":"a1","artFile":"/tmp/a","artW":544,"artH":544,"commands":[0,1,2,4,5,24]},
  {"bundle":"com.google.Chrome","name":"Google Chrome","pid":1234,"playing":true,"title":"Building a PC","artist":"Tech Channel","album":"","duration":900.0,"elapsed":120.0,"timestamp":1000.0,"rate":1.0,"mediaType":"kMRMediaRemoteMediaTypeAudio","artId":"b1","artFile":"","artW":600,"artH":338,"commands":[0,1,2,24]},
  {"bundle":"rocks.spotifast.Spotifast","name":"Spotifast","pid":61132,"playing":false,"title":"Other","artist":"Band","album":"Alb","duration":200.0,"elapsed":10.0,"timestamp":1000.0,"rate":0.0,"mediaType":"","artId":"","artFile":"","artW":0,"artH":0,"commands":[0,1,2,4,5,24]}
]}
"""
let clients = MediaClient.decode(Data(sample.utf8))
check(clients.count == 3, "decoded 3 clients")

// 2. Recognizing dedicated apps and browsers (Zen and Firefox included)
check(YouTubeMusic.isDedicated("com.google.Chrome.app.cinhimbnkkaeohfgghhklpknlkffjgod"), "Chrome PWA")
check(YouTubeMusic.isDedicated("com.microsoft.edgemac.app.cinhimbnkkaeohfgghhklpknlkffjgod"), "Edge PWA")
check(YouTubeMusic.isDedicated("com.brave.Browser.app.cinhimbnkkaeohfgghhklpknlkffjgod"), "Brave PWA")
check(YouTubeMusic.isDedicated("com.github.th-ch.youtube-music"), "th-ch desktop")
check(YouTubeMusic.isDedicated("com.github.pear-devs.pear-desktop"), "Pear desktop")
check(YouTubeMusic.isDedicated("com.apple.Safari.WebApp.ABC123", extraBundles: ["com.apple.Safari.WebApp.ABC123"]), "Safari WebApp")
check(!YouTubeMusic.isDedicated("com.google.Chrome"), "Chrome not dedicated")
for b in ["app.zen-browser.zen", "org.mozilla.firefox", "com.google.Chrome", "com.microsoft.edgemac", "com.brave.Browser", "company.thebrowser.Browser", "com.apple.Safari"] {
    check(YouTubeMusic.isBrowser(b), "browser \(b)")
}
check(!YouTubeMusic.isBrowser("rocks.spotifast.Spotifast"), "Spotifast not browser")

// 3. Classification: music with an album, music without one (square cover), 16:9 and 4:3 video rejected
check(YouTubeMusic.accept(clients[0]), "Zen music with album + 544x544 accepted")
check(!YouTubeMusic.accept(clients[1]), "Chrome 16:9 (600x338) video rejected")
check(!YouTubeMusic.accept(clients[2]), "Spotifast ignored")

let geckoNoAlbum = MediaClient(bundle: "app.zen-browser.zen", name: "Zen", pid: 83470, playing: true, title: "Song", artist: "Artist", album: "", duration: 156, elapsed: 44, timestamp: 1000, rate: 1, mediaType: "", artId: "", artFile: "/tmp/s", artW: 544, artH: 544, commands: [0, 1, 2, 4, 5, 24])
check(YouTubeMusic.accept(geckoNoAlbum), "Zen music without album + 544x544 accepted")

let zenYT169 = MediaClient(bundle: "app.zen-browser.zen", name: "Zen", pid: 83470, playing: true, title: "Vlog", artist: "Channel", album: "", duration: 600, elapsed: 10, timestamp: 1000, rate: 1, mediaType: "", artId: "", artFile: "", artW: 600, artH: 338, commands: [0, 1, 2, 24])
let zenYT169WithAlbum = MediaClient(bundle: "app.zen-browser.zen", name: "Zen", pid: 83470, playing: true, title: "Vlog", artist: "Channel", album: "Something", duration: 600, elapsed: 10, timestamp: 1000, rate: 1, mediaType: "", artId: "", artFile: "", artW: 1280, artH: 720, commands: [0, 1, 2, 24])
let zenYT43 = MediaClient(bundle: "app.zen-browser.zen", name: "Zen", pid: 83470, playing: true, title: "Old", artist: "Channel", album: "", duration: 600, elapsed: 10, timestamp: 1000, rate: 1, mediaType: "", artId: "", artFile: "", artW: 480, artH: 360, commands: [0, 1, 2, 24])
let zenNoArtNoAlbum = MediaClient(bundle: "app.zen-browser.zen", name: "Zen", pid: 83470, playing: true, title: "Clip", artist: "Host", album: "", duration: 600, elapsed: 10, timestamp: 1000, rate: 1, mediaType: "", artId: "", artFile: "", artW: 0, artH: 0, commands: [0, 1, 2])
check(!YouTubeMusic.accept(zenYT169), "Zen 600x338 rejected")
check(!YouTubeMusic.accept(zenYT169WithAlbum), "Zen 1280x720 rejected even with album")
check(!YouTubeMusic.accept(zenYT43), "Zen 480x360 rejected")
check(!YouTubeMusic.accept(zenNoArtNoAlbum), "Zen no-art no-album rejected")
let ytmNoArt = MediaClient(bundle: "app.zen-browser.zen", name: "Zen", pid: 83470, playing: true, title: "Clip", artist: "Host", album: "", duration: 600, elapsed: 10, timestamp: 1000, rate: 1, mediaType: "", artId: "", artFile: "", artW: 0, artH: 0, commands: [0, 1, 2, 4, 5, 24])
let ytm169 = MediaClient(bundle: "app.zen-browser.zen", name: "Zen", pid: 83470, playing: true, title: "Clip", artist: "Host", album: "", duration: 600, elapsed: 10, timestamp: 1000, rate: 1, mediaType: "", artId: "", artFile: "", artW: 400, artH: 225, commands: [0, 1, 2, 4, 5, 24])
check(YouTubeMusic.accept(ytmNoArt), "YouTube Music without art or album accepted by its skip buttons")
check(YouTubeMusic.accept(ytm169), "YouTube Music clip with 16:9 art accepted by its skip buttons")

// Cover from the YouTube Music search: only with the same name and artist
let found = """
{"a":[{"musicCardShelfRenderer":{"title":{"runs":[{"text":"Take On Me"}]},"subtitle":{"runs":[{"text":"Video • "},{"text":"a-ha"}]},"thumbnail":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[{"url":"https://i.ytimg.com/vi/x/hq.jpg"}]}}}}},
{"musicResponsiveListItemRenderer":{"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Take on Me"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Song • a-ha"}]}}}],"thumbnail":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[{"url":"https://yt3.googleusercontent.com/abc=w120-h120-l90-rj"}]}}}}}]}
""".data(using: .utf8)!
check(YouTubeMusic.artInSearch(found, title: "Take On Me", artist: "a-ha") == "https://yt3.googleusercontent.com/abc=w544-h544-l90-rj", "album cover beats clip thumbnail")
check(YouTubeMusic.artInSearch(found, title: "Take On Me", artist: "Weezer") == nil, "another artist is not used")

// A dedicated app is accepted even without an album and with a 16:9 cover
let pwaVideo = MediaClient(bundle: "com.google.Chrome.app.cinhimbnkkaeohfgghhklpknlkffjgod", name: "YouTube Music", pid: 2, playing: true, title: "Live", artist: "Band", album: "", duration: 200, elapsed: 0, timestamp: 0, rate: 1, mediaType: "", artId: "", artFile: "", artW: 1280, artH: 720, commands: [2, 4, 5, 24])
check(YouTubeMusic.accept(pwaVideo), "PWA accepts non-album video")

// 4. Displayed name: "YouTube Music" only for a dedicated app; a tab shows the browser's name
check(YouTubeMusic.displayName(for: clients[0]) == "Zen", "browser tab displays Zen, not YouTube Music")
check(YouTubeMusic.displayName(for: clients[1]) == "Chrome", "Chrome tab displays Chrome")
check(YouTubeMusic.displayName(for: pwaVideo) == "YouTube Music", "PWA displays YouTube Music")

// 5. Priority: whoever is playing wins
let pausedPwa = MediaClient(bundle: "com.google.Chrome.app.cinhimbnkkaeohfgghhklpknlkffjgod", name: "YT Music", pid: 2, playing: false, title: "A", artist: "B", album: "C", duration: 200, elapsed: 0, timestamp: 0, rate: 0, mediaType: "", artId: "", artFile: "", artW: 512, artH: 512, commands: [2])
check(YouTubeMusic.pick([pausedPwa, clients[0]])?.bundle == "app.zen-browser.zen", "playing browser beats paused PWA")

func pausedIn(_ b: String, _ at: Double) -> MediaClient { MediaClient(bundle: b, name: "", pid: 3, playing: false, title: "A", artist: "B", album: "", duration: 200, elapsed: 0, timestamp: at, rate: 0, mediaType: "", artId: "", artFile: "", artW: 0, artH: 0, commands: [0, 1, 4, 5, 17, 18, 24]) }
check(YouTubeMusic.pick([pausedIn("com.apple.Safari", 20), pausedIn("app.zen-browser.zen", 10)])?.bundle == "com.apple.Safari", "both paused: last used wins")

// 6. Info, cleaning up "- Topic", position interpolation and honest capabilities
let info = YouTubeMusic.info(from: clients[0], now: 1005.5, art: "file:///tmp/a")
check(info["title"] as? String == "Nude", "title")
check(info["artist"] as? String == "Radiohead", "clean - Topic")
check(info["app"] as? String == "Zen", "app label is Zen")
check(info["source"] as? String == "youtube", "source id is youtube")
check(info["duration"] as? Int == 255000, "duration")
check(info["position"] as? Int == 45500, "interpolated position")
check(info["canSeek"] as? Bool == true && info["canNext"] as? Bool == true && info["canPrev"] as? Bool == true, "commands enabled")
check(info["volume"] == nil && info["shuffle"] == nil && info["repeat"] == nil && info["liked"] == nil, "unsupported controls omitted")

let limited = MediaClient(bundle: "app.zen-browser.zen", name: "Zen", pid: 1, playing: false, title: "T", artist: "A", album: "B", duration: 180, elapsed: 10, timestamp: 1000, rate: 0, mediaType: "", artId: "", artFile: "", artW: 512, artH: 512, commands: [0, 1, 2])
let limInfo = YouTubeMusic.info(from: limited, now: 1010, art: "")
check(limInfo["canSeek"] as? Bool == false && limInfo["canNext"] as? Bool == false && limInfo["canPrev"] as? Bool == false, "missing commands disabled")
check(limInfo["position"] as? Int == 10000, "paused position stays still")

// 7. MediaBridge: a broken dylib doesn't bring the process down and goes into growing waits (no SIGPIPE)
let badBridge = MediaBridge(artDir: "/tmp", dylib: "/tmp/discko-nonexistent-dylib-test")
func askSync(_ b: MediaBridge, _ line: String) -> Data? {
    var done = false, res: Data?
    b.ask(line) { res = $0; done = true }
    let deadline = Date().addingTimeInterval(3)
    while !done, Date() < deadline { RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.01)) }
    check(done, "bridge callback fired")
    return res
}
check(askSync(badBridge, "read") == nil, "bad dylib returns nil without crashing")
let t0 = Date()
check(askSync(badBridge, "read") == nil && Date().timeIntervalSince(t0) < 0.2, "second call skipped immediately during backoff")
badBridge.stop()

print("OK: YouTubeMusic tests passed")
