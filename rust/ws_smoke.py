import asyncio, base64, json
import websockets

async def main():
    async with websockets.connect("ws://127.0.0.1:8106/v1/realtime") as ws:
        await ws.send(json.dumps({"type": "session.update", "session": {
            "audio": {"input": {"format": {"rate": 24000},
                                "transcription": {"model": "whisper-1"}}}}}))
        print("update:", await ws.recv())
        await ws.send(json.dumps({"type": "input_audio_buffer.append",
                                  "audio": base64.b64encode(b"\x00\x00" * 2400).decode()}))
        await ws.send(json.dumps({"type": "input_audio_buffer.commit"}))
        print("committed:", await ws.recv())
        print("result:", await ws.recv())
        await ws.send(json.dumps({"type": "session.finish"}))
        print("finish:", await ws.recv())

asyncio.run(main())
