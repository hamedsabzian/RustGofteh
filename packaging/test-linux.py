"""Headless CI only. Inject synthetic speech via a private PulseAudio sink."""
from pathlib import Path
import os
import runpy
import subprocess
import tempfile

assert os.environ["PULSE_SOURCE"] == "dictation.monitor"
with tempfile.TemporaryDirectory() as config:
    os.environ["XDG_CONFIG_HOME"] = config
    module = runpy.run_path("/usr/bin/rustgofteh", run_name="rustgofteh")
    GLib = module["GLib"]
    app = module["Desktop"]()

    def press():
        subprocess.run(["xdotool", "key", "ctrl+shift+space"], check=True)

    def start():
        assert app.window.get_visible() and app.voice.get_active_id() == "fa"
        assert app.prefs["sound"] == "no" and app.prefs["paste"] == "yes"
        assert app.prefs["updates"] == "yes"
        app.save(updates="no")
        app.auto_update()
        assert not app.update_job
        app.update_job = "update-check"
        app.updated("v99.0.0")
        assert "v99.0.0" in app.update_button.get_label()
        app.language()
        assert app.global_key and app.window.get_title() == "RustGofteh"
        app.voice.set_active_id("en")
        press()
        GLib.timeout_add(900, play)

    def play():
        assert app.mic and app.mic.poll() is None
        global speech
        speech = subprocess.Popen(["paplay", "--device=dictation", "/tmp/test.wav"])
        GLib.timeout_add(250, wait_for_playback)

    def wait_for_playback():
        if speech.poll() is None:
            return True
        assert speech.returncode == 0
        GLib.timeout_add(400, stop)

    def stop():
        press()
        GLib.timeout_add(300, verify)

    def verify():
        if app.mic:
            return True
        text = app.result.get_text()
        print("Transcript", text, flush=True)
        assert "morning" in text.lower()
        assert module["CLIP"].wait_for_text() == text
        assert app.history == [text]
        app.clear()
        assert not app.history and not app.result.get_text()
        print("desktop ready", flush=True)
        app.quit()

    GLib.timeout_add(500, start)
    app.run(["rustgofteh"])
