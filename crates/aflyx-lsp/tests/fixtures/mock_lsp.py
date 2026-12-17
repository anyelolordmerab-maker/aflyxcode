#!/usr/bin/env python3
"""Minimal real stdio LSP server used by aflyx-lsp integration tests."""
import json
import sys

documents = {}
handshake_ok = False


def read_message():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        try:
            key, value = line.decode("utf-8").split(":", 1)
        except ValueError:
            continue
        headers[key.strip().lower()] = value.strip()
    length = int(headers.get("content-length", "0"))
    if length <= 0:
        return None
    body = sys.stdin.buffer.read(length)
    return json.loads(body.decode("utf-8"))


def write_message(message):
    body = json.dumps(message).encode("utf-8")
    sys.stdout.buffer.write(b"Content-Length: " + str(len(body)).encode("ascii") + b"\r\n\r\n")
    sys.stdout.buffer.write(body)
    sys.stdout.buffer.flush()


def publish(uri, text):
    lines = text.splitlines()
    diagnostics = []
    for index, line in enumerate(lines):
        if "BROKEN" in line:
            diagnostics.append({
                "range": {
                    "start": {"line": index, "character": 0},
                    "end": {"line": index, "character": 6},
                },
                "severity": 1,
                "source": "mock-lsp",
                "message": "mock broken token",
            })
    write_message({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {"uri": uri, "diagnostics": diagnostics},
    })


def position(params):
    pos = params.get("position", {}) if isinstance(params, dict) else {}
    return int(pos.get("line", 0)), int(pos.get("character", 0))


def main():
    global handshake_ok
    while True:
        message = read_message()
        if message is None:
            break
        method = message.get("method")
        msg_id = message.get("id")
        params = message.get("params") or {}
        if method is None:
            if msg_id == 900 and message.get("result") == [None]:
                handshake_ok = True
            continue
        if method == "initialize":
            # Verify the client answers server->client requests from the reader thread even
            # while the initialize request is still pending.
            write_message({
                "jsonrpc": "2.0",
                "id": 900,
                "method": "workspace/configuration",
                "params": {"items": [{}]},
            })
            while True:
                reply = read_message()
                if reply is None:
                    return
                if reply.get("id") == 900:
                    handshake_ok = reply.get("result") == [None]
                    break
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": {
                    "capabilities": {
                        "textDocumentSync": 1,
                        "hoverProvider": True,
                        "definitionProvider": True,
                        "declarationProvider": True,
                        "typeDefinitionProvider": True,
                        "implementationProvider": True,
                        "referencesProvider": True,
                        "documentSymbolProvider": True,
                        "workspaceSymbolProvider": True,
                        "renameProvider": {"prepareProvider": True},
                        "codeActionProvider": True,
                        "documentFormattingProvider": True,
                        "completionProvider": {"triggerCharacters": ["."]},
                    },
                    "serverInfo": {"name": "mock-lsp", "version": "1.0"},
                },
            })
        elif method == "initialized":
            pass
        elif method == "textDocument/didOpen":
            doc = params.get("textDocument", {})
            documents[doc.get("uri", "")] = doc.get("text", "")
            publish(doc.get("uri", ""), doc.get("text", ""))
        elif method == "textDocument/didChange":
            uri = params.get("textDocument", {}).get("uri", "")
            changes = params.get("contentChanges") or []
            text = changes[-1].get("text", "") if changes else ""
            documents[uri] = text
            publish(uri, text)
        elif method == "shutdown":
            write_message({"jsonrpc": "2.0", "id": msg_id, "result": None})
        elif method == "exit":
            break
        elif method == "textDocument/hover":
            uri = params.get("textDocument", {}).get("uri", "")
            line, char = position(params)
            if "CRASH" in documents.get(uri, ""):
                sys.exit(1)
            marker = "SERVER-REQUEST-OK" if handshake_ok else "SERVER-REQUEST-MISSING"
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": {
                    "contents": {
                        "kind": "markdown",
                        "value": "Mock hover %s at %d:%d" % (marker, line, char),
                    }
                },
            })
        elif method in ("textDocument/definition", "textDocument/declaration", "textDocument/typeDefinition", "textDocument/implementation"):
            uri = params.get("textDocument", {}).get("uri", "")
            line, _char = position(params)
            target = max(0, line - 1)
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": [{
                    "uri": uri,
                    "range": {
                        "start": {"line": target, "character": 0},
                        "end": {"line": target, "character": 5},
                    },
                }],
            })
        elif method == "textDocument/references":
            uri = params.get("textDocument", {}).get("uri", "")
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": [
                    {"uri": uri, "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 4}}},
                    {"uri": uri, "range": {"start": {"line": 1, "character": 0}, "end": {"line": 1, "character": 4}}},
                ],
            })
        elif method == "textDocument/documentSymbol":
            uri = params.get("textDocument", {}).get("uri", "")
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": [{
                    "name": "mock_fn",
                    "kind": 12,
                    "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 4}},
                    "selectionRange": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 4}},
                }],
            })
        elif method == "workspace/symbol":
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": [{
                    "name": params.get("query") or "mock",
                    "kind": 12,
                    "location": {"uri": "file:///tmp/mock", "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}},
                }],
            })
        elif method == "textDocument/rename":
            uri = params.get("textDocument", {}).get("uri", "")
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": {
                    "changes": {
                        uri: [{
                            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 4}},
                            "newText": params.get("newName", ""),
                        }]
                    }
                },
            })
        elif method == "textDocument/prepareRename":
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 4}},
            })
        elif method == "textDocument/codeAction":
            uri = params.get("textDocument", {}).get("uri", "")
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": [{
                    "title": "Mock quickfix",
                    "kind": "quickfix",
                    "edit": {"changes": {uri: [{"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}, "newText": "FIX"}]}},
                }],
            })
        elif method == "textDocument/formatting":
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": [{
                    "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}},
                    "newText": "OK",
                }],
            })
        elif method == "textDocument/completion":
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "result": {"isIncomplete": False, "items": [{"label": "mockItem", "kind": 3}]},
            })
        elif msg_id is not None:
            write_message({
                "jsonrpc": "2.0",
                "id": msg_id,
                "error": {"code": -32601, "message": "method not found: %s" % method},
            })


if __name__ == "__main__":
    main()
