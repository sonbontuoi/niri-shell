import json, os, re, socket, subprocess, sys, threading

here, log, kdl, away = sys.argv[1:5]
upstream = sys.argv[5] if len(sys.argv) > 5 else None


def sway(*words):
    return subprocess.run(["swaymsg", *words], capture_output=True, text=True).stdout


def shape(name, on, x, y, width, height):
    logical = {"x": x, "y": y, "width": width, "height": height, "scale": 1.0, "transform": "Normal"}
    mode = {"width": width, "height": height, "refresh_rate": 60000, "is_preferred": True}
    return {"name": name, "make": "Gia", "model": "Man gia", "serial": None, "physical_size": None, "modes": [mode],
            "current_mode": 0 if on else None, "is_custom_mode": False, "vrr_supported": False, "vrr_enabled": False,
            "logical": logical if on else None}


def outputs():
    if upstream:
        return {n: shape(n, on, x, 0, 1920, 1080) for n, on, x in [("DP-1", True, 1920), ("HDMI-A-1", True, 0)]}
    gone = open(away).read().split() if os.path.exists(away) else []
    found = {}
    for o in json.loads(sway("-r", "-t", "get_outputs")):
        if o["name"] not in gone:
            r = o["rect"]
            found[o["name"]] = shape(o["name"], o["active"], r["x"], r["y"], 1000, 700)
    return found


def reload():
    if not os.path.exists(kdl):
        return
    text = open(kdl).read()
    for name, body in re.findall(r'output "([^"]+)" \{\n(.*?)\n\}', text, re.S):
        if body.strip() == "off":
            sway("output", name, "disable")
        else:
            x, y = re.search(r"position x=(-?\d+) y=(-?\d+)", body).groups()
            sway("output", name, "enable", "position", x, y)


def workspace(id, output, focused):
    return {"id": id, "idx": 1, "name": None, "output": output, "is_urgent": False, "is_active": True,
            "is_focused": focused, "active_window_id": None}


START = [
    {"WorkspacesChanged": {"workspaces": [workspace(1, "HEADLESS-1", True), workspace(2, "HEADLESS-2", False)]}},
    {"WindowsChanged": {"windows": [{"id": 11, "title": "a", "app_id": "a", "pid": 1, "workspace_id": 2,
                                     "is_focused": False, "is_floating": True, "is_urgent": False}]}},
]


def forward(line, client):
    up = socket.socket(socket.AF_UNIX)
    up.connect(upstream)
    up.sendall(line)
    while data := up.recv(65536):
        client.sendall(data)


def serve(client):
    line = client.makefile("rb").readline()
    request = json.loads(line)
    if isinstance(request, dict):
        with open(log, "a") as file:
            file.write(json.dumps(request) + "\n")
    if request == "Outputs":
        client.sendall(json.dumps({"Ok": {"Outputs": outputs()}}).encode() + b"\n")
    elif upstream:
        forward(line, client)
    elif request == "EventStream":
        client.sendall(b'{"Ok":"Handled"}\n' + b"".join(json.dumps(e).encode() + b"\n" for e in START))
        client.recv(1)
    elif request == "Version":
        client.sendall(b'{"Ok":{"Version":"26.12"}}\n')
    else:
        client.sendall(b'{"Ok":"Handled"}\n')
        if "LoadConfigFile" in request.get("Action", {}):
            reload()
        elif "Output" in request:
            sway("output", request["Output"]["output"], "enable" if request["Output"]["action"] == "On" else "disable")
    client.close()


server = socket.socket(socket.AF_UNIX)
server.bind(here)
server.listen()
while True:
    threading.Thread(target=serve, args=(server.accept()[0],), daemon=True).start()
