import SwiftUI
import AppKit
import AVFoundation
import Carbon.HIToolbox

private let engine = Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/rustgofteh-engine")
private let shortcuts = [kVK_Space, kVK_F8, kVK_F9]
private var press: (() -> Void)?
private let defaults = UserDefaults.standard

// One conversion queue per recording. Close stdin only after the last buffer.
final class Capture {
    private let audio = AVAudioEngine()
    private let process = Process()
    private let input = Pipe()
    private let output = Pipe()
    private let queue = DispatchQueue(label: "RustGofteh.audio")
    private var failed = false

    func start(_ arguments: [String]) throws {
        let node = audio.inputNode
        let src = node.outputFormat(forBus: 0)
        guard src.sampleRate > 0, src.channelCount > 0,
              let dst = AVAudioFormat(standardFormatWithSampleRate: 16000, channels: 1),
              let converter = AVAudioConverter(from: src, to: dst) else { throw CocoaError(.fileReadUnknown) }
        process.executableURL = engine
        process.arguments = arguments
        process.standardInput = input
        process.standardOutput = output
        try process.run()
        node.installTap(onBus: 0, bufferSize: 2048, format: src) { [weak self] buffer, _ in
            guard let self = self else { return }
            // Own the samples beyond the lifetime of the input callback.
            guard let owned = AVAudioPCMBuffer(pcmFormat: src, frameCapacity: buffer.frameLength) else { return }
            owned.frameLength = buffer.frameLength
            let source = UnsafeMutableAudioBufferListPointer(buffer.mutableAudioBufferList)
            let copy = UnsafeMutableAudioBufferListPointer(owned.mutableAudioBufferList)
            for i in 0..<source.count {
                memcpy(copy[i].mData!, source[i].mData!, Int(source[i].mDataByteSize))
            }
            self.queue.async {
                let cap = AVAudioFrameCount(ceil(Double(owned.frameLength) * 16000 / src.sampleRate)) + 128
                guard let out = AVAudioPCMBuffer(pcmFormat: dst, frameCapacity: cap) else { return }
                var supplied = false
                var error: NSError?
                let state = converter.convert(to: out, error: &error) { _, flag in
                    if supplied { flag.pointee = .noDataNow; return nil }
                    flag.pointee = .haveData
                    supplied = true
                    return owned
                }
                if state == .error { self.failed = true; return }
                if let data = out.floatChannelData, out.frameLength > 0 {
                    do {
                        try self.input.fileHandleForWriting.write(contentsOf:
                            Data(bytes: data[0], count: Int(out.frameLength) * MemoryLayout<Float>.size))
                    } catch { self.failed = true }
                }
            }
        }
        do { try audio.start() }
        catch {
            node.removeTap(onBus: 0)
            input.fileHandleForWriting.closeFile()
            throw error
        }
    }

    func stop(completion: @escaping (String?) -> Void) {
        audio.stop()
        audio.inputNode.removeTap(onBus: 0)
        queue.async {
            self.input.fileHandleForWriting.closeFile()
            let data = self.output.fileHandleForReading.readDataToEndOfFile()
            self.process.waitUntilExit()
            let valid = !self.failed && self.process.terminationStatus == 0
            let text = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            DispatchQueue.main.async { completion(valid ? text : nil) }
        }
    }
}

final class Dictation: ObservableObject {
    @Published var english = defaults.bool(forKey: "english") { didSet { defaults.set(english, forKey: "english") } }
    @Published var voice = defaults.string(forKey: "voice") ?? "fa" { didSet { defaults.set(voice, forKey: "voice") } }
    @Published var paste = defaults.object(forKey: "paste") as? Bool ?? true { didSet { defaults.set(paste, forKey: "paste") } }
    @Published var sound = defaults.bool(forKey: "sound") { didSet { defaults.set(sound, forKey: "sound") } }
    @Published var key = defaults.integer(forKey: "key") { didSet { bind() } }
    @Published var automatic = defaults.object(forKey: "updates") as? Bool ?? true {
        didSet { defaults.set(automatic, forKey: "updates") }
    }
    @Published var offer = ""
    @Published var updating = false
    let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
    @Published var model = ""
    @Published var languages = ["fa", "en"]
    @Published var history: [String] = []
    @Published var status = ""
    @Published var recording = false
    @Published var busy = false
    @Published var tab = 0
    @Published var available = false
    private var target: pid_t?
    private var hotkey: EventHotKeyRef?
    private var capture: Capture?

    func t(_ fa: String, _ en: String) -> String { english ? en : fa }
    func arguments(_ mode: String, _ file: String) -> [String] { file.isEmpty ? [mode] : [mode, file] }

    init() {
        if !shortcuts.indices.contains(key) { key = 0 }
        press = { [weak self] in self?.toggle() }
        var evt = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(GetApplicationEventTarget(), { _, _, _ in
            DispatchQueue.main.async { press?() }
            return noErr
        }, 1, &evt, nil, nil)
        bind()
        DispatchQueue.main.asyncAfter(deadline: .now() + 8) { [weak self] in self?.update(auto: true) }
        Timer.scheduledTimer(withTimeInterval: 3600, repeats: true) { [weak self] _ in
            self?.update(auto: true)
        }
        if let file = defaults.string(forKey: "model"), !file.isEmpty { choose(file, startup: true) }
    }

    var updateTitle: String {
        if updating {
            return offer.isEmpty ? t("در حال بررسی…", "Checking…") : t("در حال دریافت و بررسی…", "Downloading and verifying…")
        }
        if offer.isEmpty { return t("بررسی به‌روزرسانی", "Check for updates") }
        return t("دریافت نسخهٔ جدید", "Download update") + " " + offer
    }

    func update(auto: Bool = false) {
        guard !updating, !auto || (automatic && offer.isEmpty) else { return }
        updating = true
        let download = !offer.isEmpty
        let args = download ? ["update-download", offer] : [auto ? "update-auto" : "update-check"]
        DispatchQueue.global(qos: .utility).async {
            let p = Process(), out = Pipe()
            p.executableURL = engine
            p.arguments = args
            p.standardOutput = out
            var result: String?
            do {
                try p.run()
                let data = out.fileHandleForReading.readDataToEndOfFile()
                p.waitUntilExit()
                if p.terminationStatus == 0 {
                    result = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .newlines)
                }
            } catch {}
            let value = result
            DispatchQueue.main.async {
                self.updating = false
                if auto && !self.automatic { return }
                guard let value = value else {
                    if !auto {
                        self.offer = ""
                        self.status = self.t("بررسی یا دریافت به‌روزرسانی ممکن نشد. دوباره تلاش کنید.",
                                             "Could not check or verify the update. Please retry.")
                    }
                    return
                }
                if download {
                    let url = URL(fileURLWithPath: value)
                    if NSWorkspace.shared.open(url) {
                        self.status = self.t("راست‌گفته را ببندید و نسخهٔ جدید را به Applications بکشید.",
                                             "Quit RustGofteh and drag the new version into Applications.")
                    } else {
                        NSWorkspace.shared.activateFileViewerSelecting([url])
                        self.status = self.t("فایل نصب را باز کنید.", "Open the disk image.")
                    }
                } else if !value.isEmpty {
                    self.offer = value
                    self.status = self.t("نسخهٔ جدید آمادهٔ دریافت است.", "A new version is available.")
                    if !NSApp.isActive { NSApp.requestUserAttention(.informationalRequest) }
                } else if !auto {
                    self.status = self.t("راست‌گفته به‌روز است.", "RustGofteh is up to date.")
                }
            }
        }
    }

    func bind() {
        if let old = hotkey { UnregisterEventHotKey(old); hotkey = nil }
        defaults.set(key, forKey: "key")
        let id = EventHotKeyID(signature: 0x52474654, id: 1)
        available = RegisterEventHotKey(UInt32(shortcuts[key]), UInt32(controlKey | shiftKey),
                                        id, GetApplicationEventTarget(), 0, &hotkey) == noErr
    }

    func browse() {
        busy = true
        let picker = NSOpenPanel()
        picker.allowsMultipleSelection = false
        picker.canChooseDirectories = false
        picker.message = t("مدل سازگار با tinyasr با پسوند .tzf یا .tzf.gz", "Choose a .tzf or .tzf.gz tinyasr model")
        if picker.runModal() == .OK, let file = picker.url { choose(file.path) }
        else { busy = false }
    }

    func choose(_ file: String, startup: Bool = false) {
        busy = true
        let args = arguments("check", file)
        DispatchQueue.global().async {
            let p = Process(), out = Pipe()
            p.executableURL = engine
            p.arguments = args
            p.standardOutput = out
            var supported: [String] = []
            do {
                try p.run()
                let data = out.fileHandleForReading.readDataToEndOfFile()
                p.waitUntilExit()
                if p.terminationStatus == 0 {
                    supported = String(decoding: data, as: UTF8.self).split(whereSeparator: { $0.isWhitespace }).map(String.init)
                }
            } catch {}
            let voices = supported
            DispatchQueue.main.async {
                self.busy = false
                if voices.isEmpty {
                    self.status = self.t("مدل خوانده نشد.", "Could not open the model.")
                    if startup { defaults.removeObject(forKey: "model") }
                    return
                }
                self.status = ""
                self.languages = voices
                if !voices.contains(self.voice) { self.voice = voices[0] }
                self.model = file
                defaults.set(file, forKey: "model")
            }
        }
    }

    func toggle() {
        if busy { return }
        if recording { stop(); return }
        busy = true
        tab = 0
        target = NSApp.isActive ? nil : NSWorkspace.shared.frontmostApplication?.processIdentifier
        AVCaptureDevice.requestAccess(for: .audio) { allowed in
            DispatchQueue.main.async {
                self.busy = false
                let mic = Capture()
                do {
                    guard allowed else { throw CocoaError(.fileReadNoPermission) }
                    try mic.start(self.arguments(self.voice, self.model))
                    self.capture = mic
                    self.recording = true
                    NSApp.dockTile.badgeLabel = "● REC"
                    self.status = self.t("در حال شنیدن…", "Listening…")
                    if self.sound { NSSound.beep() }
                } catch {
                    self.status = self.t("دسترسی میکروفون را در تنظیمات مک بررسی کنید.", "Check microphone access in System Settings.")
                }
            }
        }
    }

    func stop(cancel: Bool = false) {
        guard let mic = capture else { return }
        capture = nil
        busy = true
        recording = false
        NSApp.dockTile.badgeLabel = nil
        status = t("در حال تبدیل…", "Transcribing…")
        if sound { NSSound.beep() }
        mic.stop { result in
            self.busy = false
            if cancel { self.status = ""; return }
            guard let text = result else {
                self.status = self.t("میکروفون و مدل را بررسی کنید.", "Check microphone and model.")
                return
            }
            if text.isEmpty { self.status = self.t("گفتاری تشخیص داده نشد.", "No speech detected."); return }
            self.history = [text] + self.history.prefix(49)
            self.status = ""
            if self.paste { self.copy(text, to: self.target) }
        }
    }

    func copy(_ text: String, to pid: pid_t? = nil) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        status = t("متن کپی شد.", "Copied.")
        guard let pid = pid, !NSApp.isActive, NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { return }
        guard AXIsProcessTrusted() else {
            status = t("متن کپی شد. برای جای‌گذاری، دسترسی Accessibility را فعال کنید.", "Copied. Enable Accessibility for automatic paste.")
            return
        }
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(kVK_ANSI_V), keyDown: down)
            event?.flags = .maskCommand
            event?.postToPid(pid)
        }
    }
}
