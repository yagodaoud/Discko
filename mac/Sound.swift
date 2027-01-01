import AVFoundation

/// Synthesized vinyl crackle. The audio engine only exists while it is on.
final class Crackle {
    private var engine: AVAudioEngine?, stopping: DispatchWorkItem?

    var on = false {
        didSet {
            guard on != oldValue else { return }
            stopping?.cancel()
            if on { start() } else {
                fade(0)
                let w = DispatchWorkItem { [weak self] in self?.engine?.stop(); self?.engine = nil }
                stopping = w; DispatchQueue.main.asyncAfter(deadline: .now() + 1.2, execute: w)
            }
        }
    }

    /// Volume chosen in Settings.
    var gain: Float = 0.16 { didSet { if gain != oldValue, on { turn += 1; engine?.mainMixerNode.outputVolume = gain } } }
    private var turn = 0

    private func start() {
        if engine == nil {
            let e = AVAudioEngine(), node = AVAudioPlayerNode(), rate = 32000.0
            guard let f = AVAudioFormat(standardFormatWithSampleRate: rate, channels: 1), let b = Crackle.noise(f, Int(rate) * 11) else { return }
            e.attach(node); e.connect(node, to: e.mainMixerNode, format: f); e.mainMixerNode.outputVolume = 0
            do { try e.start() } catch { return }
            node.scheduleBuffer(b, at: nil, options: .loops); node.play(); engine = e
        }
        fade(gain)
    }

    private func fade(_ to: Float) {
        guard let m = engine?.mainMixerNode else { return }
        let from = m.outputVolume; turn += 1; let mine = turn
        for i in 1...20 { DispatchQueue.main.asyncAfter(deadline: .now() + Double(i) * 0.05) { [weak self] in if self?.turn == mine { m.outputVolume = from + (to - from) * Float(i) / 20 } } }
    }

    private static func noise(_ f: AVAudioFormat, _ n: Int) -> AVAudioPCMBuffer? {
        guard let b = AVAudioPCMBuffer(pcmFormat: f, frameCapacity: AVAudioFrameCount(n)), let d = b.floatChannelData?[0] else { return nil }
        b.frameLength = AVAudioFrameCount(n)
        var low: Float = 0
        for i in 0..<n { low = low * 0.97 + Float.random(in: -1...1) * 0.03; d[i] = low * 0.12 }
        for _ in 0..<170 {
            let i = Int.random(in: 0..<(n - 500)), v = pow(Float.random(in: 0...1), 4) * 0.8 + 0.04, len = Float.random(in: 10...75)
            for j in 0..<Int(len * 4) { d[i + j] += Float.random(in: -1...1) * v * exp(-Float(j) / len) }
        }
        return b
    }
}
