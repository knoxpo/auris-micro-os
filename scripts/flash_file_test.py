"""Tests that flash_file.sh names a command that fails without a word. Needs no compiled program."""
import os, re, subprocess, tempfile

here = os.path.dirname(os.path.abspath(__file__))
version = re.search(r"^ESPFLASH_VERSION=(.+)$", open(f"{here}/versions.env").read(), re.M)[1]
with tempfile.TemporaryDirectory() as work:
    # env.sh puts this folder before all others, so it can hold a stand-in for cargo too.
    tools = f"{work}/tools/espflash-{version}"
    os.makedirs(tools)
    for cargo, code, named in [("kill -9 $$", 137, "of_layout header_kib"),
                               ("echo header_kib 4096", 9, "espflash save-image")]:
        for name, line in [("cargo", cargo), ("espflash", "exit 9")]:
            with open(f"{tools}/{name}", "w") as file:
                file.write(f"#!/bin/bash\n{line}\n")
            os.chmod(file.name, 0o755)
        run = subprocess.run([f"{here}/flash_file.sh", "start", "program", "0.0.1", f"{work}/out"],
                             env={**os.environ, "HOME": work, "AURIS_HOME": work},
                             capture_output=True, text=True)
        assert run.returncode == code, run
        assert f"flash_file.sh: this failed with {code}: " in run.stderr and named in run.stderr, run
print("flash file tests passed")
