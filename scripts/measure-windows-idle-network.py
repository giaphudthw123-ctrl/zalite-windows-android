"""Compare two Windows GUI binaries using fresh profiles and a non-forwarding HTTP proxy."""
import argparse
from bisect import bisect_right
from collections import Counter
import ctypes as C
from ctypes import wintypes as W
import hashlib
import json
import os
from pathlib import Path
import selectors
import socket
import subprocess
import tempfile
import time


def root_window(pid):
    found = []
    callback = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)

    @callback
    def visit(hwnd, _):
        owner = W.DWORD()
        C.windll.user32.GetWindowThreadProcessId(hwnd, C.byref(owner))
        if owner.value == pid and C.windll.user32.IsWindowVisible(hwnd):
            name = C.create_unicode_buffer(128)
            C.windll.user32.GetClassNameW(hwnd, name, len(name))
            if name.value == "Window Class" and C.windll.user32.GetWindowTextLengthW(hwnd):
                found.append(hwnd)
        return True

    C.windll.user32.EnumWindows(visit, 0)
    return found[0] if found else None


class Counters(C.Structure):
    _fields_ = [("cb", W.DWORD), ("faults", W.DWORD)] + [
        (name, C.c_size_t) for name in ("peak", "working", "q1", "q2", "q3", "q4", "page", "peakpage", "private")
    ]


def resources(process):
    handle = W.HANDLE(process._handle)
    times = [C.c_uint64() for _ in range(4)]
    if not C.windll.kernel32.GetProcessTimes(handle, *(C.byref(t) for t in times)):
        raise C.WinError()
    memory = Counters()
    memory.cb = C.sizeof(memory)
    if not C.windll.psapi.GetProcessMemoryInfo(handle, C.byref(memory), memory.cb):
        raise C.WinError()
    return (times[2].value + times[3].value) / 1e7, memory.working, memory.private


class IoCounters(C.Structure):
    _fields_ = [(name, C.c_uint64) for name in (
        "read_operations", "write_operations", "other_operations",
        "read_bytes", "write_bytes", "other_bytes",
    )]


def process_io(process):
    """Process I/O includes devices/pipes/network; this is not physical disk traffic."""
    counters = IoCounters()
    if not C.windll.kernel32.GetProcessIoCounters(W.HANDLE(process._handle), C.byref(counters)):
        raise C.WinError()
    return {name: getattr(counters, name) for name, _ in counters._fields_}


def resident_pages(process):
    """Group observed resident pages by loaded PE image, retaining their byte counts."""
    import mmap
    api = C.windll.psapi
    handle = W.HANDLE(process._handle)
    modules = (W.HMODULE * 1024)()
    needed = W.DWORD()
    if not api.EnumProcessModules(handle, modules, C.sizeof(modules), C.byref(needed)):
        raise C.WinError()
    if needed.value > C.sizeof(modules):
        raise RuntimeError("Module inventory exceeded buffer")
    class ModuleInfo(C.Structure):
        _fields_ = [("base", C.c_void_p), ("size", W.DWORD), ("entry", C.c_void_p)]

    images = []
    for module in modules[:needed.value // C.sizeof(W.HMODULE)]:
        info, name = ModuleInfo(), C.create_unicode_buffer(512)
        if not api.GetModuleInformation(handle, W.HMODULE(module), C.byref(info), C.sizeof(info)):
            raise C.WinError()
        if not api.GetModuleBaseNameW(handle, W.HMODULE(module), name, len(name)):
            raise C.WinError()
        images.append((info.base, info.base + info.size, name.value.lower()))
    images.sort()
    starts = [base for base, _, _ in images]
    class Region(C.Structure):
        _fields_ = [("base", C.c_void_p), ("allocation", C.c_void_p),
                    ("protection", W.DWORD), ("size", C.c_size_t),
                    ("state", W.DWORD), ("current_protection", W.DWORD), ("kind", W.DWORD)]
    capacity = 1 + 2 * resources(process)[1] // mmap.PAGESIZE
    pages = (C.c_size_t * capacity)()
    if not api.QueryWorkingSet(handle, pages, C.sizeof(pages)):
        raise C.WinError()
    counts = Counter()
    region_end, region_name = 0, ""
    for item in sorted(pages[1:pages[0]+1]):
        address = item & ~(mmap.PAGESIZE-1)
        idx = bisect_right(starts, address) - 1
        if idx >= 0 and address < images[idx][1]:
            name = "main_executable" if images[idx][2].endswith(".exe") else images[idx][2]
        else:
            if address >= region_end:
                region = Region()
                if not C.windll.kernel32.VirtualQueryEx(handle, C.c_void_p(address), C.byref(region), C.sizeof(region)):
                    raise C.WinError()
                region_end = region.base + region.size
                region_name = {0x20000: "private_pages", 0x40000: "mapped_pages",
                               0x1000000: "other_image_pages"}.get(region.kind, "unclassified_pages")
            name = region_name
        counts[name] += mmap.PAGESIZE
    return dict(counts.most_common())


def measure(exe, seconds, profile_ram=False):
    response = b"HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    with tempfile.TemporaryDirectory(prefix="zalite-net-") as profile, socket.socket() as server, selectors.DefaultSelector() as sel:
        server.bind(("127.0.0.1", 0))
        server.listen()
        server.setblocking(False)
        sel.register(server, selectors.EVENT_READ)
        proxy = f"http://127.0.0.1:{server.getsockname()[1]}"
        env = dict(os.environ, HTTP_PROXY=proxy, HTTPS_PROXY=proxy, ALL_PROXY=proxy, NO_PROXY="")
        launch_started = time.monotonic()
        process = subprocess.Popen([exe, "--gui", "--data-dir", profile, "--proxy", proxy],
                                   cwd=profile, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        totals = [0, 0, 0]
        clients = {}

        def pump():
            if process.poll() is not None:
                raise RuntimeError(f"Fixture exited with {process.returncode}")
            for key, _ in sel.select(0.05):
                if key.fileobj is server:
                    conn, _ = server.accept()
                    conn.setblocking(False)
                    sel.register(conn, selectors.EVENT_READ)
                    clients[conn] = b""
                    totals[0] += 1
                    continue
                conn = key.fileobj
                try:
                    data = conn.recv(8192)
                    totals[1] += len(data)
                    tail = clients[conn] + data
                    if data and b"\r\n\r\n" not in tail:
                        clients[conn] = tail[-3:]
                        continue
                    if data:
                        totals[2] += conn.send(response)
                except ConnectionError:
                    pass
                sel.unregister(conn)
                del clients[conn]
                conn.close()

        def sample():
            before = totals.copy()
            io_before = process_io(process)
            cpu = resources(process)[0]
            start = time.monotonic()
            while time.monotonic() - start < seconds:
                pump()
            elapsed = time.monotonic() - start
            after, working, private = resources(process)
            io_after = process_io(process)
            return dict(seconds=round(elapsed, 3), connections=totals[0]-before[0],
                        client_bytes=totals[1]-before[1], proxy_bytes=totals[2]-before[2],
                        one_core_cpu_percent=round(100*(after-cpu)/elapsed, 2),
                        working_set_bytes=working, private_bytes=private,
                        process_io_delta={key: io_after[key] - io_before[key] for key in io_before})

        try:
            deadline = time.monotonic() + 40
            while not (hwnd := root_window(process.pid)):
                if time.monotonic() > deadline:
                    raise RuntimeError("No visible root window")
                pump()
            startup = totals.copy()
            startup_root_window_seconds = time.monotonic() - launch_started
            startup_io = process_io(process)
            visible = sample()
            if profile_ram:
                visible["resident_bytes_by_image"] = resident_pages(process)
            C.windll.user32.ShowWindowAsync(W.HWND(hwnd), 6)
            deadline = time.monotonic() + 5
            while not C.windll.user32.IsIconic(W.HWND(hwnd)):
                if time.monotonic() > deadline:
                    raise RuntimeError("Window did not minimize")
                pump()
            minimized = sample()
            if not C.windll.user32.IsIconic(W.HWND(hwnd)):
                raise RuntimeError("Window did not stay minimized")
            def counts(values):
                return dict(zip(("connections", "client_bytes", "proxy_bytes"), values))
            with exe.open("rb") as stream:
                digest = hashlib.file_digest(stream, "sha256").hexdigest()
            return dict(executable_bytes=exe.stat().st_size, sha256=digest,
                        startup_root_window_seconds=round(startup_root_window_seconds, 3), startup_process_io=startup_io,
                        startup=counts(startup), total_observed=counts(totals), visible=visible, minimized=minimized,
                        profile_file_bytes=sum(f.stat().st_size for f in Path(profile).rglob("*") if f.is_file()))
        finally:
            process.kill()
            process.wait(timeout=10)
            for conn in clients:
                conn.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("original", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--seconds", type=int, default=30)
    parser.add_argument("--candidate-first", action="store_true")
    parser.add_argument("--profile-ram", action="store_true")
    args = parser.parse_args()
    if args.seconds < 1:
        parser.error("Expected a positive sample duration")
    runs = [("original", args.original), ("candidate", args.candidate)]
    if args.candidate_first:
        runs.reverse()
    print(json.dumps({name: measure(exe.resolve(), args.seconds, args.profile_ram) for name, exe in runs}, indent=2))
