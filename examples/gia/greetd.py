import json, os, socket, struct, sys

folder = sys.argv[1]
path = os.path.join(folder, "greetd.sock")
door = socket.socket(socket.AF_UNIX)
door.bind(path)
door.listen()
log = open(os.path.join(folder, "greetd.txt"), "a", buffering=1)


def read(line):
    size = line.recv(4, socket.MSG_WAITALL)
    return json.loads(line.recv(struct.unpack("=I", size)[0], socket.MSG_WAITALL)) if size else None


def say(line, **reply):
    body = json.dumps(reply).encode()
    line.sendall(struct.pack("=I", len(body)) + body)


wrong = 0
busy = False
while True:
    line, _ = door.accept()
    while order := read(line):
        kind = order["type"]
        if kind == "cancel_session":
            busy = False
            say(line, type="success")
        elif kind == "create_session" and busy:
            say(line, type="error", error_type="error", description="a session is already being configured")
        elif kind == "create_session":
            busy = True
            print("tạo", order["username"], file=log)
            if wrong >= 2:
                say(line, type="auth_message", auth_message_type="error", auth_message="The account is locked due to 3 failed logins.")
            else:
                say(line, type="auth_message", auth_message_type="secret", auth_message="Password: ")
        elif kind == "post_auth_message_response":
            if "response" not in order:
                say(line, type="error", error_type="auth_error", description="AUTH_ERR")
            elif order["response"] == "mo-cua":
                say(line, type="success")
            else:
                wrong += 1
                print("sai", file=log)
                say(line, type="error", error_type="auth_error", description="AUTH_ERR")
        elif kind == "start_session":
            print("vào", *order["cmd"], *order["env"], file=log)
            say(line, type="success")
