"""Frappe 站点的本地配置和子进程管理。"""

import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

STOP = threading.Event()


def watch_host() -> None:
    """启动与营业期间都响应节点关闭的管道。"""
    def read_to_close():
        sys.stdin.read()
        STOP.set()

    threading.Thread(target=read_to_close, daemon=True).start()


def write_private(path: Path, value) -> None:
    """配置和数据库凭据只写入站点自己的私密目录。"""
    temp = path.with_name(f".{path.name}.{os.getpid()}")
    fd = os.open(temp, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as stream:
            json.dump(value, stream)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temp, path)
    finally:
        temp.unlink(missing_ok=True)


def run_bench(python: str, sites: Path, env: dict, *args: str, capture: bool = False) -> str:
    """参数经私有管道交付，连接密码不出现在进程命令行。"""
    command = [
        python, "-c",
        "import json,sys; sys.argv.extend(json.load(sys.stdin)); "
        "from frappe.utils.bench_helper import main; main()",
    ]
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, text=True, cwd=sites, env=env) as process:
        payload = json.dumps(["frappe", *args])
        while not STOP.is_set():
            try:
                output, _ = process.communicate(payload, timeout=0.25)
                break
            except subprocess.TimeoutExpired:
                payload = None
        else:
            terminate(process)
            raise SystemExit(0)
    if process.returncode:
        # 框架诊断可能包含凭据。只报告失败操作与退出码。
        operation = args[2] if args[0] == "--site" else args[0]
        raise RuntimeError(f"Frappe {operation} 失败，退出码 {process.returncode}")
    return output if capture else ""


def terminate(child: subprocess.Popen, timeout: float = 8) -> None:
    if child.poll() is None:
        child.terminate()
    try:
        child.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        child.kill()
        child.wait()


def supervise(commands: list[list[str]], cwd: Path, env: dict) -> int:
    children = []
    try:
        for command in commands:
            children.append(subprocess.Popen(command, cwd=cwd, env=env,
                                             stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                             stderr=subprocess.DEVNULL))
        while not STOP.wait(0.25):
            if any(child.poll() is not None for child in children):
                return 1
        return 0
    finally:
        for child in children:
            if child.poll() is None:
                child.terminate()
        limit = time.monotonic() + 8
        for child in children:
            terminate(child, max(0, limit - time.monotonic()))
