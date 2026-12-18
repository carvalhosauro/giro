#!/usr/bin/env python3
"""Exercise the running demo end to end. Resets all beds before and after the run.

Use a dedicated Compose stack with GIRO_CLEANING_MS=1000 and at least two
beds. GIRO_URL defaults to http://127.0.0.1:18080. Set GIRO_TOKEN or supply
.giro/demo.env. Pass --restart to exercise the local Compose services too.
"""

import argparse
import json
import os
import subprocess
import sys
import time
from contextlib import contextmanager
from http.client import HTTPException
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[1]
PRIMARY, CONTROL = "bed-01", "bed-02"


def read_token():
    if value := os.getenv("GIRO_TOKEN"):
        return value
    env = ROOT / ".giro/demo.env"
    if env.is_file():
        for line in env.read_text(encoding="utf-8").splitlines():
            key, _, value = line.partition("=")
            if key.strip() == "GIRO_TOKEN" and value.strip():
                return value.strip().strip("\"'")
    raise SystemExit("Defina GIRO_TOKEN ou gere .giro/demo.env antes do teste.")


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def wait(label, fetch, matches, timeout=15):
    """Poll reads only. Never repeat a command after an ambiguous response."""
    deadline = time.monotonic() + timeout
    while True:
        try:
            value = fetch()
            if matches(value):
                print(f"OK  {label}", flush=True)
                return value
            last = repr(value)[:600]
        except HTTPError as error:
            if error.code < 500:
                raise
            last = str(error)
        except (OSError, HTTPException) as error:
            last = str(error)
        if time.monotonic() >= deadline:
            raise AssertionError(f"Tempo esgotado em {label}. Última resposta: {last}")
        time.sleep(0.25)


class Demo:
    def __init__(self):
        self.url = os.getenv("GIRO_URL", "http://127.0.0.1:18080").rstrip("/")
        self.token = read_token()

    def request(self, path, body=None, *, auth=True):
        req = Request(self.url + path)
        if auth:
            req.add_header("Authorization", f"Bearer {self.token}")
        if body is not None:
            req.add_header("Content-Type", "application/json")
            req.data = json.dumps(body).encode()
        with urlopen(req, timeout=5) as response:
            raw = response.read()
            return json.loads(raw) if raw else None

    def health(self):
        wait("Servidor acessível", lambda: self.request("/health", auth=False),
             lambda data: data["ok"] is True, timeout=40)

    def action(self, action, **fields):
        self.request("/api/demo", {"action": action, **fields})

    def command(self, action):
        self.request(f"/api/beds/{PRIMARY}/commands", {"action": action})

    def beds(self):
        return {row["bed"]: row for row in self.request("/api/beds")}

    def node(self):
        return next(row for row in self.request("/api/demo")["beds"] if row["bed"] == PRIMARY)

    def events(self, kind):
        return [row for row in self.request(f"/api/events?bed={PRIMARY}") if row["kind"] == kind]

    def cleaning(self):
        return self.request(f"/api/cleaning?bed={PRIMARY}")

    def state(self, state, observation, timeout=15):
        return wait(f"{PRIMARY} em {state}, observação {observation}",
                    lambda: self.beds()[PRIMARY],
                    lambda b: b["state"] == state and b["observation"] == observation,
                    timeout=timeout)

    def drained(self):
        wait("Confirmação do servidor recebida e fila vazia", self.node,
             lambda n: n["connected"] and n["pending"] == 0)

    @contextmanager
    def disconnected(self, link):
        self.action("link", link=link, enabled=False)
        try:
            yield
        finally:
            self.action("link", link=link, enabled=True)


def fresh(bed):
    return bed["online"] and bed["telemetry"] is not None


def exercise_outbox(api):
    api.command("reserve")
    api.state("Reserved", "Vacant")
    api.drained()
    initial = api.beds()[PRIMARY]["seq"]
    with api.disconnected(PRIMARY):
        api.action("pose", bed=PRIMARY, pose="lying_center")
        wait("Ocupação na fila do nó desconectado", api.node,
             lambda node: not node["connected"] and node["pending"] == 1)
        # Both nodes share the simulator's clock. No host clock sync is needed.
        before = api.beds()[CONTROL]["telemetry"]["ts"]
        isolated = wait("Apenas o primeiro leito perdeu a rede", api.beds,
                        lambda beds: not beds[PRIMARY]["online"]
                        and beds[PRIMARY]["observation"] == "Unknown"
                        and all(fresh(b) for name, b in beds.items() if name != PRIMARY)
                        and beds[CONTROL]["telemetry"]["ts"] > before)
        check(isolated[PRIMARY]["state"] == "Reserved", "O leito mudou sem conexão")
        check(isolated[PRIMARY]["seq"] == initial, "Evento recebido com o link cortado")
        last_offline_ms = isolated[CONTROL]["telemetry"]["ts"]

    api.state("Occupied", "Occupied")
    api.drained()
    received = [e for e in api.events("occupancy") if e["seq"] > initial]
    check(len(received) == 1 and received[0]["seq"] == initial + 1,
          "A fila deve entregar uma única ocupação, sem lacuna na sequência")
    check(received[0]["ts"] <= last_offline_ms, "A ocupação deveria ter ocorrido sem rede")
    api.action("replay", bed=PRIMARY)
    wait("Reenvio rejeitado", lambda: api.events("replay"),
         lambda rows: rows and rows[0]["data"]["received"] == initial + 1)
    check([e for e in api.events("occupancy") if e["seq"] > initial] == received,
          "O replay duplicou a ocupação")
    api.state("Occupied", "Occupied")


def exercise_faults(api):
    def control():
        return api.beds()[CONTROL]["telemetry"]

    api.action("fault", bed=CONTROL, target="a", kind="out_of_range")
    wait("Pressão fora da faixa com redundância", control,
         lambda t: t and t["health"][0] == "OutOfRange" and not t["degraded"])
    for target in ("b", "c", "d", "radar"):
        api.action("fault", bed=CONTROL, target=target, kind="missing")
    wait("Todos os canais indisponíveis", control,
         lambda t: t and t["health"] == ["OutOfRange"] + ["Missing"] * 4
         and t["degraded"] and t["score"] is None)
    for target in ("a", "b", "c", "d", "radar"):
        api.action("fault", bed=CONTROL, target=target, kind=None)
    wait("Canais restaurados", control,
         lambda t: t and t["health"] == ["Ok"] * 5 and not t["degraded"])

    with api.disconnected("internet"):
        before = control()["ts"]
        check(not api.request("/api/demo")["links"]["internet"], "Internet ainda ativa")
        wait("Rede local ativa sem internet simulada", control, lambda t: t and t["ts"] > before)

    with api.disconnected("server"):
        wait("Servidor isolado do broker", api.beds,
             lambda beds: PRIMARY in beds and all(not b["online"] for b in beds.values()))
        check(api.node()["connected"], "A conexão do nó ao broker caiu junto com o servidor")
    wait("Servidor reconectado", api.beds, lambda beds: all(map(fresh, beds.values())))

    with api.disconnected("broker"):
        wait("Todos os leitos sem broker", api.beds,
             lambda beds: PRIMARY in beds and CONTROL in beds
             and all(not b["online"] and b["observation"] == "Unknown" for b in beds.values()))
    wait("Telemetria restabelecida", api.beds,
         lambda beds: PRIMARY in beds and CONTROL in beds and all(map(fresh, beds.values())))


def integrity(api):
    data = api.request("/api/integrity")
    check(data["ok"] is True and data["count"] > 0, f"Falha de integridade: {data}")
    return data["count"]


def exercise_reboot(api):
    previous = api.beds()[PRIMARY]["seq"]
    api.action("reboot", bed=PRIMARY)
    api.state("Occupied", "Unknown")

    def relearned(bed):
        check(bed["state"] == "Occupied" and bed["observation"] != "Vacant",
              "A reinicialização criou uma falsa desocupação")
        return fresh(bed) and bed["observation"] == "Occupied" and bed["seq"] > previous

    wait("Ocupação reaprendida com sequência preservada", lambda: api.beds()[PRIMARY], relearned)
    api.drained()


def exercise_restart(api):
    count = integrity(api)
    for service in ("giro-server", "mosquitto"):
        previous = {name: bed["telemetry"]["ts"] for name, bed in api.beds().items()}
        subprocess.run(["docker", "compose", "restart", service], cwd=ROOT, check=True, timeout=60)
        api.health()
        wait(f"Reconexão após reiniciar {service}", api.beds,
             lambda beds: beds[PRIMARY]["state"] == "Cleaning"
             and all(fresh(beds[name]) and beds[name]["telemetry"]["ts"] > ts
                     for name, ts in previous.items()), timeout=30)
        check(integrity(api) >= count, f"Perda de histórico após reiniciar {service}")
        check(api.cleaning()[0]["data"]["result"] == "refused", "Histórico de limpeza perdido")


def exercise_cleaning(api, restart):
    api.command("discharge")
    api.state("CleaningPending", "Occupied")
    api.action("badge", bed=PRIMARY, badge_id=7)
    api.state("Cleaning", "Occupied")
    check(api.cleaning()[0]["data"]["result"] == "started", "Falta o início da limpeza")

    # Overlap the 30-second vacancy window with independent failure checks.
    last_occupied_ms = api.beds()[PRIMARY]["telemetry"]["ts"]
    api.action("pose", bed=PRIMARY, pose="empty")
    time.sleep(1.1)
    api.action("badge", bed=PRIMARY, badge_id=7)
    wait("Crachá recusado com o leito ocupado", api.cleaning,
         lambda log: log and log[0]["data"]["result"] == "refused"
         and "CleaningBedOccupied" in log[0]["data"]["alerts"])
    api.state("Cleaning", "Occupied")
    exercise_faults(api)
    if restart:
        exercise_restart(api)

    api.state("Cleaning", "Vacant", timeout=35)
    api.drained()
    check(api.events("occupancy")[0]["ts"] >= last_occupied_ms + 30_000,
          "A borda declarou desocupação antes dos 30 segundos contínuos")
    previous = api.beds()[PRIMARY]["seq"]
    with api.disconnected(PRIMARY):
        api.state("Cleaning", "Unknown")
        api.action("badge", bed=PRIMARY, badge_id=7)
        wait("Crachá aguardando reconexão", api.node, lambda n: n["pending"] == 1)
    api.drained()
    resent = wait("Crachá antigo registrado", lambda: api.events("badge"),
                  lambda rows: rows and rows[0]["seq"] == previous + 1)
    api.state("Cleaning", "Vacant")
    check(resent[0]["data"]["result"] == "refused", "Crachá antigo liberou o leito")

    api.action("badge", bed=PRIMARY, badge_id=7)
    api.state("Available", "Vacant")
    check(api.cleaning()[0]["data"]["result"] == "completed", "Falta a conclusão da limpeza")
    api.drained()


def smoke(restart):
    api = Demo()
    api.health()
    try:
        api.request("/api/beds", auth=False)
    except HTTPError as error:
        check(error.code in (401, 403), f"Erro de autenticação inesperado: {error}")
    else:
        raise AssertionError("A API permitiu acesso sem autenticação")
    print("OK  API protegida", flush=True)
    api.request("/api/beds")  # Verify the token before making any changes.
    api.action("reset")
    try:
        wait("Leitos disponíveis após reset", api.beds,
             lambda beds: PRIMARY in beds and CONTROL in beds
             and all(fresh(b) and b["state"] == "Available"
                     and b["observation"] == "Vacant" for b in beds.values()), timeout=30)
        exercise_outbox(api)
        exercise_reboot(api)
        exercise_cleaning(api, restart)
        print(f"OK  Integridade de {integrity(api)} registros", flush=True)
    finally:
        api.action("reset")
    print("OK  Teste concluído e demonstração reinicializada")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--restart", action="store_true",
                        help="Reiniciar giro-server e mosquitto pelo Docker Compose local")
    try:
        smoke(parser.parse_args().restart)
    except (AssertionError, OSError, HTTPException, subprocess.SubprocessError) as exc:
        sys.exit(f"FALHA  {exc}")
