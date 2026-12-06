"""Upgrade synthetic v16 drafts on the dedicated, unsigned-in emulator profile."""
import argparse
import re
import subprocess
import time
import xml.etree.ElementTree as ET
from pathlib import Path


def verify(adb, user):
    def device(*args):
        return subprocess.check_output([adb, "-s", "emulator-5554", *args], timeout=80)

    def shell(*args):
        return device("shell", *args).decode().strip()

    if (user == "0" or shell("am", "get-current-user") != user or
            not re.search(r"UserInfo\{" + re.escape(user) + ":ZaliteDraftTest:", shell("pm", "list", "users"))):
        raise RuntimeError("Requires the dedicated foreground draft test profile")

    for flavor in ("internal", "fork"):
        package = "org.ctdozlite.mobile." + flavor
        if "versionCode=16 " not in shell("dumpsys", "package", package):
            raise RuntimeError("Install the v16 baseline first")
        if "installed for user" not in shell("cmd", "package", "install-existing", "--user", user, package):
            raise RuntimeError("Failed to enable baseline")

        def open_editor():
            shell("am", "start", "-W", "--user", user, "-n", package + "/org.ctdozlite.mobile.MainActivity")
            tap(find("Cá nhân"))
            tap(find("Bản nháp của tôi"))

        def find(label=None, hint=None):
            deadline = time.monotonic() + 40
            while time.monotonic() < deadline:
                path = "/data/local/tmp/zalite-draft-test.xml"
                if "dumped" not in shell("uiautomator", "dump", path).lower():
                    continue
                for n in ET.fromstring(device("exec-out", "cat", path)).iter("node"):
                    a = n.attrib
                    if a.get("package") != package or a.get("enabled") != "true":
                        continue
                    if hint and a.get("class") == hint:
                        return a
                    if label and label in (a.get("text"), a.get("content-desc")):
                        return a
            raise RuntimeError("Missing control " + str(label or hint))

        def tap(node):
            x1, y1, x2, y2 = map(int, re.findall(r"\d+", node["bounds"]))
            shell("input", "tap", str((x1+x2)//2), str((y1+y2)//2))

        open_editor()
        editor = find(hint="android.widget.EditText")
        marker = "DraftMigration" + flavor
        if editor["text"] != marker:
            assert editor["text"] in ("", "Nhập nội dung bản nháp…")
            tap(editor)
            shell("input", "text", marker)
        find(marker)
        prefs = "shared_prefs/org.ctdozlite.mobile.MainActivity.xml"

        def read(path):
            return device("exec-out", "run-as", package, "--user", user, "cat", path)

        assert marker.encode() in read(prefs)
        shell("am", "force-stop", "--user", user, package)
        apk = Path(__file__).parent / f"app/build/outputs/apk/{flavor}/debug/app-{flavor}-debug.apk"
        assert b"Success" in device("install", "--user", user, "-r", str(apk))
        assert "versionCode=17 " in shell("dumpsys", "package", package)
        open_editor()
        tap(find(marker))
        migrated_prefs = ET.fromstring(read(prefs))
        assert migrated_prefs.tag == "map"
        assert all(item.get("name") != "local_chat_draft" for item in migrated_prefs)
        vault = "no_backup/draft-vault.bin"
        first = read(vault)
        assert first.startswith(b"ZSV\x01") and marker.encode() not in first
        shell("input", "keyevent", "KEYCODE_MOVE_END")
        shell("input", "text", "Saved")
        find("Đã lưu bản nháp có mã hóa trên máy.")
        second = read(vault)
        assert second.startswith(b"ZSV\x01") and first != second and marker.encode() not in second
        shell("am", "force-stop", "--user", user, package)
        open_editor()
        find(marker + "Saved")
        shell("am", "force-stop", "--user", user, package)
        print(flavor, "v16 migration, encrypted edit, process restart passed", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--adb", required=True)
    parser.add_argument("--user", required=True)
    args = parser.parse_args()
    verify(args.adb, args.user)
