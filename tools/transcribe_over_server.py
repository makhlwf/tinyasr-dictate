#!/usr/bin/env python3
"""Transcribe a WAV through the app's own OpenAI-compatible server, and read the answer.

This is the desktop's answer to the phone's microphone proof: a runner has no microphone, but it
does have a file, and the server is the part of the app other programs talk to. If the server
answers with text, then the engine loaded the model, read the audio and produced words on this
machine - which is the whole audio path, without a recording device anywhere.

Usage: transcribe_over_server.py <wav> [port] [--wait seconds]
"""
import json
import sys
import time
import urllib.error
import urllib.request

BOUNDARY = "----tinyasr-dictate-boundary"


def wait_for_server(port: int, seconds: float) -> bool:
    deadline = time.time() + seconds
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=5) as reply:
                body = reply.read().decode("utf-8", "replace")
                print(f"GET /health -> {reply.status} {body}")
                return True
        except (urllib.error.URLError, ConnectionError, OSError):
            time.sleep(1)
    return False


def multipart(wav: bytes, filename: str, language: str) -> bytes:
    parts = []
    for name, value in (("language", language), ("response_format", "json")):
        parts.append(
            f"--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        )
    parts.append(
        f"--{BOUNDARY}\r\n"
        f"Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n"
        f"Content-Type: audio/wav\r\n\r\n"
    )
    head = "".join(parts).encode("utf-8")
    return head + wav + f"\r\n--{BOUNDARY}--\r\n".encode("utf-8")


def main(argv: list[str]) -> int:
    # The transcript can carry bidi isolates, which TalkBack and NVDA use, and any script at all.
    # A Windows console defaults to cp1252 and raises instead of printing what the engine heard,
    # which turns a working transcription into a failed job.
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="backslashreplace")
    except Exception:
        pass

    if not argv:
        print("usage: transcribe_over_server.py <wav> [port] [--wait seconds]")
        return 2
    wav_path = argv[0]
    port = int(argv[1]) if len(argv) > 1 and not argv[1].startswith("--") else 8765
    wait = float(argv[argv.index("--wait") + 1]) if "--wait" in argv else 90.0

    with open(wav_path, "rb") as handle:
        wav = handle.read()
    print(f"{wav_path}: {len(wav)} bytes")

    if not wait_for_server(port, wait):
        print(f"FAILED: the server never answered on 127.0.0.1:{port} within {wait:.0f} seconds")
        return 1

    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/v1/models", timeout=10) as reply:
            print(f"GET /v1/models -> {reply.status} {reply.read().decode('utf-8', 'replace')}")
    except urllib.error.URLError as error:
        print(f"GET /v1/models failed: {error}")

    request = urllib.request.Request(
        f"http://127.0.0.1:{port}/v1/audio/transcriptions",
        data=multipart(wav, "hello-16k.wav", "en"),
        headers={"Content-Type": f"multipart/form-data; boundary={BOUNDARY}"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=300) as reply:
            status = reply.status
            body = reply.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as error:
        status = error.code
        body = error.read().decode("utf-8", "replace")
    except urllib.error.URLError as error:
        print(f"FAILED: the transcription request could not be made: {error}")
        return 1

    print(f"POST /v1/audio/transcriptions -> {status}")
    print(f"body: {body}")
    if status != 200:
        print(f"FAILED: the server answered {status} instead of 200")
        return 1
    try:
        text = json.loads(body).get("text", "")
    except json.JSONDecodeError:
        print("FAILED: the answer is not JSON")
        return 1
    if not isinstance(text, str):
        print("FAILED: the answer has no text field")
        return 1
    if not text.strip():
        print("FAILED: the server answered with an empty transcript from a clip of speech")
        return 1
    print(f"the server heard: {text!r}")
    print("The model loaded, the audio was decoded and words came back, on this machine.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
