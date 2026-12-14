#!/usr/bin/env python3
"""Servidor HTTP de teste com suporte a Range. Uso: server.py <pasta> <porta>
O prefixo /norange/ serve o mesmo arquivo ignorando o Range (simula servidor sem resume)."""
import os, sys, urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ROOT = os.path.abspath(sys.argv[1])

class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        path = urllib.parse.unquote(urllib.parse.urlparse(self.path).path)
        ignore = path.startswith('/norange/')
        if ignore: path = path[len('/norange'):]
        full = os.path.abspath(os.path.join(ROOT, path.lstrip('/')))
        if not full.startswith(ROOT) or not os.path.isfile(full):
            self.send_response(404); self.send_header('Content-Length', '0'); self.end_headers(); return
        data = open(full, 'rb').read()
        rng = self.headers.get('Range')
        start = 0
        if rng and not ignore and rng.startswith('bytes='):
            start = int(rng[6:].split('-')[0])
            if start >= len(data):
                self.send_response(416); self.send_header('Content-Length', '0'); self.end_headers(); return
            self.send_response(206)
            self.send_header('Content-Range', f'bytes {start}-{len(data)-1}/{len(data)}')
        else:
            self.send_response(200)
        self.send_header('Content-Length', str(len(data) - start))
        self.end_headers()
        self.wfile.write(data[start:])

ThreadingHTTPServer(('127.0.0.1', int(sys.argv[2])), H).serve_forever()
