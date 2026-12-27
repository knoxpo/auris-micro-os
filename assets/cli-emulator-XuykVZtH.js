import{r as e}from"./rolldown-runtime-BLXQ4ufn.js";import{t}from"./react-DFmRXFOZ.js";import{t as n}from"./jsx-runtime-DsDUoChv.js";var r=e(t(),1),i={commit:`709d2ba`,version:`auris 0.0.0 (built from source, not a release)`,overview:`The command line of Auris Micro OS. Alone, in a terminal, it shows a list to choose from.

usage: auris <command> [options]

  new         Create a project
  build       Compile and check the program, without a board
  flash       Build, write it to the board, and restart the board
  monitor     Restart the board and show its output
  setup       Install the compiler and tools for the ESP32
  doctor      Check this computer and this project
  completion  Print the script that completes with the Tab key
  help        Show every command, or explain one

All commands:
  --json      print the result as JSON, and never ask. \`monitor\` prints one JSON object
              per line of output, and one at the end
  --no-input  never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal
  --help      explain a command. Also -h
  --version   print the version. Also -V

\`auris <command> --help\` explains one command.

exit codes: 0 success, 1 failed, 2 wrong usage, 3 the board was not found or does not answer,
4 a budget is exceeded, 130 a question was cancelled`,start:[[`new`,`Create a project`],[`build`,`Compile and check the program, without a board`],[`flash`,`Build, write it to the board, and restart the board`],[`monitor`,`Restart the board and show its output`],[`setup`,`Install the compiler and tools for the ESP32`],[`doctor`,`Check this computer and this project`],[`completion`,`Print the script that completes with the Tab key`],[`help`,`Show every command, or explain one`],[`--version`,`print the version. Also -V`],[`--help`,`explain a command. Also -h`]],commands:[[`new`,`Create a project`],[`build`,`Compile and check the program, without a board`],[`flash`,`Build, write it to the board, and restart the board`],[`monitor`,`Restart the board and show its output`],[`setup`,`Install the compiler and tools for the ESP32`],[`doctor`,`Check this computer and this project`],[`completion`,`Print the script that completes with the Tab key`],[`help`,`Show every command, or explain one`]],help:{new:`Creates a project in a folder called <name>. In a terminal, it asks for what is missing.

usage: auris new <name> [options]

  --profile <ID>   flash budget: micro. The other profiles are planned
  --target <ID>    chip or module, such as esp32-wroom-32
  --board <ID>     known board, such as esp32-devkit-v1. Selects the target as well
  --os-path <DIR>  the copy of the Auris repository that this command was built from.
                   Needed, because this command is not a release
  --json           print the result as JSON, and never ask. \`monitor\` prints one JSON object
                   per line of output, and one at the end
  --no-input       never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal
  --help           explain a command. Also -h

example: auris new device --profile micro --board esp32-devkit-v1 --os-path ../auris-micro-os`,build:`Compiles the project in the current folder and its bootloader, checks them, and writes
target/auris/flash.bin, which holds the first 1 MiB of flash. It reports how much flash and
memory they take, what is in the program and why, and also writes that to
target/auris/report.json.

usage: auris build [options]

  --locked    fail if Cargo.lock would change. For automatic builds
  --json      print the result as JSON, and never ask. \`monitor\` prints one JSON object
              per line of output, and one at the end
  --no-input  never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal
  --help      explain a command. Also -h

example: auris build --locked`,flash:`Builds, writes the program and the bootloader to the board, and restarts it. Calibration,
factory data and settings on the board stay.

usage: auris flash [options]

  --port <PORT>   the board's serial port. Without it, AURIS_PORT or the only USB adapter
  --no-build      write the result of the last build
  --dry-run       show what would be written and what stays. Does not open the port
  --monitor       show the output afterwards. Takes --seconds, --until, --screen and --save too
  --screen        full screen, to scroll back, search, pause and restart. Shows its keys with ?
                  Plain output if nobody can press a key, or in a small window
  --save <FILE>   write the output to a new file too, without colours and control characters
  --seconds <N>   stop after this time
  --until <TEXT>  stop when the output contains this text. Fails if it never does
  --locked        fail if Cargo.lock would change. For automatic builds
  --json          print the result as JSON, and never ask. \`monitor\` prints one JSON object
                  per line of output, and one at the end
  --no-input      never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal
  --help          explain a command. Also -h

example: auris flash --monitor`,monitor:`Restarts the board and shows its output until you press Ctrl-C. With --screen, it fills the
window, waits for a board that is unplugged, and connects again.

usage: auris monitor [options]

  --port <PORT>   the board's serial port. Without it, AURIS_PORT or the only USB adapter
  --screen        full screen, to scroll back, search, pause and restart. Shows its keys with ?
                  Plain output if nobody can press a key, or in a small window
  --save <FILE>   write the output to a new file too, without colours and control characters
  --no-reset      do not restart the board
  --seconds <N>   stop after this time
  --until <TEXT>  stop when the output contains this text. Fails if it never does
  --json          print the result as JSON, and never ask. \`monitor\` prints one JSON object
                  per line of output, and one at the end
  --no-input      never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal
  --help          explain a command. Also -h

example: auris monitor --until "hello, running for" --seconds 10`,setup:`Installs what \`build\` and \`flash\` need: Espressif's Rust compiler with its linker, and espflash.
Everything goes to your home folder, and no password is needed. It shows what is missing and
how big it is, and installs nothing without a yes. Safe to run again.

usage: auris setup [options]

  --yes       install without asking
  --dry-run   only show what would be installed
  --json      print the result as JSON, and never ask. \`monitor\` prints one JSON object
              per line of output, and one at the end
  --no-input  never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal
  --help      explain a command. Also -h

example: auris setup --dry-run`,doctor:`Checks the programs that Auris needs on this computer and, inside a project, its settings and
its Auris. Every problem comes with its fix. Changes nothing.

usage: auris doctor [options]

  --port <PORT>  check this board too, which restarts it. Without it, no port is opened
  --json         print the result as JSON, and never ask. \`monitor\` prints one JSON object
                 per line of output, and one at the end
  --no-input     never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal
  --help         explain a command. Also -h

example: auris doctor`,completion:`Prints the script that completes commands, options and ports with the Tab key, for bash, zsh,
fish or powershell. It works when \`auris\` is in PATH. Add this line to the file:

  ~/.bashrc    eval "$(auris completion bash)"
  ~/.zshrc     eval "$(auris completion zsh)"
  $PROFILE     auris completion powershell | Out-String | Invoke-Expression

For fish: auris completion fish > ~/.config/fish/completions/auris.fish

usage: auris completion <shell> [options]

  --json      print the result as JSON, and never ask. \`monitor\` prints one JSON object
              per line of output, and one at the end
  --no-input  never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal
  --help      explain a command. Also -h

example: auris completion zsh`,help:`Shows every command, or explains one of them.

usage: auris help <command> [options]

  --json      print the result as JSON, and never ask. \`monitor\` prints one JSON object
              per line of output, and one at the end
  --no-input  never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal
  --help      explain a command. Also -h

example: auris help flash`},options:{new:[{name:`--profile`,about:`flash budget: micro. The other profiles are planned`,value:`<ID>`},{name:`--target`,about:`chip or module, such as esp32-wroom-32`,value:`<ID>`},{name:`--board`,about:`known board, such as esp32-devkit-v1. Selects the target as well`,value:`<ID>`},{name:`--os-path`,about:`the copy of the Auris repository that this command was built from.`,value:`<DIR>`},{name:`--json`,about:"print the result as JSON, and never ask. `monitor` prints one JSON object",value:``},{name:`--no-input`,about:`never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal`,value:``},{name:`--help`,about:`explain a command. Also -h`,value:``}],build:[{name:`--locked`,about:`fail if Cargo.lock would change. For automatic builds`,value:``},{name:`--json`,about:"print the result as JSON, and never ask. `monitor` prints one JSON object",value:``},{name:`--no-input`,about:`never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal`,value:``},{name:`--help`,about:`explain a command. Also -h`,value:``}],flash:[{name:`--port`,about:`the board's serial port. Without it, AURIS_PORT or the only USB adapter`,value:`<PORT>`},{name:`--no-build`,about:`write the result of the last build`,value:``},{name:`--dry-run`,about:`show what would be written and what stays. Does not open the port`,value:``},{name:`--monitor`,about:`show the output afterwards. Takes --seconds, --until, --screen and --save too`,value:``},{name:`--screen`,about:`full screen, to scroll back, search, pause and restart. Shows its keys with ?`,value:``},{name:`--save`,about:`write the output to a new file too, without colours and control characters`,value:`<FILE>`},{name:`--seconds`,about:`stop after this time`,value:`<N>`},{name:`--until`,about:`stop when the output contains this text. Fails if it never does`,value:`<TEXT>`},{name:`--locked`,about:`fail if Cargo.lock would change. For automatic builds`,value:``},{name:`--json`,about:"print the result as JSON, and never ask. `monitor` prints one JSON object",value:``},{name:`--no-input`,about:`never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal`,value:``},{name:`--help`,about:`explain a command. Also -h`,value:``}],monitor:[{name:`--port`,about:`the board's serial port. Without it, AURIS_PORT or the only USB adapter`,value:`<PORT>`},{name:`--screen`,about:`full screen, to scroll back, search, pause and restart. Shows its keys with ?`,value:``},{name:`--save`,about:`write the output to a new file too, without colours and control characters`,value:`<FILE>`},{name:`--no-reset`,about:`do not restart the board`,value:``},{name:`--seconds`,about:`stop after this time`,value:`<N>`},{name:`--until`,about:`stop when the output contains this text. Fails if it never does`,value:`<TEXT>`},{name:`--json`,about:"print the result as JSON, and never ask. `monitor` prints one JSON object",value:``},{name:`--no-input`,about:`never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal`,value:``},{name:`--help`,about:`explain a command. Also -h`,value:``}],setup:[{name:`--yes`,about:`install without asking`,value:``},{name:`--dry-run`,about:`only show what would be installed`,value:``},{name:`--json`,about:"print the result as JSON, and never ask. `monitor` prints one JSON object",value:``},{name:`--no-input`,about:`never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal`,value:``},{name:`--help`,about:`explain a command. Also -h`,value:``}],doctor:[{name:`--port`,about:`check this board too, which restarts it. Without it, no port is opened`,value:`<PORT>`},{name:`--json`,about:"print the result as JSON, and never ask. `monitor` prints one JSON object",value:``},{name:`--no-input`,about:`never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal`,value:``},{name:`--help`,about:`explain a command. Also -h`,value:``}],completion:[{name:`--json`,about:"print the result as JSON, and never ask. `monitor` prints one JSON object",value:``},{name:`--no-input`,about:`never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal`,value:``},{name:`--help`,about:`explain a command. Also -h`,value:``}],help:[{name:`--json`,about:"print the result as JSON, and never ask. `monitor` prints one JSON object",value:``},{name:`--no-input`,about:`never ask. So do AURIS_NO_INPUT=1, CI=1, and a pipe in place of a terminal`,value:``},{name:`--help`,about:`explain a command. Also -h`,value:``}]},values:{"--profile":[[`micro`,`2 MiB of flash`]],"--board":[[`esp32-devkit-v1`,`ESP32 DevKit V1, with esp32-wroom-32`],[`esp32-bench`,`ESP32 test bench, with esp32-wroom-32`]],"--target":[[`esp32-wroom-32`,`another board with this module, no wiring yet`]]},shells:[[`bash`],[`zsh`],[`fish`],[`powershell`]],report:`Budgets                bytes     limit      left
  program              82128    720896    638768
  bootloader           22560     49152     26592
  main data RAM        15120    122880    107760
  upper data RAM           0     98768     98768
  instruction RAM      11988    130048    118060
  RTC memory             716      8192      7476
  42560 bytes of the program are headers and padding. New code and constants fill that first

Memory                  size    stacks      heap     other    unused
  main data RAM       131072    128240         0      2832         0
  upper data RAM       98768         0         0         0     98768
  instruction RAM     130048         0         0     11988    118060
  RTC memory            8192         0         0       716      7476

Stacks
   115952  main data RAM    main stack, which gets the rest
     4096  main data RAM    auris_runtime_esp32::interrupt::STACK
     4096  main data RAM    device::STACK
     2048  main data RAM    auris_kernel::thread::IDLE_STACK
     2048  main data RAM    auris_start_esp32::main::STACK

Largest in flash
     2680  main data RAM    auris_kernel::thread::KERNEL
     1840  flash            auris_start_esp32::main
     1614  flash            auris_start_esp32::end_trial
     1461  flash            core::unicode::unicode_data::cn_planes_0_3::OFFSETS
      929  instruction RAM  auris_kernel::thread::with::<core::result::Result<(auris_kernel::sched::ThreadId, bool)...
      852  instruction RAM  auris_interrupt_1
      832  flash            compiler_builtins::int::specialized_div_rem::u64_div_rem
      779  instruction RAM  auris_kernel_esp32::crash::on_panic
      779  flash            core::unicode::unicode_data::grapheme_extend::OFFSETS
      741  flash            <auris_crash::Record>::from_bytes

Largest in memory
     4096  main data RAM    auris_runtime_esp32::interrupt::STACK
     4096  main data RAM    device::STACK
     2680  main data RAM    auris_kernel::thread::KERNEL
     2048  main data RAM    auris_kernel::thread::IDLE_STACK
     2048  main data RAM    auris_start_esp32::main::STACK
      716  RTC memory       auris_kernel_esp32::crash::KEPT
      128  main data RAM    auris_runtime_esp32::interrupt::HANDLERS
        4  main data RAM    auris_runtime_esp32::fault::auris_fault_report::REPORTING
        4  main data RAM    auris_runtime_esp32::interrupt::IN_RAM
        4  main data RAM    auris_runtime_esp32::interrupt::SWITCH_TO

Packages        flash  data RAM  instruction RAM
  core                 17744         0             3985  Rust's own library
  auris-kernel          7278      4728             4404  for auris, auris-kernel-esp32, auris-start-esp32
  auris-chip-esp32      1260         0              590  for auris-kernel-esp32, auris-runtime-esp32, auris-start-esp32
  auris-crash           1225         0              209  for auris-kernel-esp32, auris-start-esp32
  auris-runtime-esp32    974      4236              195  for auris-kernel-esp32, auris-start-esp32
  auris-boot             819         0               33  for auris-chip-esp32, auris-crash, auris-kernel-esp32, auris-start-esp32
  auris-kernel-esp32     810         0              594  for auris-start-esp32
  compiler-builtins      456         0                0  Rust's own library
  auris-start-esp32      319      2048                0  for auris, with panic-handler
  device                 222      4096               66  the project
  without a package     8461  text, numbers beside code, assembly, closed libraries

Drivers in the board file
  none, because the board file has no devices

Optional code
  radio    left out, nothing asks for it
  ADC      left out, nothing asks for it
  update   left out, nothing asks for it
  battery  left out, nothing asks for it
  Compiled, but the linker kept nothing of them: auris, auris-adc-voltage, auris-gpio-button, auris-gpio-led, auris-mock-indicator, auris-vl53l0x, block-buffer, cfg-if, crypto-common, digest, embedded-hal, embedded-hal-async, hybrid-array, sha2, typenum`},a=`/dev/cu.usbserial-0001`,o=`Cancelled. Nothing was changed`,{commit:s}=i,c=`esp32-wroom-32`,l=i.values[`--board`].map(([e])=>e),u=[[`nano`,`32-256 KiB`],[`lite`,`512 KiB-1 MiB`],[`micro`,`2 MiB`],[`micro-plus`,`4-16 MiB`],[`edge`,`32 MiB or more`]],d=i.commands.map(([e])=>e),f=i.help,p=i.options,m=i.values,h=`  0x020000 to 0x100000  program and its record, slot A
  0x001000 to 0x012000  bootloader and empty slot choice
Kept
  0x000000 to 0x001000  reserved
  0x012000 to 0x020000  radio calibration and factory data
  0x100000 to end       slot B, settings, crash records and the rest`,g=`use auris::{Duration, Priority, Stack, Thread, ThreadCx, println};

static STACK: Stack<4096> = Stack::new();
static HELLO: Thread = Thread::new("hello", Priority::new(5), &STACK, hello);

auris::app!(HELLO);

fn hello(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    loop {
        println!("hello, running for {} s", next.as_micros() / 1_000_000);
        next += Duration::from_millis(1000);
        cx.sleep_until(next);
    }
}`;function _({project:e,board:t}){let n=l.includes(t??``);return{"Cargo.toml":`[package]\nname = "${e}"\nversion = "0.1.0"\nedition = "2024"`,"auris.toml":`schema = 1\n\n[app]\nprofile = "micro"\nboard = "boards/${t}.toml"`,[`boards/${t}.toml`]:`schema = 1\n\n[board]\nname = "${n?`ESP32 DevKit V1`:e}"\ntarget = "${c}"`,"src/main.rs":g}}var v=e=>`Auris bootloader 0.0.0\nslot A, version 0.1.0, Fallback${e?`\nlast crash: ${e}`:``}`,y=class extends Error{list;constructor(e,t){super(e),this.list=t}},b=(e,t=`out`)=>({text:e,kind:t});function x(e,t){let n=[Array.from({length:t.length+1},(e,t)=>t)];for(let r=1;r<=e.length;r++){n.push([r]);for(let i=1;i<=t.length;i++){let a=e[r-1]===t[i-1]?0:1,o=Math.min(n[r-1][i]+1,n[r][i-1]+1,n[r-1][i-1]+a);r>1&&i>1&&e[r-1]===t[i-2]&&e[r-2]===t[i-1]&&(o=Math.min(o,n[r-2][i-2]+1)),n[r].push(o)}}return n[e.length][t.length]}function S(e,t){let n=e.replace(/^-+/,``),r=Math.min(2,Math.floor(n.length/2)),[i]=t.map(e=>({name:e,far:x(n,e.replace(/^-+/,``))})).filter(({far:e})=>e<=r).sort((e,t)=>e.far-t.far);return i?` Did you mean ${i.name}?`:``}function C(e){if(d.includes(e))return e;throw new y(`there is no command ${e}.${S(e,d)} The commands are ${d.join(`, `)}. See auris --help`)}var w={new:`name`,completion:`shell`,help:`command`};function T(e,t){let n=new Map,r;for(let i=0;i<t.length;i++){let a=t[i];if(!a.startsWith(`-`)&&w[e]){if(r)throw new y(`\`${e}\` takes one ${w[e]}, but got ${r} and ${a}`);r=a;continue}let[o,s]=a.split(/=(.*)/s),c=p[e].find(e=>e.name===o);if(!c||s!==void 0&&!c.value)throw new y(`\`${e}\` does not take ${a}.${S(o,p[e].map(e=>e.name))} See auris ${e} --help`);let l=``;if(c.value){let e=t[i+1];if(s===void 0?e&&!e.startsWith(`-`)&&(l=t[++i]):l=s,!l)throw new y(`${o} needs a value`)}if(n.has(o)&&o!==`--locked`)throw new y(`${o} is there twice`);n.set(o,l)}return{given:n,word:r}}function E(e,t){if(!/^[a-z][a-z0-9_-]*$/.test(e))throw new y(`"${e}" cannot be a project name. Start with a letter from a to z, and use only a to z, 0 to 9, - and _`);if(e===`auris`)throw new y(`auris cannot be a project name, because the system itself has it. Choose another name, such as auris-app`);if([`test`,`build`,`core`,`std`,`loop`,`fn`,`examples`].includes(e))throw new y(`${e} cannot be a project name, because Rust, Cargo or Windows uses it. Choose another name, such as ${e}-app`);if(e===t.project||e===`auris-micro-os`)throw new y(`${e} exists already. Choose another name, or remove it first`)}function D(e){if(e===`micro`)return;let t=u.map(([e])=>e);throw t.includes(e)?new y(`the profile ${e} is planned and does not work yet. Use micro`):new y(`there is no profile ${e}. The profiles are ${t.join(`, `)}. Only micro works so far${S(e,t).replace(` `,`. `)}`)}function O(e,t){if(t&&!l.includes(t))throw new y(t===c?`${t} is a target, not a board. Use --target ${t} instead of --board`:`there is no board ${t}.${S(t,l)} The boards are: ${l.join(`, `)}`);if(e&&e!==c)throw new y(l.includes(e)?`${e} is a board, not a target. Use --board ${e} instead of --target`:`there is no target ${e}.${S(e,[c])} The targets are: ${c}`)}function k(e,t){let{given:n,word:r}=T(`new`,e);r&&E(r,t);let i=n.get(`--profile`);i&&D(i),O(n.get(`--target`),n.get(`--board`));let a=r&&i&&(n.has(`--target`)||n.has(`--board`))&&n.has(`--os-path`),o=(e,n)=>{let r=l.includes(n)?n:e,i=`auris new ${e} --profile micro ${l.includes(n)?`--board`:`--target`} ${n} --os-path ~/auris-micro-os`;return{shell:{...t,project:e,board:r,inside:!1},lines:[b(`Created ${e}\n  profile  micro\n  target   ${c}\n  board    boards/${r}.toml`,`box`),...a?[]:[b(`The same without questions:\n  ${i}`)],b(`Next:\n  cd ${e}\n  auris flash --monitor`)]}},s=e=>{let r=n.get(`--board`)??n.get(`--target`);return r?o(e,r):{shell:t,lines:[],question:{title:`Which board do you have?`,items:[...m[`--board`],...m[`--target`]].map(([e,t=``])=>({value:e,name:e,about:t})),answer:t=>o(e,t)}}},d=e=>{if(i)return s(e);let n={title:`How much flash may it take?`,items:u.map(([e,t])=>({value:e,name:e,about:`${t} of flash${e===`micro`?``:`, planned`}`})),first:2,answer:r=>{try{D(r)}catch(e){return{shell:t,lines:[b(e.message)],question:n}}return s(e)}};return{shell:t,lines:[],question:n}};return r?d(r):{shell:t,lines:[],question:{title:`What is the project called?`,placeholder:`device`,answer:e=>(E(e,t),d(e))}}}var A=(e,t=``)=>`ok       ${e.padEnd(17)} ${t}`.trimEnd(),j={program:81,seconds:[`13.90`,`11.19`]},M=(e,{program:t,seconds:n}=j)=>[b(`Step 1 of 3  the program`,`step`),b(`   Compiling ${e} v0.1.0 (~/${e})\n    Finished \`release\` profile [optimized + debuginfo] target(s) in ${n[0]}s`,`dim`),b(`Step 2 of 3  the bootloader`,`step`),b(`   Compiling auris-bootloader-esp32 v0.0.0\n    Finished \`release\` profile [optimized + debuginfo] target(s) in ${n[1]}s`,`dim`),b(`Step 3 of 3  checks and flash.bin`,`step`),b(`Built ${e} 0.1.0\n  profile     micro\n  target      ${c}\n  program     ${t} of 704 KiB\n  bootloader  23 of 48 KiB\n  for flash   target/auris/flash.bin`,`box`)];function N(e){let t=[[`flash and monitor`,`Build, write it to the board, and show its output`,`flash --monitor`],[`build`,`Compile and check the program, without a board`,`build`],[`monitor`,`Restart the board and show its output`,`monitor`],[`monitor --screen`,`The same on a full screen, to scroll, search and pause`,`monitor --screen`],[`doctor`,`Check this computer and this project`,`doctor`],[`setup`,`Install the compiler and tools for the ESP32`,`setup`],[`new`,`Create another project`,`new`],[`help`,`Show every command`,`help`]],n=[[`new`,`Create a project`,`new`],[`setup`,`Install the compiler and tools for the ESP32`,`setup`],[`doctor`,`Check this computer`,`doctor`],[`help`,`Show every command`,`help`]],r=[b(`Auris Micro OS ${i.version.replace(`auris `,``)}`)];return e.inside&&r.push(b(`Project ${e.project}, profile micro, boards/${e.board}.toml`)),{shell:e,lines:r,question:{title:`What do you want to do?`,items:(e.inside?t:n).map(([e,t,n])=>({value:n,name:e,about:t})),answer:t=>{let n=P(t.split(` `),e);return{...n,lines:[b(`$ auris ${t}`,`dim`),...n.lines]}}}}}function P(e,t){let[n,...r]=e;if(!n)return N(t);if(n===`--version`||n===`-V`)return{shell:t,lines:[b(i.version)]};if(e.includes(`--help`)||e.includes(`-h`))return{shell:t,lines:[b(f[n]??i.overview,`table`)]};let o=C(n),s=()=>{if(t.inside&&t.project)return t.project;throw new y("there is no auris.toml in this folder or above it. Go to the folder of a project that `auris new` made")};if(r.includes(`--json`)||r.includes(`--no-input`))return{shell:t,lines:[b(`The emulation leaves out --json and --no-input. The real command has both.`,`dim`)]};if(o===`new`)return k(r,t);let{given:l,word:u}=T(o,r);if(l.has(`--port`)&&l.get(`--port`)!==`/dev/cu.usbserial-0001`)throw new y(`there is no port ${l.get(`--port`)}. Connect the board. USB adapters found: ${a}`);let d=l.has(`--screen`)?`restart on a full screen`:`restart and show`;switch(o){case`build`:return{shell:t,lines:[...M(s()),b(i.report.replace(/\bdevice\b/g,s()),`table`)]};case`flash`:{let e=l.has(`--dry-run`);if(!l.has(`--monitor`)&&[`--seconds`,`--until`,`--screen`,`--save`].some(e=>l.has(e)))throw new y(`--seconds, --until, --screen and --save need --monitor`);if(e&&l.has(`--monitor`))throw new y(`--dry-run writes nothing, so there is nothing to show with --monitor`);let n=l.has(`--no-build`)?[]:M(s());return e?{shell:t,lines:[...n,b(`Dry run. This would write ${s()} 0.1.0 to ${a}, in this order\n${h}`,`box`)]}:{shell:{...t,flashed:s()},lines:[...n,b(`Writing 1 of 2: program and its record, slot A`),b(`Writing 2 of 2: bootloader and empty slot choice`),b(`Wrote ${s()} 0.1.0 to ${a} and restarted the board\n${h}`,`box`)],board:l.has(`--monitor`)?d:`restart`}}case`monitor`:return{shell:t,lines:[],board:d};case`setup`:return{shell:t,lines:[b(`Auris needs these on this computer:\n\n${[`rustup`,`Rust 1.100.1`,`ESP32 compiler 1.100.0.0`,`espflash 4.7.0`].map(e=>`  ${e.padEnd(26)} already there`).join(`
`)}`,`table`),b(l.has(`--dry-run`)?`This was only the plan. Nothing was installed`:`Everything is there already. Nothing to install`)]};case`doctor`:{let e=l.has(`--port`),n=[A(`rustup`),A(`Rust`,`1.100.1`),A(`ESP32 compiler`,`1.100.0.0`),A(`ESP32 linker`),A(`espflash`,`4.7.0`),A(`C linker`)];t.inside&&n.push(A(`project settings`,`profile micro, target ${c}`),A(`Auris source`),A(`Auris release`,`local copy in ~/auris-micro-os`)),e&&n.push(A(`board`,`ESP32 on ${a}`),A(`chip revision`,`3.1, and ${c} needs 3.0 or newer`),A(`flash size`,`4MB, and ${c} needs 4MB`));let r=e?``:`. No board was contacted. To check one, which restarts it, add --port`;return{shell:t,lines:[b(n.join(`
`),`table`),b(`USB adapters: ${a}${r}\nNo problems found`)]}}case`completion`:{let e=i.shells.map(([e])=>e);if(!u)throw new y(`the shell is missing. Use one of ${e.join(`, `)}`);if(!e.includes(u))throw new y(`there is no completion for ${u}.${S(u,e)} Use one of ${e.join(`, `)}`);return{shell:t,lines:[b(`This prints a script for ${u}. Here, completion is on already: just type.`,`dim`)]}}default:return{shell:t,lines:[b(u?f[C(u)]:i.overview,`table`)]}}}function F(e,t){try{return t()}catch(t){if(!(t instanceof y))throw t;return{shell:e,lines:[b(`error: ${t.message}`,`error`)]}}}function I(e,t){let[n,...r]=e.trim().split(/\s+/),i=(e,n)=>({shell:t,lines:[b(e,n)]}),a=t.inside?_(t):void 0;switch(n){case``:return{shell:t,lines:[]};case`auris`:return F(t,()=>P(r,t));case`cd`:{let e=r[0]?.replace(/\/$/,``);return e&&e===t.project&&!t.inside?{shell:{...t,inside:!0},lines:[]}:!e||e===`..`||e===`~`?{shell:{...t,inside:!1},lines:[]}:i(`cd: no such folder: ${e}`,`error`)}case`ls`:return i(a?`Cargo.toml  auris.toml  boards  src`:[`auris-micro-os`,t.project].filter(Boolean).join(`  `));case`cat`:return a?a[r[0]]===void 0?i(`cat: no such file. Try: ${Object.keys(a).join(`, `)}`,`error`):i(a[r[0]],`table`):i(`cat: go to a project first`,`error`);case`clear`:return{shell:t,lines:[],clear:!0};case`help`:return i(`Here you can use auris, cd, ls, cat, clear and help. Type auris alone to choose from a list.`);default:return i(`command not found: ${n}.${S(n,[`auris`,`cd`,`ls`,`cat`,`clear`,`help`])} Try: help`,`error`)}}function L(e){return e.project?e.inside?e.flashed?[`auris monitor --screen`,`auris monitor`,`auris`,`cat auris.toml`]:[`auris flash --monitor`,`auris`,`auris build`,`cat src/main.rs`]:[`cd ${e.project}`,`ls`]:[`auris new`,`auris`,`auris doctor`,`auris --help`]}function R(e,t){let n=e.split(/\s+/),r=n[n.length-1],o=n.slice(0,-1),s=e=>e.filter(([e])=>e.startsWith(r)&&e!==r).map(([e,t=``])=>({name:e,about:t})),c=t.project??``;if(o.length===0)return r?s([[`auris`,`The command line of Auris Micro OS`],[`cd`,`Go to a folder`],[`ls`,`List the files here`],[`cat`,`Show a file`],[`clear`,`Empty this screen`],[`help`,`What works here`]]):[];if(o[0]===`cd`&&o.length===1)return s(t.inside?[[`..`,`Out of the project`]]:c?[[c,`Your project`]]:[]);if(o[0]===`cat`&&o.length===1&&t.inside)return s(Object.keys(_(t)).map(e=>[e]));if(o[0]!==`auris`)return[];if(o.length===1)return s(i.start);let[,l,...u]=o,d=p[l];if(!d)return[];let f=e=>e===`--port`?[[a,`The emulated board`]]:m[e]??[],[h,g]=r.split(/=(.*)/s);if(g!==void 0)return s(f(h).map(([e,t=``])=>[`${h}=${e}`,t]));let v=d.find(e=>e.name===u[u.length-1]);if(v?.value)return s(f(v.name));let y=u.some(e=>!e.startsWith(`-`))?[]:l===`help`?i.commands:l===`completion`?i.shells:[],b=d.filter(e=>!u.some(t=>t.split(`=`)[0]===e.name));return s([...y,...b.map(e=>[e.name,e.about])])}function z(e,{name:t}){return`${e.replace(/\S*$/,``)}${t} `}var B=n(),V=5,H=10,U={text:`The auris command, emulated in your browser. Start typing, and the list shows what fits.`,kind:`out`},W=(e,t)=>e?(t%e+e)%e:0;function G(){let[e,t]=(0,r.useState)({inside:!1}),[n,i]=(0,r.useState)([U]),[a,s]=(0,r.useState)([]),[c,l]=(0,r.useState)(),[u,d]=(0,r.useState)(),[f,p]=(0,r.useState)(),[m,h]=(0,r.useState)([]),[g,_]=(0,r.useState)({state:`empty`,uptime:0,starts:0}),y=(0,r.useRef)(null),b=(0,r.useRef)(!1),x=a.length>0||f!==void 0,S=(...e)=>i(t=>[...t,...e].slice(-200)),C=e=>{u===`lines`&&S({text:e,kind:`board`}),u===`screen`&&h(t=>[...t,...e.split(`
`)].slice(-400))},w=()=>_(e=>({...e,state:`resets`,stopped:void 0,crash:void 0}));(0,r.useEffect)(()=>{if(a.length){let e=a[0].kind===`dim`||a[0].text.startsWith(`Writing`),t=setTimeout(()=>{S(a[0]),s(a.slice(1))},e?420:110);return()=>clearTimeout(t)}f&&(p(void 0),e.flashed?(_(e=>({state:`runs`,uptime:-1,starts:e.starts+1,record:e.record})),f===`restart and show`?(d(`lines`),S({text:v(),kind:`board`})):f===`restart on a full screen`&&(d(`screen`),h(v().split(`
`)))):S({text:`This emulated board has no program yet. Try: auris flash --monitor`,kind:`out`}))},[a,f,e]),(0,r.useEffect)(()=>{if(g.state===`empty`)return;let e=setTimeout(()=>{if(g.state===`resets`){C(v(g.crash)),_({state:`runs`,uptime:-1,starts:g.starts+1,record:g.crash??g.record});return}let e=g.uptime+1;g.state===`runs`&&C(`hello, running for ${e} s`);let t=g.stopped!==void 0&&g.stopped<V;g.state===`hangs`&&t&&e>=H?_({...g,state:`resets`,stopped:void 0,crash:`Watchdog in thread "hello": no sign of life`}):_({...g,uptime:e})},g.state===`resets`?700:g.uptime<0?450:1e3);return()=>clearTimeout(e)},[g,u]);let T=()=>{y.current&&(y.current.scrollTop=y.current.scrollHeight)};(0,r.useEffect)(T,[n,u,c,x]);let E=e=>{t(e.shell),s(e.lines),p(e.board),l(e.question)},D=t=>{if(x)return;d(void 0);let n=I(t,e);n.clear?i([]):S({text:`${e.inside?e.project:`~`} $ ${t}`,kind:`command`}),E(n)},O=()=>{S({text:u===`lines`?`^C`:`Closed the full screen`,kind:`dim`}),d(void 0)},k=()=>{S({text:`■  ${c?.title}\n└  ${o}`,kind:`error`}),l(void 0)},A=()=>{C(`
panic in thread "hello": main.rs:14 the tank is empty`),_({...g,state:`resets`,crash:`Panic in thread "hello": main.rs:14 the tank is empty`})},j={empty:[`No program`,`Write one with auris flash.`],runs:[`Running`,`For ${Math.max(0,g.uptime)} s, since start ${g.starts}`],resets:[`Restarting`,`The bootloader checks the program again.`],hangs:(g.stopped??0)<V?[`Hanging`,`The watchdog resets it ${H} s after its start.`]:[`Hanging`,`After the first 5 s, no watchdog runs yet. Press reset.`]}[g.state],M=L(e).map(e=>(0,B.jsx)(`button`,{type:`button`,disabled:x,onClick:()=>D(e),children:e},e));return u===`lines`&&(M=(0,B.jsx)(`button`,{type:`button`,onClick:O,children:`Ctrl-C, stop watching`})),c&&!x&&(M=(0,B.jsx)(`button`,{type:`button`,onClick:k,children:`Esc, cancel`})),(0,B.jsxs)(`div`,{className:`au-emulator`,children:[(0,B.jsx)(`div`,{className:`au-terminal`,onFocus:()=>{b.current=!0},onBlur:e=>{e.relatedTarget&&!e.currentTarget.contains(e.relatedTarget)&&(b.current=!1)},children:u===`screen`?(0,B.jsx)(Z,{output:m,quit:O,restart:w,focus:b.current}):(0,B.jsxs)(B.Fragment,{children:[(0,B.jsxs)(`div`,{className:`au-terminal-bar`,children:[(0,B.jsx)(`span`,{children:`auris`}),(0,B.jsx)(`span`,{children:`Emulation`})]}),(0,B.jsxs)(`div`,{ref:y,className:`au-screen`,children:[(0,B.jsx)(`div`,{role:`log`,children:n.map((e,t)=>(0,B.jsx)(`pre`,{"data-kind":e.kind,children:e.text},t))}),c&&!x&&(0,B.jsx)(J,{question:c,focus:b.current,cancel:k,done:(e,t)=>{S({text:`◇  ${c.title}\n│  ${t}`,kind:`asked`}),E(e)}},`${c.title}${n.length}`),!c&&!x&&!u&&(0,B.jsx)(q,{shell:e,enter:D,changed:T,focus:b.current}),u===`lines`&&(0,B.jsx)(Y,{stop:O,focus:b.current})]}),(0,B.jsx)(`div`,{className:`au-suggestions`,children:M})]})}),(0,B.jsxs)(`div`,{className:`au-virtual`,children:[(0,B.jsx)(`div`,{className:`au-virtual-chip`,"data-state":g.state,"aria-hidden":`true`,children:(0,B.jsx)(`span`,{})}),(0,B.jsxs)(`div`,{role:`status`,children:[(0,B.jsx)(`p`,{className:`au-virtual-state`,children:j[0]}),(0,B.jsx)(`p`,{children:j[1]})]}),g.record&&(0,B.jsxs)(`div`,{children:[(0,B.jsx)(`p`,{className:`au-virtual-title`,children:`Last crash record`}),(0,B.jsx)(`p`,{children:(0,B.jsx)(`code`,{children:g.record})})]}),(0,B.jsxs)(`div`,{className:`au-virtual-actions`,children:[(0,B.jsx)(`p`,{className:`au-virtual-title`,children:`Do something to the board`}),(0,B.jsx)(`button`,{type:`button`,className:`au-action`,disabled:g.state!==`runs`,onClick:A,children:`Make it panic`}),(0,B.jsx)(`button`,{type:`button`,className:`au-action`,disabled:g.state!==`runs`,onClick:()=>_({...g,state:`hangs`,stopped:Math.max(0,g.uptime)}),children:`Make it hang`}),(0,B.jsx)(`button`,{type:`button`,className:`au-action`,disabled:g.state===`empty`,onClick:w,children:`Reset`})]})]})]})}var K=[];function q({shell:e,enter:t,changed:n,focus:i}){let[a,o]=(0,r.useState)(``),[s,c]=(0,r.useState)(0),[l,u]=(0,r.useState)(!1),[d,f]=(0,r.useState)(0),p=(0,r.useRef)(null),m=(0,r.useRef)(null),h=(0,r.useMemo)(()=>l?[]:R(a,e),[a,e,l]),[g]=L(e),_=/\S*$/.exec(a)?.[0]??``,v=a?h[s]?.name.slice(_.length)??``:g;(0,r.useEffect)(n,[h.length]),(0,r.useEffect)(()=>{i&&p.current?.focus({preventScroll:!0})},[i]),(0,r.useEffect)(()=>{let e=m.current?.children[s];if(e&&m.current){let{offsetTop:t,offsetHeight:n}=e,{scrollTop:r,clientHeight:i}=m.current;t<r&&(m.current.scrollTop=t),t+n>r+i&&(m.current.scrollTop=t+n-i)}},[s]);let y=e=>{o(e),c(0),u(!1),p.current?.focus({preventScroll:!0})},b=(e=s)=>{a?h[e]&&y(z(a,h[e])):y(g)},x=e=>{e.preventDefault(),a.trim()&&K.push(a.trim()),t(a),o(``),c(0),f(0)},S=e=>{let t=Math.min(K.length,Math.max(0,d+e));f(t),o(t?K[K.length-t]:``),c(0),u(!0)};return(0,B.jsxs)(`form`,{className:`au-prompt`,onSubmit:x,children:[(0,B.jsxs)(`div`,{className:`au-prompt-line`,children:[(0,B.jsxs)(`label`,{htmlFor:`au-command-line`,children:[e.inside?e.project:`~`,` $`]}),(0,B.jsxs)(`span`,{className:`au-typed`,children:[(0,B.jsxs)(`span`,{"aria-hidden":`true`,children:[(0,B.jsx)(`span`,{className:`invisible`,children:a}),(0,B.jsx)(`span`,{className:`au-ghost`,children:v})]}),(0,B.jsx)(`input`,{ref:p,id:`au-command-line`,value:a,onChange:e=>y(e.target.value),onKeyDown:e=>{let t=e.currentTarget.selectionStart===a.length,n=h.length>0;if(e.key===`Tab`&&!e.shiftKey&&(n||!a))b();else if(e.key===`ArrowRight`&&t&&v)b();else if(e.key===`ArrowDown`)n?c(W(h.length,s+1)):S(-1);else if(e.key===`ArrowUp`)n?c(W(h.length,s-1)):S(1);else if(e.key===`Escape`&&n)u(!0);else return;e.preventDefault()},autoCapitalize:`off`,autoComplete:`off`,autoCorrect:`off`,spellCheck:!1,enterKeyHint:`go`,role:`combobox`,"aria-label":`Command`,"aria-expanded":h.length>0,"aria-controls":`au-candidates`,"aria-autocomplete":`both`,"aria-activedescendant":h.length?`au-candidate-${s}`:void 0})]}),v&&(0,B.jsx)(`button`,{type:`button`,className:`au-key`,tabIndex:-1,onClick:()=>b(),children:`Tab`})]}),h.length>0&&(0,B.jsx)(`ul`,{ref:m,id:`au-candidates`,role:`listbox`,"aria-label":`What fits`,className:`au-candidates`,children:h.map((e,t)=>(0,B.jsxs)(`li`,{id:`au-candidate-${t}`,role:`option`,"aria-selected":t===s,onPointerDown:e=>e.preventDefault(),onClick:()=>b(t),children:[(0,B.jsxs)(`span`,{children:[(0,B.jsx)(`b`,{children:e.name.slice(0,_.length)}),e.name.slice(_.length)]}),(0,B.jsx)(`span`,{children:e.about})]},e.name))})]})}function J({question:e,focus:t,cancel:n,done:i}){let{items:a}=e,[o,s]=(0,r.useState)(e.first??0),[c,l]=(0,r.useState)(``),[u,d]=(0,r.useState)(``),f=(0,r.useRef)(null);(0,r.useEffect)(()=>{t&&f.current?.focus({preventScroll:!0})},[t]);let p=Math.max(0,...(a??[]).map(e=>e.name.length)),m=(t,n)=>{try{i(e.answer(t),n)}catch(e){d(e.message)}},h=e=>{let t=a?.[e];t&&m(t.value,`${t.name.padEnd(p)}  ${t.about}`)},g=e=>{if(e.key===`Escape`||e.key===`c`&&e.ctrlKey)n();else if(e.key===`Enter`)a?h(o):m(c||`device`,c||`device`);else if(a&&(e.key===`ArrowDown`||e.key===`j`))s(W(a.length,o+1));else if(a&&(e.key===`ArrowUp`||e.key===`k`))s(W(a.length,o-1));else return;e.preventDefault()};return(0,B.jsxs)(`div`,{className:`au-ask`,"data-problem":u?!0:void 0,children:[(0,B.jsx)(`p`,{id:`au-question`,children:e.title}),a?(0,B.jsx)(`div`,{ref:f,role:`listbox`,tabIndex:0,"aria-labelledby":`au-question`,"aria-activedescendant":`au-item-${o}`,onKeyDown:g,children:a.map((e,t)=>(0,B.jsxs)(`div`,{id:`au-item-${t}`,role:`option`,"aria-selected":t===o,onPointerEnter:()=>s(t),onClick:()=>h(t),children:[(0,B.jsx)(`span`,{"aria-hidden":`true`,children:t===o?`●`:`○`}),(0,B.jsx)(`span`,{style:{minWidth:`${p}ch`},children:e.name}),(0,B.jsx)(`span`,{children:e.about})]},e.name))}):(0,B.jsx)(`input`,{ref:f,value:c,placeholder:e.placeholder,onChange:e=>{l(e.target.value),d(``)},onKeyDown:g,autoCapitalize:`off`,autoComplete:`off`,autoCorrect:`off`,spellCheck:!1,enterKeyHint:`next`,"aria-labelledby":`au-question`}),(0,B.jsx)(`p`,{role:`alert`,children:u})]})}function Y({stop:e,focus:t}){let n=(0,r.useRef)(null);return(0,r.useEffect)(()=>{t&&n.current?.focus({preventScroll:!0})},[t]),(0,B.jsx)(`button`,{ref:n,type:`button`,className:`sr-only`,onClick:e,onKeyDown:t=>{t.key===`c`&&t.ctrlKey&&(t.preventDefault(),e())},children:`Stop watching`})}var X=[[`Up Down`,`one line back or on`],[`End  f`,`follow the newest line`],[`Space  p`,`pause, but collect`],[`/`,`search`],[`n  N`,`next, previous match`],[`Esc`,`end the search`],[`r`,`restart the board`],[`s`,`save all to a new file`],[`?  h`,`these keys`],[`q  Ctrl-C`,`quit`]];function Z({output:e,quit:t,restart:n,focus:i}){let[o,s]=(0,r.useState)(),[c,l]=(0,r.useState)(!1),[u,d]=(0,r.useState)(!1),[f,p]=(0,r.useState)(``),[m,h]=(0,r.useState)(),[g,_]=(0,r.useState)(0),[v,y]=(0,r.useState)(``),[b,x]=(0,r.useState)(0),S=(0,r.useRef)(null),C=(0,r.useRef)(null),w=o===void 0?e:e.slice(0,o),T=f?w.flatMap((e,t)=>e.toLowerCase().includes(f.toLowerCase())?[t]:[]):[];(0,r.useEffect)(()=>{i&&S.current?.focus({preventScroll:!0})},[i]),(0,r.useEffect)(()=>{let e=setInterval(()=>x(e=>e+1),1e3);return()=>clearInterval(e)},[]),(0,r.useEffect)(()=>{!c&&C.current&&(C.current.scrollTop=C.current.scrollHeight)},[e,c,o]);let E=e=>{_(e),l(!0);let t=C.current?.children[T[e]];t&&C.current&&(C.current.scrollTop=t.offsetTop-C.current.clientHeight/2)},D=e=>{if(!C.current)return;C.current.scrollTop+=e;let{scrollTop:t,clientHeight:n,scrollHeight:r}=C.current;l(t+n<r-4)},O=r=>{if(y(``),u&&r!==`q`)return d(!1);switch(r){case`q`:return t();case` `:case`p`:return s(o===void 0?e.length:void 0);case`r`:return n(),y(`Restarted the board`);case`s`:return y(`The emulation cannot save. The real command writes a new file`);case`?`:case`h`:return d(!0);case`/`:return h(``);case`n`:case`N`:return T.length?E(W(T.length,g+(r===`n`?1:-1))):y(`Press / to search first`);case`ArrowUp`:case`k`:return D(-22);case`ArrowDown`:case`j`:return D(22);case`End`:case`f`:case`G`:return s(void 0),l(!1);case`Escape`:return p(``)}},k=e=>{if(e.key===`c`&&e.ctrlKey)return e.preventDefault(),t();e.ctrlKey||e.metaKey||e.altKey||(m===void 0?e.target===S.current&&([` `,`/`,`ArrowUp`,`ArrowDown`,`End`,`?`].includes(e.key)&&e.preventDefault(),O(e.key)):(e.key===`Escape`&&h(void 0),e.key===`Enter`&&(p(m),h(void 0),_(0),S.current?.focus({preventScroll:!0}),e.preventDefault())))},A=`following`;c&&(A=`scrolled back`),o!==void 0&&(A=`paused, ${e.length-o} new`);let j=`0:${String(Math.floor(b/60)).padStart(2,`0`)}:${String(b%60).padStart(2,`0`)}`;return(0,B.jsxs)(`div`,{ref:S,className:`au-full`,tabIndex:0,role:`group`,"aria-label":`Full screen monitor. Press question mark for its keys.`,onKeyDown:k,children:[(0,B.jsx)(`div`,{ref:C,className:`au-full-rows`,onWheel:e=>D(e.deltaY),children:w.map((e,t)=>(0,B.jsx)(`pre`,{"data-current":T[g]===t&&f||void 0,children:(0,B.jsx)(Q,{text:e,search:f})},t))}),u&&(0,B.jsx)(`dl`,{className:`au-full-help`,children:X.map(([e,t])=>(0,B.jsxs)(`div`,{children:[(0,B.jsx)(`dt`,{children:e}),(0,B.jsx)(`dd`,{children:t})]},e))}),(0,B.jsxs)(`p`,{className:`au-full-status`,children:[(0,B.jsx)(`b`,{children:`connected`}),(0,B.jsx)(`span`,{children:A}),(0,B.jsx)(`span`,{children:j}),(0,B.jsxs)(`span`,{children:[e.length,` lines`]}),(0,B.jsx)(`span`,{children:a})]}),m===void 0?(0,B.jsxs)(`div`,{className:`au-full-keys`,children:[v&&(0,B.jsx)(`span`,{role:`status`,children:v}),!v&&f&&(0,B.jsxs)(`span`,{children:[T.length?g+1:0,` of `,T.length,` lines with "`,f,`"`]}),(f?[[`n`,`next`],[`N`,`previous`],[`Escape`,`end`]]:[[`q`,`quit`],[`?`,`keys`],[` `,`pause`],[`/`,`search`],[`r`,`restart`],[`s`,`save`]]).map(([e,t])=>(0,B.jsxs)(`button`,{type:`button`,tabIndex:-1,onClick:()=>O(e),children:[(0,B.jsx)(`b`,{children:e===` `?`Space`:e===`Escape`?`Esc`:e}),` `,t]},e))]}):(0,B.jsxs)(`label`,{className:`au-full-keys`,children:[`/`,(0,B.jsx)(`input`,{autoFocus:!0,value:m,onChange:e=>h(e.target.value),"aria-label":`Search the output`})]})]})}function Q({text:e,search:t}){if(!t)return e||` `;let n=e.toLowerCase().indexOf(t.toLowerCase());return n<0?e||` `:(0,B.jsxs)(B.Fragment,{children:[e.slice(0,n),(0,B.jsx)(`mark`,{children:e.slice(n,n+t.length)}),e.slice(n+t.length)]})}export{I as a,g as i,v as n,i as o,M as r,G as t};