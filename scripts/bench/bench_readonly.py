import argparse
import ctypes
import hashlib
import json
from pathlib import Path
import struct
import time
from jlink_runtime import find_jlink


class Probe:
    def __init__(self, serial, directory, jlink):
        self.dll = ctypes.CDLL(str(jlink / "JLink_x64.dll"))
        self.bind("JLINKARM_EMU_SelectByUSBSN", [ctypes.c_uint32], ctypes.c_int)
        self.bind("JLINKARM_Open", [], ctypes.c_char_p)
        self.bind("JLINKARM_Close", [], None)
        self.bind("JLINKARM_ExecCommand", [ctypes.c_char_p, ctypes.c_void_p, ctypes.c_int], ctypes.c_int)
        self.bind("JLINKARM_TIF_Select", [ctypes.c_int], ctypes.c_int)
        self.bind("JLINKARM_SetSpeed", [ctypes.c_uint32], None)
        self.bind("JLINKARM_Connect", [], ctypes.c_int)
        self.bind("JLINKARM_IsHalted", [], ctypes.c_int)
        self.bind("JLINKARM_ReadMemEx", [ctypes.c_uint32, ctypes.c_uint32, ctypes.c_void_p, ctypes.c_uint32], ctypes.c_int)
        if self.dll.JLINKARM_EMU_SelectByUSBSN(serial) < 0:
            raise RuntimeError("Probe selection failed")
        error = self.dll.JLINKARM_Open()
        if error:
            raise RuntimeError(error.decode(errors="replace"))
        try:
            self.command("Device = STM32H745II")
            if self.dll.JLINKARM_TIF_Select(1) < 0:
                raise RuntimeError("SWD selection failed")
            self.dll.JLINKARM_SetSpeed(4000)
            for command in ("SetRestartOnClose=1", "SetSkipDebugDeInit=1", "SetDbgPowerDownOnClose=0", "ForceAttachTarget=1", "InhibitConnectRetries=1", "SetAllowStopMode=0"):
                self.command(command)
            script = directory / "live_attach.JLinkScript"
            script.write_text('int InitTarget(void) { return 0; }\nint OnDisconnectTarget(void) { JLINK_ExecCommand("SetSkipDebugDeInit=1"); return 0; }\n')
            self.command(f'ScriptFile = "{script.resolve().as_posix()}"')
            if self.dll.JLINKARM_Connect() < 0:
                raise RuntimeError("Live attach failed")
            self.command("SetEnableMemCache = 0")
        except BaseException:
            self.close()
            raise

    def bind(self, name, args, result):
        function = getattr(self.dll, name)
        function.argtypes = args
        function.restype = result

    def command(self, command):
        output = ctypes.create_string_buffer(1024)
        result = self.dll.JLINKARM_ExecCommand(command.encode(), output, len(output))
        if result < 0:
            raise RuntimeError(f"{command}: {result}: {output.value!r}")

    def read(self, address, size):
        result = bytearray()
        for offset in range(0, size, 4096):
            count = min(4096, size - offset)
            buffer = ctypes.create_string_buffer(count)
            width = 4 if (address + offset) % 4 == 0 and count % 4 == 0 else 1
            actual = self.dll.JLINKARM_ReadMemEx(address + offset, count, buffer, width)
            if actual != count:
                raise RuntimeError(f"Read 0x{address+offset:08x}: {actual}/{count}")
            result.extend(buffer.raw)
        return bytes(result)

    def close(self):
        try:
            for command in ("Device = Cortex-M7", 'ScriptFile = ""', "SetSkipDebugDeInit=1", "SetDbgPowerDownOnClose=0"):
                self.command(command)
        finally:
            self.dll.JLINKARM_Close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--serial", type=int, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--backup", action="store_true")
    parser.add_argument("--jlink-directory", type=Path)
    args = parser.parse_args()
    jlink = find_jlink(args.jlink_directory)
    args.output.mkdir(parents=True, exist_ok=False)
    probe = Probe(args.serial, args.output, jlink)
    try:
        report = {"serial": args.serial, "halted": probe.dll.JLINKARM_IsHalted(), "regions": []}
        regions = [("identity", 0x2001FFC0, 64), ("mailbox", 0x38000100, 256), ("parameters_header", 0x38000800, 128), ("shared_mailbox", 0x38007100, 256), ("shared_parameters_header", 0x38007800, 128)]
        if args.backup:
            regions.append(("flash_before", 0x08000000, 0x200000))
        for name, address, size in regions:
            data = probe.read(address, size)
            (args.output / f"{name}.bin").write_bytes(data)
            item = {"name": name, "address": hex(address), "bytes": size, "sha256": hashlib.sha256(data).hexdigest(), "first_words": [hex(word) for word in struct.unpack("<8I", data[:32])]}
            if name == "flash_before":
                verified = probe.read(address, size)
                if verified != data:
                    raise RuntimeError("Flash backup did not match second read")
                item["verified_twice"] = True
            report["regions"].append(item)
        time.sleep(0.05)
        (args.output / "mailbox_second.bin").write_bytes(probe.read(0x38000100, 256))
        (args.output / "report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps(report, indent=2))
    finally:
        probe.close()


if __name__ == "__main__":
    main()
