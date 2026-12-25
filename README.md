# Dual

One computer, two desktops: yours and theirs.

A thin Linux computer with agents built in. Many can work at once, each with its own cursor, keyboard and clipboard, next to a person who has a desktop of their own. It is Ubuntu Base 26.04 LTS for ARM (x86 comes later), with a kernel of its own and without systemd or snap: one Rust program is the first process, the network, the login and the screen (no X11). It works with local models first, and can build the apps you ask for.

It is an experiment. Read [Security](#security) before you start it.

## Run it on a Mac

You need a Mac with Apple silicon, [Homebrew](https://brew.sh), and about 30 GB of free disk for the build. 16 GB of memory is comfortable.

1. Get the tools: QEMU runs the VM, Lima is the Linux that builds it.

       xcode-select --install        # skip if you have it
       brew install qemu lima

2. Get Dual and build it. This compiles a kernel, the desktop and the app kit, and is only slow the first time.

       git clone https://github.com/alexrudloff/dual.git
       cd dual
       ./dual build

3. Start it. A window opens, and the first start asks for your language, name, password, time zone and first agent.

       ./dual start

**The first agent needs a model.** Choose Claude or ChatGPT to sign in with a subscription, or your own server that speaks the OpenAI way. For a server on this Mac the address is `10.0.2.2` instead of `localhost`, such as `http://10.0.2.2:11434` for Ollama.

**Then try:** press Ctrl+Space and type "I want a calculator". Ctrl+\` goes to the agents' desktop and back.

**To let agents on your Mac use it**, from this folder:

    claude mcp add dual -- "$PWD/dual" mcp
    codex mcp add dual -- "$PWD/dual" mcp

**If something is wrong:**
- *"the VM did not come up"*: the reason is in `run/home/qemu.log` or `run/home/console.log`.
- *Port 7779 is taken*: `DUAL_PORT=7800 ./dual start`.
- *A Mac with 8 GB*: `DUAL_MEM=3G DUAL_CPUS=4 ./dual start`.
- *Start over*: `./dual reset` forgets everything in the VM except saved skills.
- *Remove it*: `./dual stop`, `limactl delete dual-build`, and delete this folder. Everything is in those two.

## All commands

    ./dual build                  # kernel and image, in a Lima VM named dual-build; every build is kept, in out/
    ./dual build arm64-nvidia     # the same with NVIDIA's driver and CUDA's library in it
    ./dual start                  # open it in a window (--headless for none)
    ./dual stop | status
    ./dual reset                  # a new disk: forgets everything changed inside, except saved skills
    ./dual dev                    # build core/ inside the running VM, test it, install it, restart the desktop
    ./dual mcp                    # MCP over stdio; starts the VM if needed
    python3 core/test.py          # end-to-end check of the running VM; closes the person's windows
    python3 core/sweep.py         # the rest: people, store, updates, sign-in pages; only on a throwaway VM (see its top)

Settings, from the environment or a `.env` file: `DUAL_CPUS` (6), `DUAL_MEM` (6G), `DUAL_PORT` (7779), and `DUAL_KIND` for what to start (`arm64` or `arm64-nvidia`). It is meant to run on Linux with KVM too, which nobody has tried yet.

**x86** comes later. The sources are written for it (`amd64`), but it has to be built on an x86 computer, and has not been yet.

**NVIDIA.** On a Linux computer, give the VM a card that belongs to `vfio-pci` there: `DUAL_KIND=arm64-nvidia DUAL_GPU=0000:01:00.0 ./dual start`. The driver is NVIDIA's open one, for cards since 2018 (Turing). Its modules load into this kernel, but nobody has tried it with a real card yet.

The first start sets the computer up, one question at a time: language, keyboard, your name and a password, internet, time zone, and your first agent (its name, and Claude, ChatGPT or your own model server to think with). It knows of nothing beforehand. All of it can be changed later in Settings.

- **Language**: English, German, Spanish, French, Italian, Portuguese. The texts are in `core/share/words.tsv`, one line each. Languages that need an input method (Chinese, Japanese) are not there yet.
- **Keyboard**: 34 layouts, all Latin, from `core/share/keys.txt`. Agents type on a US one of their own.
- **Internet**: a cable goes first, then the Wi-Fi joined last. Names are looked up at Cloudflare (1.1.1.1, 1.0.0.1) unless Settings → Network says otherwise. The VM has no Wi-Fi card; `kernel/wifi` adds pretend ones for testing, and is where the driver of a real one goes.

## Using it

After that there is **the line**: press Super or Ctrl+Space, or just type on the empty desktop. It opens and installs apps, runs shell commands, and hands everything else to an agent.

| Keys | |
| --- | --- |
| Ctrl+\` | the other desktop |
| Super+L | lock |
| Cmd+Shift+3, 4, 5 | screenshot: everything, an area (Space: a window), or choose. Add Ctrl to copy instead |
| Ctrl+Shift+3, 4, 5, or Print | the same, for when the Mac around the VM takes the keys above |

**Apps.** Ask for one ("I want a calculator") and an agent writes it in Rust, tries it and opens it when it is ready. **Ask** in the window's bar, or a right click on any part of the app, calls an agent to it: ask what something does, or say what to change. You go on using it, the bar says what the agent is doing, and the new one takes its place when it is done. A right click also goes back to the last version. Only apps made here have this; a program you name ("install GNOME Calculator") comes from the store as it is. All of them are built from one kit, `core/kit`, which gives them the same look and parts, and each takes the colour of its icon. Each also says what it can do, so an agent can use it without looking at its window: "add 900 for rent" is one call. Right-click an app in the dock to uninstall it or keep it there. Settings → Apps lists what is installed, removes it, and gets updates.

**The agents' desktop** has four tabs. Activity shows everyone at work, with a prompt floating above: type what you need and press Return, and a new agent takes it. Click an agent, or use the arrow keys, to tell that one more or to stop it. Windows is the wall of what they have open. Traces is the searchable record of every decision, action and result. Settings holds:

- **Agents** that stay: a name, a purpose, a model of their own if you like, and notes they keep.
- **Scheduled Tasks**: in your own words ("every morning at 8, get the weather and text me") or with the form. They run at a time, or when a file arrives in a folder. What was missed while the machine was off is done once when it is back.
- **Models**: servers that speak the OpenAI way, and Claude and ChatGPT subscriptions.
- **Your Phone**: Telegram both ways, or ntfy for notifications.
- **Skills**: what agents learned here.
- **MCP Server**: how programs from outside join.

## How agents work

In this order: the shell; `look` and `act`, which read and work a window through its accessibility tree (AT-SPI), so many steps fit in one call; and `see`, `click` and `type` for what an app only draws.

**Skills.** After a job that took many steps, a helper turns it into a skill: a Python script with typed arguments (`~/skills/NAME.py`), which later runs without a model and for many items at a time, or a written guide (`NAME.md`). A script is tried before it is saved, and the version before it comes back if a new one keeps failing.

**Apps they make** live in `~/apps/NAME`. `core/kit/` is what they start from, with the visual language and the instructions in its guide. The compiler and a prebuilt kit are in the image, so a change is built in about 0.3 seconds.

**Every app made here can be used without its window.** One line in its source, `can.on("add", "what, amount: number, kind?: Food/Rent", "Add an expense")`, says what it can do and is all there is to write. From that come:
- the `app` tool: `do=use, name=expenses, action=add, args={...}`. What each app can do is in every agent's instructions, so it is one step.
- a command: `app expenses add what=Rent amount=900`; `app` lists them all.
- a tool of its own over MCP, `app_expenses`, for agents outside.

If the app is open it happens there, in under a millisecond, and the person sees who did it; if not, it runs without a window. What is sent is checked against that line, and the answer to a mistake is the line itself.

An app is one folder of source (`Cargo.toml` with its title and what it is for, `src/`, `icon.svg`); what a person saves in it is elsewhere, in `~/.local/share/apps/NAME`. So a folder can be handed to somebody else as it is. For that reason the kit only ever grows: `core/kit/examples/all.rs` uses all of it, and the tests build it.

**From outside**, every tool is there over MCP, including managing the agents.

## Where things are

In the VM: agents, tasks and models in `~/.config/dual/agents.json`, notes in `~/agents/NAME/notes.md`, the record in `~/.local/share/dual/traces.jsonl`.

Here:

- `Dockerfile`: the whole system, for both processors.
- `kernel/config`: allnoconfig plus what this VM needs. No modules, no initramfs. `arm64` and `amd64` beside it are for one processor, `nvidia` and `wifi` for more hardware. The build fails if Kconfig drops a line.
- `mac.m`: loaded into QEMU, so that macOS neither slows the VM down when its window is hidden nor keeps memory the VM no longer uses.
- `rootfs/`: files of the system as they are. `etc/apt/` says where programs come from (Chromium and Firefox from xtradeb, since Ubuntu only has them as snaps) and keeps systemd and snap out; `etc/dpkg/` leaves out manuals and other languages.
- `core/src/`: `main.rs` says what is where. `init.rs` is the first process, the network and the password check; `store.rs` installs programs. Drawing is in `view/` (`parts.rs` has the shared controls) and `paint.rs`, windows and input in `input.rs`, `windows.rs`, `person.rs`; agents in `agent.rs`, `tools.rs`, `mcp.rs`, `skills.rs`, `jobs.rs`, `workshop.rs`, `models.rs`.
- `core/home/`: the theme for apps. The colours `#12141c` and `#1b1e29` in it are special: the display server turns exactly those into glass.

## Limits

- An ordinary app has one caret and one selection. Agents can work in different windows at the same time, but two in one window take turns unless the app is made for several people.
- Drawing is on the processor; there is no 3D acceleration.
- No sound, and no drag and drop between windows.

## Security

There is none to speak of yet, on purpose. The MCP port listens on 127.0.0.1 of the Mac without a password and gives full control of the VM, root included. The VM reaches the internet, and this Mac's localhost at 10.0.2.2.

## License

Copyright (C) 2026 Alex Rudloff. Open source under the [GNU Affero General Public License, version 3](LICENSE): use it, change it and share it, but a version you hand out or run as a service for others has to be open under the same license. For other terms, ask.

Contributions are welcome, but are only merged with written permission for the owner to also license them under other terms.
