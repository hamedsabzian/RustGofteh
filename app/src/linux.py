#!/usr/bin/python3
"""Native GTK desktop. Audio travels through a pipe, never a temporary file."""
import configparser
import os
from pathlib import Path
import time
import signal
import subprocess as sp
import sys
import threading

import gi
gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk

ENGINE = "/usr/lib/rustgofteh/rustgofteh-engine"
CONFIG = Path(GLib.get_user_config_dir()) / "rustgofteh/settings.ini"
X11 = os.getenv("XDG_SESSION_TYPE") != "wayland" and not os.getenv("WAYLAND_DISPLAY")
KEYS = ["space", "F8", "F9"]
CLIP = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)


def active_window():
    if X11:
        proc = sp.run(["/usr/bin/xdotool", "getactivewindow"], capture_output=True)
        if not proc.returncode:
            return proc.stdout.strip()
    return None


class Desktop(Gtk.Application):
    def __init__(self):
        super().__init__(application_id="io.github.hamedsabzian.RustGofteh")
        self.ini = configparser.ConfigParser(interpolation=None)
        self.ini["app"] = dict(ui="fa", voice="fa", sound="no", paste="yes", key="space", model="", updates="yes")
        try:
            self.ini.read(CONFIG, encoding="utf8")
        except configparser.Error:
            pass
        self.prefs = self.ini["app"]
        self.update_job = None
        self.offer = ""
        self.history = []
        self.x = self.window = self.mic = self.worker = None
        self.busy = self.cancelled = False
        self.last_press = 0
        if self.prefs["key"] not in KEYS:
            self.prefs["key"] = KEYS[0]

    def t(self, fa, en):
        return en if self.prefs["ui"] == "en" else fa

    def save(self, **values):
        self.prefs.update(values)
        try:
            CONFIG.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            tmp = CONFIG.with_suffix(".tmp")
            with tmp.open("w", encoding="utf8") as f:
                self.ini.write(f)
            tmp.replace(CONFIG)
        except OSError:
            self.status.set_text(self.t("تنظیمات ذخیره نشد.", "Cannot save settings."))

    def do_activate(self):
        if not self.window:
            self.window = Gtk.ApplicationWindow(application=self, default_width=570, default_height=490)
            self.window.set_icon_name("rustgofteh")
            self.window.connect("key-press-event", self.key_press)
            self.window.connect("delete-event", self.close)
            self.build()
            self.set_model(self.prefs["model"], startup=True)
            GLib.timeout_add_seconds(8, self.auto_update)
            GLib.timeout_add_seconds(3600, lambda: self.auto_update() or True)
        self.window.present()

    def auto_update(self):
        if self.prefs["updates"] == "yes" and not self.offer and not self.update_job:
            self.update(True)
        return False

    def refresh_update(self):
        t = self.t
        if self.update_job:
            caption = (t("در حال دریافت و بررسی…", "Downloading and verifying…") if self.offer
                       else t("در حال بررسی…", "Checking…"))
        elif self.offer:
            caption = t("دریافت نسخهٔ جدید", "Download update") + " " + self.offer
        else:
            caption = t("بررسی به‌روزرسانی", "Check for updates")
        self.update_button.set_label(caption)
        self.update_button.set_sensitive(not self.update_job)

    def update(self, auto=False):
        if self.update_job:
            return
        args = ["update-download", self.offer] if self.offer else ["update-auto" if auto else "update-check"]
        self.update_job = args[0]
        self.refresh_update()

        def work():
            try:
                result = sp.check_output([ENGINE, *args], timeout=950, encoding="utf8").rstrip("\n")
            except (OSError, sp.SubprocessError, UnicodeError):
                result = None
            GLib.idle_add(self.updated, result)

        threading.Thread(target=work, daemon=True).start()

    def updated(self, result):
        t = self.t
        job, self.update_job = self.update_job, None
        if job == "update-auto" and (not result or self.prefs["updates"] != "yes"):
            self.refresh_update()
            return
        if result is None:
            self.offer = ""
            self.status.set_text(t("بررسی یا دریافت به‌روزرسانی ممکن نشد. دوباره تلاش کنید.",
                                   "Could not check or verify the update. Please retry."))
        elif job == "update-download":
            try:
                Gtk.show_uri_on_window(self.window, Path(result).as_uri(), Gdk.CURRENT_TIME)
                self.status.set_text(t("در نصب‌کننده روی به‌روزرسانی بزنید و برنامه را دوباره باز کنید.",
                                       "Finish the update in your package installer, then reopen RustGofteh."))
            except (GLib.Error, ValueError):
                self.status.set_text(t("فایل نصب را باز کنید", "Open the package") + "  " + result)
        elif result:
            self.offer = result
            self.status.set_text(t("نسخهٔ جدید آمادهٔ دریافت است.", "A new version is available."))
            self.window.set_urgency_hint(not self.window.is_active())
        else:
            self.status.set_text(t("راست‌گفته به‌روز است.", "RustGofteh is up to date."))
        self.refresh_update()
        return False

    def close(self, *_):
        if self.mic:
            self.stop(True)
        if self.worker and self.worker.poll() is None:
            self.worker.terminate()
        self.quit()
        return True

    def build(self):
        t, p = self.t, self.prefs
        Gtk.Widget.set_default_direction(Gtk.TextDirection.LTR if p["ui"] == "en" else Gtk.TextDirection.RTL)
        if self.window.get_child():
            self.window.get_child().destroy()
        self.window.set_title(t("راست‌گفته", "RustGofteh"))
        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14, margin=22)
        self.window.add(root)

        def button(title, action):
            b = Gtk.Button(label=title)
            b.connect("clicked", lambda *_: action())
            return b

        def page(title):
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14, margin=18)
            self.tabs.append_page(box, Gtk.Label(label=title))
            return box

        header = Gtk.Box(spacing=12)
        header.add(Gtk.Image.new_from_icon_name("rustgofteh", Gtk.IconSize.DIALOG))
        title = Gtk.Label()
        title.set_markup("<big><b>" + self.window.get_title() + "</b></big>")
        header.add(title)
        self.lang = button(t("English", "فارسی"), self.language)
        header.pack_end(self.lang, False, False, 0)
        root.add(header)
        self.tabs = Gtk.Notebook()
        root.pack_start(self.tabs, True, True, 0)
        main = page(t("دیکته", "Dictate"))
        self.voice = Gtk.ComboBoxText()
        self.voice.connect("changed", self.select_voice)
        main.add(self.voice)
        self.record = button("", self.toggle)
        self.record.set_size_request(-1, 52)
        self.record.get_style_context().add_class("suggested-action")
        main.add(self.record)
        self.hint = Gtk.Label(wrap=True)
        main.add(self.hint)
        self.result = Gtk.Label(wrap=True, selectable=True, max_width_chars=45)
        self.result.set_line_wrap_mode(2)
        scroll = Gtk.ScrolledWindow(min_content_height=80)
        scroll.add(self.result)
        main.pack_start(scroll, True, True, 0)
        main.add(button(t("کپی متن", "Copy text"), lambda: self.copy(self.result.get_text())))
        self.recent = page(t("تاریخچه", "History"))
        self.options = page(t("تنظیمات", "Settings"))
        for key, label in [("updates", t("بررسی روزانهٔ نسخهٔ جدید در گیت‌هاب", "Check GitHub daily for updates")),
                           ("sound", t("بوق شروع و پایان", "Play sounds")),
                           ("paste", t("کپی خودکار و جای‌گذاری در X11", "Auto-copy and paste on X11"))]:
            check = Gtk.CheckButton(label=label, active=p[key] == "yes")
            check.connect("toggled", lambda b, k=key: self.save(**{k: "yes" if b.get_active() else "no"}))
            self.options.add(check)
        self.options.add(Gtk.Label(label=t("میان‌بر دیکته", "Dictation shortcut")))
        shortcut = Gtk.ComboBoxText()
        for key in KEYS:
            shortcut.append(key, "Ctrl + Shift + " + key.title())
        shortcut.set_active_id(p["key"])
        shortcut.connect("changed", lambda b: self.bind(b.get_active_id()))
        self.options.add(shortcut)
        self.models = page(t("مدل گفتار", "Speech model"))
        self.model_name = Gtk.Label(wrap=True, max_width_chars=38)
        self.models.add(self.model_name)
        self.models.add(button(t("انتخاب فایل مدل", "Choose model file"), self.choose))
        self.models.add(button(t("بازگشت به مدل داخلی", "Restore bundled model"), lambda: self.set_model("")))
        self.models.add(Gtk.Label(label="Shenava Rizeh 1.6 · Reza2kn\ntinyasr · dkaraush  /  Silero VAD", justify=Gtk.Justification.CENTER))
        self.status = Gtk.Label(wrap=True)
        root.add(self.status)
        footer = Gtk.Box(spacing=12)
        footer.add(Gtk.Label(label="RustGofteh  @VERSION@"))
        self.update_button = button("", self.update)
        footer.pack_end(self.update_button, False, False, 0)
        root.add(footer)
        self.refresh_update()
        self.refresh()
        self.bind(p["key"])
        self.idle_controls()
        self.window.show_all()

    def refresh(self):
        for w in self.recent.get_children():
            w.destroy()
        self.recent.add(Gtk.Label(label=self.t("تا ۵۰ متن، فقط تا زمان خروج", "Up to 50 entries, cleared on quit")))
        sc = Gtk.ScrolledWindow()
        items = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        for text in self.history:
            b = Gtk.Button()
            label = Gtk.Label(label=text, wrap=True, max_width_chars=42)
            label.set_line_wrap_mode(2)
            b.add(label)
            b.connect("clicked", lambda _, value=text: self.copy(value))
            b.set_tooltip_text(self.t("کپی", "Copy"))
            items.add(b)
        sc.add(items)
        self.recent.pack_start(sc, True, True, 0)
        clear = Gtk.Button(label=self.t("پاک کردن تاریخچه", "Clear history"))
        clear.connect("clicked", self.clear)
        self.recent.add(clear)
        self.recent.show_all()
        self.result.set_text(self.history[0] if self.history else "")

    def clear(self, *_):
        self.history.clear()
        self.refresh()

    def language(self):
        self.save(ui=self.t("en", "fa"))
        self.build()
        self.set_model(self.prefs["model"], startup=True)

    def select_voice(self, box):
        if box.get_active_id():
            self.save(voice=box.get_active_id())

    def choose(self):
        dialog = Gtk.FileChooserNative.new(self.t("مدل گفتار", "Speech model"), self.window,
                                           Gtk.FileChooserAction.OPEN, None, None)
        types = Gtk.FileFilter()
        types.set_name("tinyasr (.tzf, .tzf.gz)")
        for pattern in ("*.tzf", "*.tzf.gz"):
            types.add_pattern(pattern)
        dialog.add_filter(types)
        self.busy = True
        if dialog.run() == Gtk.ResponseType.ACCEPT:
            self.set_model(dialog.get_filename())
        self.busy = False
        dialog.destroy()

    def set_model(self, path, startup=False):
        voices = ["fa", "en"]
        if path:
            try:
                voices = sp.check_output([ENGINE, "check", path], text=True, timeout=20).split()
            except (sp.SubprocessError, OSError):
                self.status.set_text(self.t("مدل خوانده نشد.", "Could not load model."))
                if not startup:
                    return
                path = ""
        self.save(model=path)
        self.model_name.set_text(Path(path).name if path else "Shenava Rizeh 1.6")
        self.voice.remove_all()
        for v in voices:
            self.voice.append(v, "فارسی" if v == "fa" else "English")
        self.voice.set_active_id(self.prefs["voice"] if self.prefs["voice"] in voices else voices[0])

    def bind(self, key):
        self.save(key=key)
        hint = "Ctrl + Shift + " + key.title()
        self.hint.set_text(hint + self.t(" (داخل برنامه)", " (in this window)"))
        self.global_key = False
        if not X11:
            return
        from Xlib import X, XK, display
        try:
            if not self.x:
                self.x = display.Display()
                GLib.io_add_watch(self.x.fileno(), GLib.IO_IN, self.events)
            root = self.x.screen().root
            root.ungrab_key(X.AnyKey, X.AnyModifier)
            errors = []
            code = self.x.keysym_to_keycode(XK.string_to_keysym(key))
            if not code:
                return
            for lock in (0, X.LockMask, X.Mod2Mask, X.LockMask | X.Mod2Mask):
                root.grab_key(code, X.ControlMask | X.ShiftMask | lock, False,
                              X.GrabModeAsync, X.GrabModeAsync, onerror=lambda *args: errors.append(True) or True)
            self.x.sync()
            if errors:
                root.ungrab_key(X.AnyKey, X.AnyModifier)
                self.x.sync()
                return
            self.global_key = True
            self.hint.set_text(hint + self.t(" برای شروع و توقف", " to start and stop"))
        except Exception:
            # A window manager can reserve a shortcut. The window still works.
            self.global_key = False

    def events(self, *_):
        from Xlib import X
        while self.x.pending_events():
            event = self.x.next_event()
            if event.type == X.KeyPress and not event.state & X.Mod1Mask:
                now = time.monotonic()
                if now - self.last_press > 0.65:
                    self.toggle()
                self.last_press = now
        return True

    def key_press(self, _, event):
        if event.keyval == Gdk.KEY_Escape and self.mic:
            self.stop(True)
            return True
        mask = Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.SHIFT_MASK
        if not self.global_key and event.state & mask == mask and Gdk.keyval_name(event.keyval) == self.prefs["key"]:
            self.toggle()
            return True
        return False

    def idle_controls(self):
        self.window.set_title(self.t("راست‌گفته", "RustGofteh"))
        self.record.set_label(self.t("شروع دیکته", "Start dictation"))
        self.busy = False
        for w in (self.record, self.options, self.models, self.lang, self.voice):
            w.set_sensitive(True)

    def cue(self):
        if self.prefs["sound"] == "yes":
            Gdk.beep()

    def toggle(self):
        if self.busy:
            return
        if self.mic:
            self.stop()
            return
        self.target = active_window() if not self.window.is_active() else None
        path = self.prefs["model"]
        try:
            self.mic = sp.Popen(["/usr/bin/parec", "--raw", "--format=float32le", "--channels=1",
                                 "--rate=16000", "--latency-msec=40"], stdout=sp.PIPE)
            self.worker = sp.Popen([ENGINE, self.prefs["voice"]] + ([path] if path else []),
                                   stdin=self.mic.stdout, stdout=sp.PIPE)
            self.mic.stdout.close()
        except OSError:
            if self.mic:
                self.mic.terminate()
                self.mic = None
            self.status.set_text(self.t("ضبط آغاز نشد.", "Could not start recording."))
            return
        self.cancelled = False
        for w in (self.options, self.models, self.lang, self.voice):
            w.set_sensitive(False)
        self.tabs.set_current_page(0)
        self.window.set_title("● REC — RustGofteh")
        self.record.set_label(self.t("توقف و تبدیل به متن", "Stop and transcribe"))
        self.status.set_text(self.t("در حال شنیدن…", "Listening…"))
        self.cue()
        threading.Thread(target=self.wait, args=(self.mic, self.worker), daemon=True).start()

    def wait(self, mic, worker):
        data, _ = worker.communicate()
        if mic.poll() is None:
            mic.terminate()
        mic.wait()
        GLib.idle_add(self.finished, data.decode("utf8").strip(), worker.returncode)

    def stop(self, cancel=False):
        self.busy = True
        self.cancelled = cancel
        self.record.set_sensitive(False)
        self.status.set_text(self.t("در حال تبدیل…", "Transcribing…"))
        self.mic.send_signal(signal.SIGTERM)
        self.cue()

    def copy(self, text):
        if text:
            CLIP.set_text(text, -1)
            CLIP.store()
            self.status.set_text(self.t("متن کپی شد.", "Copied."))

    def finished(self, text, code):
        failed = not self.busy or code
        self.mic = self.worker = None
        self.idle_controls()
        if self.cancelled:
            self.status.set_text("")
        elif failed:
            self.status.set_text(self.t("میکروفون و فایل مدل را بررسی کنید.", "Check the microphone and model file."))
        elif not text:
            self.status.set_text(self.t("گفتاری تشخیص داده نشد.", "No speech detected."))
        else:
            self.history = [text] + self.history[:49]
            self.refresh()
            self.status.set_text("")
            if self.prefs["paste"] == "yes":
                self.copy(text)
                if self.target and active_window() == self.target and not self.window.is_active():
                    sp.Popen(["/usr/bin/xdotool", "key", "--clearmodifiers", "ctrl+v"])
        return False


if __name__ == "__main__":
    sys.exit(Desktop().run(sys.argv))
