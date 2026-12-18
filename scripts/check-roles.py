#!/usr/bin/env python3
"""Check browser sessions and permissions on a running Giro stack.

Use GIRO_URL to override http://127.0.0.1:18080. Reads the three role
passwords from .giro/demo.env. Never sends a command to a real bed.
"""

import base64
import json
import os
import secrets
import sys
from http.client import HTTPConnection, HTTPException, HTTPSConnection
from http.cookies import CookieError, SimpleCookie
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
ORIGIN = os.getenv("GIRO_URL", "http://127.0.0.1:18080").rstrip("/")
URL = urlsplit(ORIGIN)
ROLES = ("demo", "enfermagem", "gestao")
MISSING = "bed-missing"
SESSION = "giro_session"


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def passwords():
    env = ROOT / ".giro/demo.env"
    check(env.is_file(), "Execute scripts/bootstrap.sh antes do teste.")
    credentials = {}
    for line in env.read_text(encoding="utf-8").splitlines():
        name, _, value = line.partition("=")
        if name.startswith("GIRO_PASSWORD_"):
            credentials[name.removeprefix("GIRO_PASSWORD_").lower()] = value.strip().strip("\"'")
    check(all(credentials.get(role) for role in ROLES),
          "Faltam senhas de perfil em .giro/demo.env. Execute scripts/bootstrap.sh.")
    return credentials


def request(path, expected, cookie=None, data=None, *, origin=ORIGIN):
    # One direct request, without redirects, proxies or the internal bearer token.
    connection = HTTPSConnection if URL.scheme == "https" else HTTPConnection
    client = connection(URL.hostname, URL.port, timeout=8)
    headers = {}
    if origin is not None:
        headers["Origin"] = origin
    if cookie:
        headers["Cookie"] = cookie
    if path == "ws":
        headers.update({
            "Upgrade": "websocket", "Connection": "Upgrade", "Sec-WebSocket-Version": "13",
            "Sec-WebSocket-Key": base64.b64encode(secrets.token_bytes(16)).decode("ascii"),
        })
    body = None
    method = "GET"
    if data is not None:
        method = "POST"
        headers["Content-Type"] = "application/json"
        body = json.dumps(data).encode()
    try:
        client.request(method, "/api/" + path, body, headers)
        response = client.getresponse()
        content = response.read()
        check(response.status == expected,
              f"{method} /api/{path} esperava HTTP {expected}, recebeu {response.status}.")
        return response.headers, content
    finally:
        client.close()


def session_cookie(headers, *, cleared=False):
    jar = SimpleCookie()
    jar.load(headers.get("Set-Cookie", ""))
    check(SESSION in jar, "Cookie de sessão ausente.")
    cookie = jar[SESSION]
    check(cookie["httponly"] and cookie["samesite"].lower() == "strict"
          and cookie["path"] == "/api" and not cookie["domain"],
          "Atributos de proteção do cookie inválidos.")
    check(bool(cookie["secure"]) == (URL.scheme == "https"), "Atributo Secure inesperado.")
    if cleared:
        check(not cookie.value and cookie["max-age"] == "0", "Logout não limpou o cookie.")
    else:
        check(len(cookie.value) == 64 and int(cookie["max-age"]) > 0,
              "Cookie de sessão inválido.")
    return f"{cookie.key}={cookie.coded_value}"


def login(role, credentials, active, previous=None):
    headers, raw = request("login", 200, previous, {"role": role, "password": credentials[role]})
    cookie = session_cookie(headers)
    active.add(cookie)
    info = json.loads(raw)
    check(info.get("role") == role and info.get("actor", "").startswith(role + "-"),
          f"Perfil ou ator incorreto para {role}.")
    check("no-store" in headers.get("Cache-Control", ""), "Login permite cache.")
    check(json.loads(request("session", 200, cookie)[1]) == info, "Sessão diverge do login.")
    if previous:
        check(cookie != previous, "O login reutilizou a sessão anterior.")
        request("session", 401, previous)
        active.discard(previous)
    return cookie


def logout(cookie, active):
    headers, _ = request("logout", 204, cookie, {})
    session_cookie(headers, cleared=True)
    request("session", 401, cookie)
    active.discard(cookie)


def privileges(role, cookie):
    for path in ("beds", "events?limit=1", "cleaning?limit=1", "integrity"):
        request(path, 200, cookie)
    # For an authorized role the simulator rejects the unknown bed, and the
    # ward rejects the command. A denied role must be stopped before either.
    demo = role == "demo"
    operator = role in ("enfermagem", "demo")
    request("demo", 200 if demo else 403, cookie)
    request("demo", 404 if demo else 403, cookie,
            {"action": "pose", "bed": MISSING, "pose": "lying_center"})
    request("demo", 404 if operator else 403, cookie,
            {"action": "badge", "bed": MISSING, "badge_id": 1})
    request(f"beds/{MISSING}/commands", 409 if operator else 403, cookie, {"action": "reserve"})
    print(f"OK  Permissões de {role}")


def run(active):
    check(URL.hostname and not URL.username and not URL.password
          and not (URL.path or URL.query or URL.fragment)
          and (URL.scheme == "https" or (URL.scheme == "http"
              and URL.hostname in ("localhost", "127.0.0.1", "::1"))),
          "GIRO_URL deve ser uma origem HTTPS ou HTTP local.")
    credentials = passwords()
    for path in ("session", "beds", "demo", "events", "cleaning", "integrity", "ws"):
        request(path, 401)
    bad, _ = request("login", 401, data={"role": "demo", "password": secrets.token_hex(32)})
    check(not bad.get("Set-Cookie"), "Uma senha inválida recebeu cookie.")
    other = login("gestao", credentials, active)
    current = None
    for role in ROLES:
        current = login(role, credentials, active, current)
        privileges(role, current)
        upgrade, _ = request("ws", 101, current)
        check(upgrade.get("Upgrade", "").lower() == "websocket", "Falha no upgrade WebSocket.")
        for origin in (None, "https://invalid.example"):
            request("logout", 403, current, {}, origin=origin)
            request("ws", 403, current, origin=origin)
            request("login", 403, current, {"role": role, "password": credentials[role]},
                    origin=origin)
        request("session", 200, current)
        request("session", 200, other)
    logout(current, active)
    request("session", 200, other)
    logout(other, active)
    print("OK  Credenciais, cookies, origem, rotação, isolamento e logout")


def main():
    active = set()
    try:
        run(active)
    finally:
        # Best effort cleanup on failure. Do not print headers, cookies or bodies.
        for cookie in active:
            try:
                request("logout", 204, cookie, {})
            except (AssertionError, HTTPException, OSError, ValueError):
                pass


if __name__ == "__main__":
    try:
        main()
    except AssertionError as exc:
        sys.exit(f"Falha: {exc}")
    except (HTTPException, OSError, ValueError, CookieError, AttributeError) as exc:
        sys.exit(f"Falha ao verificar sessões ({type(exc).__name__}).")
