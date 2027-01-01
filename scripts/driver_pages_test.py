"""Follows the page of each driver in apps/docs/content/docs/drivers/catalog as a reader would: makes a project,
runs the `auris add` of the page, puts its wiring into the board file and its program into src/main.rs, then
checks and builds for the ESP32. Then does the same with the README of each kind of `auris driver new`, after the tests of
the new driver. Never touches a board. Names of pages or kinds as arguments choose some of them.
Run it after scripts/env.sh, with target/project-tools/debug/auris built."""
import os, pathlib, re, subprocess, sys, tempfile

repo = pathlib.Path(__file__).resolve().parent.parent
pages = repo / "apps/docs/content/docs/drivers/catalog"
names = sorted(page.stem for page in pages.glob("*.md") if page.stem != "index")
# Also a name whose type would be that of a trait, and one with several words.
kinds = {"light": "acme-light", "light-sensor": "acme-opt3001", "i2c": "acme-soil-probe", "c": "acme-lumen",
         "dimmable-light": "acme-dim", "spi": "acme-max6675"}
env = {
    **os.environ,
    "AURIS": str(repo),
    "PATH": f"{repo}/target/project-tools/debug:{os.environ['PATH']}",
    # The same folder each time, so only the program itself is compiled again.
    "CARGO_TARGET_DIR": str(repo / "target/driver-pages"),
}


def run(command, folder):
    done = subprocess.run(["bash", "-c", command], cwd=folder, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    return done.returncode, done.stdout


def follow(name, folder):
    """What went wrong, or nothing."""
    text = (pages / f"{name}.md").read_text()
    blocks = re.findall(r"^```(\w+)\n(.*?)^```$", text, re.M | re.S)
    adds = [code for kind, code in blocks if kind == "bash" and code.startswith("auris add ")]
    # A page takes the driver from the release on GitHub. This takes the same one from here.
    places = [f"{place}/{name}" for place in ("drivers", "examples/packages") if (repo / place / name).is_dir()]
    adds = [re.sub(r"--git \S+ --tag \S+", f"--path $AURIS/{places[0]}", add) for add in adds]
    wiring = [code for kind, code in blocks if kind == "toml"]
    programs = [code for kind, code in blocks if kind == "rust" and code.startswith("#![no_std]")]
    if len(wiring) != 1 or len(programs) != 1:
        return "it needs one block for the board file and one whole program"
    return build(folder, adds, f"auris-{name}", wiring[0], programs[0])


def start(kind, folder):
    """As `follow`, for a new driver of this kind."""
    name = kinds[kind]
    # A computer that was set up earlier has this compiler only as `esp`. Plain Cargo does not find it there by itself.
    cargo = "RUSTUP_TOOLCHAIN=$ESP cargo"
    for command, where in [
        (f"auris driver new {name} --kind {kind} --os-path $AURIS", folder),
        (f"{cargo} fmt --check", folder / name),
        ("auris driver test", folder / name / "src"),
        (f"{cargo} clippy --all-targets -- -D warnings", folder / name),
    ]:
        code, output = run(command, where)
        if code or re.search(r"^warning", output, re.M):
            return f"{command}:\n{output}"
    text = (folder / name / "README.md").read_text()
    wiring, usage = (re.search(rf"^```{kind}\n(.*?)^```$", text, re.M | re.S)[1] for kind in ("toml", "rust"))
    add = f"auris add {name} --path ../{name} --allow-build-scripts"
    program = """#![no_std]
#![no_main]
use auris::ThreadCx;
auris::board!();
#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    #[allow(unused_mut)]
    let mut board = board::Board::take().expect("only this thread takes the board");
""" + usage + """    loop {
        cx.sleep(auris::Duration::from_millis(1000));
    }
}
"""
    return build(folder, [add], name, wiring, program)


def build(folder, adds, package, wiring, program):
    code, output = run("auris new device --profile micro --board esp32-devkit-v1 --os-path $AURIS", folder)
    if code:
        return output
    project = folder / "device"
    # A package that runs code on this computer has two: the first asks, and here nobody answers.
    for add in adds:
        code, output = run(add, project)
    if adds and (code or run(f"grep {package} Cargo.toml", project)[0]):
        return output
    with open(project / "boards/esp32-devkit-v1.toml", "a") as board:
        board.write("\n" + wiring)
    (project / "src/main.rs").write_text(program)
    for command in "auris board check", "auris build":
        code, output = run(command, project)
        if code or re.search(r"^warning", output, re.M):
            return f"{command}:\n{output}"


failed = 0
jobs = [(name, follow) for name in names] + [(kind, start) for kind in kinds]
for name, job in jobs:
    if sys.argv[1:] and name not in sys.argv[1:]:
        continue
    with tempfile.TemporaryDirectory() as folder:
        problem = job(name, pathlib.Path(folder))
    print(f"{'FAILED' if problem else 'ok    '} {name}", flush=True)
    if problem:
        print(problem)
        failed += 1
sys.exit(1 if failed else 0)
