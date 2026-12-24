import Foundation

/// Tudo que o PC pode mudar. As chaves são as do protocolo.
struct Settings: Codable, Equatable {
    var lens = ""
    var width = 1920, height = 1080, fps = 30
    var codec = "hevc"
    var bitrate = 25.0 // Mbps
    var profile = "sdr"
    var ae = "auto", iso = 200.0, shutterNs = 16_666_667.0, ev = 0.0
    var wb = "auto", kelvin = 5200.0, tint = 0.0
    var af = "continuous", focus = 1.0
    var zoom = 1.0, torch = false, ois = true, eis = false
    var aeLock = false, awbLock = false, afLock = false

    var transfer: Wire.Transfer { profile == "hlg" ? .hlg : profile == "log" ? .appleLog : .sdr }

    func needsRestart(_ o: Settings) -> Bool {
        lens != o.lens || width != o.width || height != o.height || fps != o.fps || codec != o.codec || profile != o.profile || eis != o.eis
    }

    var dictionary: [String: Any] {
        (try? JSONSerialization.jsonObject(with: JSONEncoder().encode(self))) as? [String: Any] ?? [:]
    }

    /// Atualização parcial: chaves desconhecidas ou com tipo errado são ignoradas.
    func merging(_ change: [String: Any]) -> Settings {
        var now = self
        for (k, v) in change {
            var d = now.dictionary
            guard d[k] != nil else { continue }
            d[k] = v
            if let data = try? JSONSerialization.data(withJSONObject: d), let next = try? JSONDecoder().decode(Settings.self, from: data) { now = next }
        }
        return now
    }

    static func load() -> Settings {
        UserDefaults.standard.data(forKey: "settings").flatMap { try? JSONDecoder().decode(Settings.self, from: $0) } ?? Settings()
    }
    func save() { UserDefaults.standard.set(try? JSONEncoder().encode(self), forKey: "settings") }
}
