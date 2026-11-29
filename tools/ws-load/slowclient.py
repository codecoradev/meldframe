#!/usr/bin/env python3
# A live subscriber that stops reading: tiny receive buffer, handshake read, then silence (optionally still pings).
# usage: WSLOAD_TOKEN=... slowclient.py PORT SRC_IP FILE PING(0|1) READ_AGAIN_AFTER_S   (the token goes through the environment, not argv)
# prints one JSON line when done: local port first (line 1), result (line 2)
import socket, sys, time, json, os, struct
port, ip, file, ping, resume = int(sys.argv[1]), sys.argv[2], sys.argv[3], int(sys.argv[4]), float(sys.argv[5])
tok = os.environ['WSLOAD_TOKEN']
s = socket.socket()
s.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 2048)
s.settimeout(10)                           # a stalled or refusing server must not hang the client
def fail(why):
    print(json.dumps({'localPort': s.getsockname()[1] if s.fileno() >= 0 else 0, 'status': 'none', 'error': why}), flush=True)
    sys.exit(2)
try:
    s.bind((ip, 0)); s.connect(('127.0.0.1', port))
except OSError as e:
    fail(f'connect: {e}')
key = __import__('base64').b64encode(os.urandom(16)).decode()
s.sendall(f"GET /v1/live/{file}?after=0 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nAuthorization: Bearer {tok}\r\n\r\n".encode())
head = b''
try:
    while b'\r\n\r\n' not in head:
        d = s.recv(1024)
        if not d: fail('the server closed the connection before a full response header (a cap, for example)')
        head += d
except OSError as e:                       # includes socket.timeout
    fail(f'handshake: {e}')
print(json.dumps({'localPort': s.getsockname()[1], 'status': head.split(b' ')[1].decode(), 'rcvbuf': s.getsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF)}), flush=True)
def ping_frame():
    p = b'{"type":"ping"}'; m = os.urandom(4)
    return bytes([0x81, 0x80 | len(p)]) + m + bytes(b ^ m[i & 3] for i, b in enumerate(p))
t0 = time.time(); last = 0
while time.time() - t0 < resume:           # not reading
    if ping and time.time() - last > 15:
        try: s.sendall(ping_frame())
        except Exception: pass
        last = time.time()
    time.sleep(0.2)
# read what is left
s.settimeout(5); data = head.split(b'\r\n\r\n', 1)[1]; eof = None; t1 = time.time()
try:
    while True:
        d = s.recv(65536)
        if not d: eof = 'eof'; break
        data += d
except socket.timeout: eof = 'timeout-5s-connection-still-open'
except ConnectionResetError: eof = 'reset'
# parse frames
ops = {}; close = None; i = 0; n = 0
while i + 2 <= len(data):
    op = data[i] & 15; ln = data[i + 1] & 127; o = i + 2
    if ln == 126: ln = struct.unpack('>H', data[o:o + 2])[0]; o += 2
    elif ln == 127: ln = struct.unpack('>Q', data[o:o + 8])[0]; o += 8
    if o + ln > len(data): break
    ops[op] = ops.get(op, 0) + 1
    if op == 8: close = struct.unpack('>H', data[o:o + 2])[0] if ln >= 2 else 1005
    i = o + ln
print(json.dumps({'bytesAfterResume': len(data), 'framesByOpcode': ops, 'closeCode': close, 'end': eof, 'readSecs': round(time.time() - t1, 2)}), flush=True)
