"""Exercise the directory route on a dedicated Android test emulator user."""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import time
import xml.etree.ElementTree as ET


def run(adb, flavor, user, output):
    def device(*args):
        return subprocess.check_output([adb, "-s", "emulator-5554", *args], timeout=25)

    def shell(*args):
        return device("shell", *args).decode("utf-8").strip()

    if user == "0" or shell("am", "get-current-user") != user:
        raise RuntimeError("Select an isolated, non-owner emulator user first")
    if not re.search(r"UserInfo\{" + re.escape(user) + r":ZaliteV16Test:", shell("pm", "list", "users")):
        raise RuntimeError("Unexpected test user")
    package = "org.ctdozlite.mobile." + flavor
    shell("am", "start", "-W", "--user", user, "-n", package + "/org.ctdozlite.mobile.MainActivity")

    def tree():
        result = shell("uiautomator", "dump", "/data/local/tmp/zalite-v16-directory.xml")
        if "dumped" not in result.lower():
            raise ValueError("No fresh UI snapshot")
        return ET.fromstring(device("exec-out", "cat", "/data/local/tmp/zalite-v16-directory.xml"))

    def find(label=None, kind=None, timeout=18):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                for node in tree().iter("node"):
                    a = node.attrib
                    if a.get("package") != package:
                        continue
                    if kind and a.get("class") != kind:
                        continue
                    if label is None or label in (a.get("text"), a.get("content-desc")):
                        return a
            except (ET.ParseError, ValueError):
                pass
        raise RuntimeError(f"Missing control {label or kind}")

    def tap(node):
        x1, y1, x2, y2 = map(int, re.findall(r"\d+", node["bounds"]))
        shell("input", "tap", str((x1 + x2) // 2), str((y1 + y2) // 2))

    def screenshot(name):
        png = device("exec-out", "screencap", "-p")
        if not png.startswith(b"\x89PNG\r\n\x1a\n"):
            raise ValueError("Invalid screenshot")
        path = output / f"android-v16-{flavor}-{name}.png"
        path.write_bytes(png)
        print(path.name, hashlib.sha256(png).hexdigest())

    tap(find("Danh bạ"))
    tap(find("Về tin nhắn"))
    tap(find("Xem hội thoại mẫu • dữ liệu thử"))
    find("Khách hàng mẫu")
    tap(find("Danh bạ"))
    find("Gia đình mẫu")
    find("Khách hàng mẫu")
    screenshot("contacts")
    tap(find("Nhóm"))
    find("Nhóm kinh doanh mẫu")
    tap(find(kind="android.widget.EditText"))
    shell("input", "text", "nhom")
    find("Nhóm kinh doanh mẫu")
    tap(find("Nhóm kinh doanh mẫu"))
    find("Về danh bạ")
    find("Dữ liệu thử • không kết nối Zalo")
    tap(find("Về danh bạ"))
    find("Nhóm kinh doanh mẫu")
    assert find(kind="android.widget.EditText")["text"] == "nhom"
    screenshot("group-search")
    tap(find("Cá nhân"))
    find("Không tìm thấy tên phù hợp.")
    print(flavor, "PASS empty directory, people, group search, chat, return, no results")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("adb")
    parser.add_argument("flavor", choices=["fork", "internal"])
    parser.add_argument("user")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    run(args.adb, args.flavor, args.user, args.output)
