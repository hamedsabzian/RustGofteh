import SwiftUI
import AppKit

struct Panel: View {
    @ObservedObject var app: Dictation
    func t(_ fa: String, _ en: String) -> String { app.t(fa,en) }

    var body: some View {
        VStack(spacing: 16) {
            HStack {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 50, height: 50)
                Text(t("راست‌گفته", "RustGofteh")).font(.title.bold())
                Spacer()
                Button(t("English", "فارسی")) { app.english.toggle() }
            }
            TabView(selection: $app.tab) {
                VStack(spacing: 16) {
                    Picker(t("زبان گفتار", "Spoken language"), selection: $app.voice) {
                        ForEach(app.languages, id: \.self) { code in
                            Text(code == "fa" ? "فارسی" : "English").tag(code)
                        }
                    }.pickerStyle(.segmented).disabled(app.recording || app.busy)
                    Button { app.toggle() } label: {
                        Label(app.recording ? t("توقف و تبدیل به متن", "Stop and transcribe") : t("شروع دیکته", "Start dictation"),
                              systemImage: app.recording ? "stop.circle.fill" : "mic.fill").frame(maxWidth: .infinity)
                    }.buttonStyle(.borderedProminent).controlSize(.large).disabled(app.busy)
                    if app.recording {
                        Button(t("لغو", "Cancel")) { app.stop(cancel: true) }.keyboardShortcut(.cancelAction)
                    } else {
                        Text(app.available
                             ? "⌃ ⇧ " + ["Space", "F8", "F9"][app.key] + t(" برای شروع و توقف", " to start and stop")
                             : t("میان‌بر در دسترس نیست. از تنظیمات تغییرش دهید.", "Shortcut unavailable. Choose another under Settings."))
                            .foregroundStyle(.secondary)
                    }
                    ScrollView {
                        Text(app.history.first ?? "").font(.title3).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    if let text = app.history.first { Button(t("کپی متن", "Copy text")) { app.copy(text) } }
                }.padding(20).tabItem { Text(t("دیکته", "Dictate")) }.tag(0)
                VStack {
                    Text(t("تا ۵۰ متن، فقط تا زمان خروج", "Up to 50 entries, cleared on quit")).foregroundStyle(.secondary)
                    List(app.history.indices, id: \.self) { index in
                        HStack {
                            Text(app.history[index]).textSelection(.enabled)
                            Spacer()
                            Button(t("کپی", "Copy")) { app.copy(app.history[index]) }
                        }
                    }
                    Button(t("پاک کردن تاریخچه", "Clear history")) { app.history = [] }
                }.padding().tabItem { Text(t("تاریخچه", "History")) }.tag(1)
                VStack(alignment: .leading, spacing: 14) {
                    Picker(t("میان‌بر دیکته", "Shortcut"), selection: $app.key) {
                        Text("Control + Shift + Space").tag(0)
                        Text("Control + Shift + F8").tag(1)
                        Text("Control + Shift + F9").tag(2)
                    }
                    Toggle(t("بررسی روزانهٔ نسخهٔ جدید در گیت‌هاب", "Check GitHub daily for updates"), isOn: $app.automatic)
                    Toggle(t("بوق شروع و پایان", "Play sounds"), isOn: $app.sound)
                    Toggle(t("کپی خودکار و جای‌گذاری در پنجرهٔ مقصد", "Auto-copy and paste in the active app"), isOn: $app.paste)
                    Text(t("برای جای‌گذاری خودکار به دسترسی Accessibility نیاز دارید.", "Automatic paste needs Accessibility permission."))
                        .foregroundStyle(.secondary)
                    Button(t("تنظیمات دسترسی مک", "Open Accessibility settings")) {
                        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")!)
                    }
                }.padding(20).disabled(app.recording || app.busy).tabItem { Text(t("تنظیمات", "Settings")) }.tag(2)
                VStack(spacing: 20) {
                    Text(app.model.isEmpty ? "Shenava Rizeh 1.6" : URL(fileURLWithPath: app.model).lastPathComponent).font(.headline)
                    Button(t("انتخاب فایل مدل", "Choose model file")) { app.browse() }
                    Button(t("بازگشت به مدل داخلی", "Restore bundled model")) { app.choose("") }
                    Text("Shenava Rizeh 1.6 · Reza2kn\ntinyasr · dkaraush  /  Silero VAD").foregroundStyle(.secondary)
                }.padding().disabled(app.recording || app.busy).tabItem { Text(t("مدل گفتار", "Speech model")) }.tag(3)
            }
            Text(app.status).frame(minHeight: 22)
            HStack {
                Text("RustGofteh " + app.version).foregroundStyle(.secondary)
                Spacer()
                Button(app.updateTitle) { app.update() }.disabled(app.updating || app.recording)
            }
        }.padding(22).frame(minWidth: 550, minHeight: 530)
        .environment(\.layoutDirection, app.english ? .leftToRight : .rightToLeft)
    }
}

final class Delegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

@main
struct Desktop: App {
    @NSApplicationDelegateAdaptor(Delegate.self) private var delegate
    @StateObject private var app = Dictation()
    var body: some Scene {
        Window("RustGofteh", id: "main") {
            Panel(app: app).onAppear {
                if CommandLine.arguments.contains("--smoke") {
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.7) {
                        precondition(!app.sound && app.paste && app.voice == "fa")
                        precondition(app.automatic && !app.version.isEmpty)
                        app.offer = "v99.0.0"
                        precondition(app.updateTitle.contains("v99.0.0"))
                        print("desktop ready")
                        exit(0)
                    }
                }
            }
        }
    }
}
