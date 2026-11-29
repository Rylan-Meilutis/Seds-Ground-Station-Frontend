#!/usr/bin/env python3
"""A minimal backend for the ground-station UI. Example only.

It serves the handful of routes the UI needs to open a dashboard, streams one
made-up sensor over the WebSocket, and logs the commands it receives. There
is no sign-in, no storage and no real hardware: everything is static or
generated. Use it to see the UI come up, then replace each piece with your
own system.

    python3 -m pip install aiohttp
    python3 server.py --port 8080 [--app ../../../dist/public]

Then point the native app at http://<this machine>:8080, or build the web
app (`python3 build.py web`) and pass its `dist/public` folder with --app so
the browser build is served from this origin.

See docs/building-a-backend.md for what each route means.
"""
import argparse
import asyncio
import json
import math
import time
from pathlib import Path

from aiohttp import WSMsgType, web

SENDER = "DEMO"          # the board/sender id rows come from
DATA_TYPE = "DEMO_SENSOR"  # the telemetry type this example streams

LAYOUT = {
    "version": 1,
    "branding": {"app_name": "Example Station", "dashboard_title": "Example"},
    "main_tabs": ["state", "connection-status", "actions", "data"],
    "connection_tab": {"sections": [{"kind": "board_status", "title": "Boards"}]},
    "network_tab": {"enabled": False, "expected_boards": [SENDER]},
    "actions_tab": {
        "show_flight_setup": False,
        "show_fill_targets": False,
        "actions": [
            {"label": "Abort", "cmd": "Abort",
             "border": "#ef4444", "bg": "#450a0a", "fg": "#fecaca"},
            {"label": "Ping", "cmd": "Ping",
             "border": "#38bdf8", "bg": "#0c4a6e", "fg": "#e0f2fe",
             "confirm": {"title": "Send a ping?",
                         "message": "The example station logs it and replies with a notification.",
                         "button": "Send ping"}},
        ],
    },
    "data_tab": {
        "tabs": [
            {"id": DATA_TYPE, "label": "Sensor",
             "channels": ["Temperature", "Pressure"],
             "chart": {"enabled": True}},
        ],
    },
    "state_tab": {
        "states": [{
            "states": ["Startup", "Idle", "Fill", "Armed", "Launch",
                       "InFlight", "Landed", "Aborted"],
            "sections": [
                {"title": "Boards", "widgets": [{"kind": "board_status"}]},
                {"title": "Sensor", "widgets": [{
                    "kind": "summary", "data_type": DATA_TYPE,
                    "items": [
                        {"label": "Temperature", "index": 0,
                         "formatter": {"precision": 1, "suffix": " °C"}},
                        {"label": "Pressure", "index": 1,
                         "formatter": {"precision": 0, "suffix": " kPa"}},
                    ],
                }]},
            ],
        }],
    },
}

# No sign-in: every visitor may view data and send commands.
SESSION = {
    "authenticated": True,
    "anonymous": False,
    "username": "operator",
    "roles": [],
    "permissions": {"view_data": True, "send_commands": True},
    "allowed_commands": [],
    "station_name": "Example Station",
}

started_ms = int(time.time() * 1000)
packets = 0


def now_ms():
    return int(time.time() * 1000)


def sample_row():
    t = time.time()
    return {"timestamp_ms": now_ms(), "data_type": DATA_TYPE, "sender_id": SENDER,
            "values": [20 + 5 * math.sin(t / 10), 101 + 3 * math.cos(t / 7)]}


def boards():
    return {"boards": [{"board": SENDER, "board_label": "Demo sensor", "sender_id": SENDER,
                        "seen": packets > 0, "packet_count": packets,
                        "last_seen_ms": now_ms() if packets else None,
                        "age_ms": 0 if packets else None}]}


def action_policy():
    return {"key_enabled": True, "software_buttons_enabled": True, "controls": [
        {"cmd": "Abort", "enabled": True, "blink": "none", "actuated": None},
        {"cmd": "Ping", "enabled": True, "blink": "none", "actuated": None},
    ]}


def json_route(body):
    async def handler(_request):
        return web.json_response(body() if callable(body) else body)
    return handler


async def websocket(request):
    global packets
    ws = web.WebSocketResponse(heartbeat=10)
    await ws.prepare(request)
    print("UI connected", request.remote)

    async def push():
        global packets
        await ws.send_json({"ty": "FlightState", "data": {"state": "Idle"}})
        await ws.send_json({"ty": "ActionPolicy", "data": action_policy()})
        tick = 0
        while not ws.closed:
            packets += 1
            await ws.send_json({"ty": "TelemetryBatch", "data": [sample_row()]})
            if tick % 10 == 0:  # every 2 s
                await ws.send_json({"ty": "BoardStatus", "data": boards()})
            tick += 1
            await asyncio.sleep(0.2)

    pusher = asyncio.create_task(push())
    try:
        async for msg in ws:
            if msg.type != WSMsgType.TEXT:
                continue
            cmd = json.loads(msg.data).get("cmd")
            print("command:", cmd)
            await ws.send_json({"ty": "Notification", "data": {
                "id": now_ms(), "timestamp_ms": now_ms(),
                "message": f"Received {cmd}", "persistent": False}})
    finally:
        pusher.cancel()
    return ws


def make_app(app_dir):
    app = web.Application()
    app.router.add_get("/api/auth/session", json_route(SESSION))
    app.router.add_get("/api/layout", json_route(LAYOUT))
    app.router.add_get("/api/recent", json_route([]))
    app.router.add_get("/api/alerts", json_route([]))
    app.router.add_get("/flightstate", json_route({"state": "Idle"}))
    app.router.add_get("/api/boards", json_route(boards))
    app.router.add_get("/api/action_policy", json_route(action_policy))
    app.router.add_get("/api/gps", json_route({"rocket": None}))
    app.router.add_get("/ws", websocket)
    if app_dir:
        root = Path(app_dir).resolve()
        index = root / "index.html"

        async def spa(request):
            # Real files (wasm, js, css) as they are; app routes get index.html.
            path = (root / request.match_info["tail"]).resolve()
            if path.is_relative_to(root) and path.is_file():
                return web.FileResponse(path)
            return web.FileResponse(index)
        app.router.add_get("/{tail:.*}", spa)
    return app


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--port", type=int, default=8080)
    parser.add_argument("--app", help="the web build's dist/public folder (optional)")
    args = parser.parse_args()
    web.run_app(make_app(args.app), port=args.port)
