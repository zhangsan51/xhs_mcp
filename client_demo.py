#!/usr/bin/env python3
"""
xhs_mcp 客户端演示 — 纯 Rust 后端 (REST API)

依赖：仅 Python 3.10+ 标准库。
用法：
  python client_demo.py --mode user
  python client_demo.py --mode creator
"""

import sys
import os
import json
import time
import argparse
import urllib.request
import urllib.parse

try:
    import qrcode  # type: ignore
    HAS_QRCODE = True
except ImportError:
    HAS_QRCODE = False

BASE_URL = "http://localhost:3000"

# ---- HTTP helpers -------------------------------------------------------

class HttpResponse:
    __slots__ = ("status", "body", "headers")

    def __init__(self, status: int, body: bytes, headers: dict):
        self.status = status
        self.body = body
        self.headers = headers

    @property
    def json(self):
        return json.loads(self.body.decode("utf-8")) if self.body else {}

    def __repr__(self):
        return f"HttpResponse(status={self.status}, body_len={len(self.body)})"


def request(method: str, path: str, *, params=None, json_body=None, timeout: int = 30) -> HttpResponse:
    url = f"{BASE_URL}{path}"
    if params:
        url += "?" + urllib.parse.urlencode(params, doseq=True)
    data = None
    headers = {"Accept": "application/json"}
    if json_body is not None:
        data = json.dumps(json_body).encode("utf-8")
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return HttpResponse(resp.status, resp.read(), dict(resp.headers.items()))
    except urllib.error.HTTPError as e:
        return HttpResponse(e.code, e.read() if e.fp else b"", dict(e.headers.items()) if e.headers else {})


# ---- Login flow ---------------------------------------------------------

def guest_init() -> dict:
    """Step 1: 获取访客 Cookie (纯算法生成)"""
    print("\n[1/3] 初始化访客会话 (pure-algorithm)...")
    resp = request("POST", "/api/auth/guest-init")
    if resp.status != 200 or not resp.json.get("success"):
        print(f"    ❌ {resp.status}: {resp.json.get('error', resp.body[:200])}")
        return {}
    cookies = resp.json.get("cookies", {})
    print(f"    ✅ 访客 Cookie 获取成功 ({len(cookies)} keys: a1, webId, gid, web_session)")
    return cookies


def create_qrcode() -> tuple:
    """Step 2: 创建二维码 (本地无 cookies — 服务器在 guest-init 时已存)"""
    print("\n[2/3] 创建登录二维码...")
    resp = request("POST", "/api/auth/qrcode/create")
    if resp.status != 200 or not resp.json.get("success"):
        print(f"    ❌ {resp.status}: {resp.json.get('error', resp.body[:200])}")
        return None, None
    qr_url = resp.json.get("qr_url")
    qr_id = resp.json.get("qr_id")
    code = resp.json.get("code")
    print(f"    ✅ QR ID: {qr_id}")
    if HAS_QRCODE and qr_url:
        print("\n" + "=" * 50)
        print("  请使用小红书 App 扫描以下二维码:")
        print("=" * 50)
        qr = qrcode.QRCode(border=1)
        qr.add_data(qr_url)
        qr.print_ascii(invert=True)
        print("=" * 50)
    else:
        print(f"    扫码链接: {qr_url}")
    return qr_id, code


def poll_qrcode_status(timeout=120) -> dict:
    """Step 3: 轮询登录状态（触发 471 时支持二次 App 扫码验证）"""
    print("\n[3/3] 等待扫码登录...")
    start = time.time()
    last_verify = None
    while time.time() - start < timeout:
        resp = request("GET", "/api/auth/qrcode/status")
        if resp.status != 200:
            print(f"    ❌ HTTP {resp.status}")
            return {}
        data = resp.json
        verify_url = data.get("verify_url")
        if verify_url and verify_url != last_verify:
            last_verify = verify_url
            print("\n" + "=" * 60)
            print("  ⚠️ 触发风控，请用小红书 App 再次扫描安全验证二维码并确认")
            print("=" * 60)
            if HAS_QRCODE:
                qr = qrcode.QRCode(border=1)
                qr.add_data(verify_url)
                qr.print_ascii(invert=True)
            print(f"    验证链接: {verify_url}")
            print("=" * 60)
        code_status = data.get("code_status", -1)
        if code_status == 0:
            print(f"    ⏳ 等待扫码 ({int(time.time() - start)}s)...")
        elif code_status == 1:
            print("    📱 等待二次验证确认..." if verify_url else "    📱 已扫码，请在小红书 App 中确认")
        elif code_status == 2:
            if data.get("success") is False:
                print(f"    ❌ {data.get('error', '登录确认后保存失败')}")
                return {}
            print("    ✅ 登录成功！")
            return data.get("new_cookies", {})
        else:
            print(f"    ❌ {data.get('error', 'unknown')}")
            return {}
        time.sleep(2)
    print("    ❌ 超时")
    return {}


# ---- API smoke tests ----------------------------------------------------

def test_user_me() -> bool:
    print("\n[API] GET /api/user/me")
    resp = request("GET", "/api/user/me")
    print(f"    HTTP {resp.status} — {len(resp.body)} bytes")
    return resp.status == 200


def test_search_trending() -> bool:
    print("\n[API] GET /api/search/trending")
    resp = request("GET", "/api/search/trending")
    print(f"    HTTP {resp.status} — {len(resp.body)} bytes")
    return resp.status == 200


def test_search_notes(keyword: str = "test") -> bool:
    print(f"\n[API] POST /api/search/notes (keyword={keyword!r})")
    resp = request("POST", "/api/search/notes",
                   json_body={"keyword": keyword, "page": 1, "page_size": 20, "sort": "general", "note_type": 0})
    print(f"    HTTP {resp.status} — {len(resp.body)} bytes")
    return resp.status == 200


def test_homefeed_recommend() -> bool:
    print("\n[API] POST /api/feed/homefeed/recommend")
    resp = request("POST", "/api/feed/homefeed/recommend",
                   json_body={"cursor_score": "", "num": 5, "refresh_type": 1, "note_index": 0,
                              "unread_begin_note_id": "", "unread_end_note_id": "",
                              "unread_note_count": 0, "category": "homefeed_recommend",
                              "search_key": "", "need_num": 5,
                              "image_formats": ["jpg", "webp", "avif"], "need_filter_image": False})
    print(f"    HTTP {resp.status} — {len(resp.body)} bytes")
    return resp.status == 200


# ---- CLI ----------------------------------------------------------------

def main():
    global BASE_URL
    parser = argparse.ArgumentParser(description="XHS Rust Tools CLI demo")
    parser.add_argument("--mode", choices=["user", "creator", "api"], default="user",
                        help="Login mode or just smoke-test API")
    parser.add_argument("--base-url", default=os.environ.get("XHS_BASE_URL", BASE_URL))
    parser.add_argument("--login-timeout", type=int, default=180)
    args = parser.parse_args()

    BASE_URL = args.base_url

    print("=" * 60)
    print("  xhs_mcp 纯 Rust 后端（REST API）")
    print(f"  Server: {BASE_URL}")
    print("=" * 60)

    if args.mode in ("user", "creator"):
        if args.mode == "user":
            print("\n--- 用户登录流程 ---")
            guest_init()
            create_qrcode()
            poll_qrcode_status(args.login_timeout)
        else:
            print("\n--- 创作者登录流程 ---")
            resp = request("POST", "/api/creator/auth/guest-init")
            print(f"    guest-init: HTTP {resp.status}")
            if resp.json.get("success"):
                resp = request("POST", "/api/creator/auth/qrcode/create",
                               json_body={"cookies": resp.json.get("cookies", {})})
                print(f"    qrcode/create: HTTP {resp.status}")
                if HAS_QRCODE and resp.json.get("qr_url"):
                    qr = qrcode.QRCode(border=1)
                    qr.add_data(resp.json["qr_url"])
                    qr.print_ascii(invert=True)
                print(f"    扫码: {resp.json.get('qr_url')}")

    print("\n--- API smoke test ---")
    test_user_me()
    test_search_trending()
    test_search_notes()
    test_homefeed_recommend()

    print("\n" + "=" * 60)
    print("  完成")
    print("=" * 60)


if __name__ == "__main__":
    main()