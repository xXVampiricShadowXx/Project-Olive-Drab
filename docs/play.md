# Play a Sejny day

The desktop builds hold what you need to play Olive Drab on your own
computer: the **client**, which shows the war as your side knows it and
takes your orders, and **olive-drab**, the program that makes a world and
serves it to its players. This guide plays a Sejny day as NATO, against
the scenario's scripted Russian attack, with the world and the client on
one computer.

Olive Drab is an early prototype. The day is a test of the engine on the
real map of Sejny, and many of its numbers are placeholders.

## Get the build

Each change to the project's `main` branch builds the client and the
program for Windows, macOS and Linux. To download them, sign in to
GitHub, open the
[Desktop builds](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/actions/workflows/builds.yml?query=branch%3Amain)
runs, pick the newest, and download your system's build from its
**Artifacts**:

| System | Build |
|---|---|
| Windows 10 or 11 | `olive-drab-windows.zip` |
| macOS 13 or later, or 11 or later on an Intel Mac | `olive-drab-macos.zip` |
| Linux on a 64-bit Intel or AMD processor | `olive-drab-linux.tar.gz` |

Unpack it wherever you like, and leave the folder there while you play:
a world remembers where its scenario is.

The builds are not signed, so your system warns about them at first:

- **Windows**: if SmartScreen says "Windows protected your PC" when you
  start the client, choose **More info**, then **Run anyway**.
- **macOS**: before you start anything, clear the mark that macOS puts on
  downloaded files, or it will not open them. Open Terminal, type
  `xattr -dr com.apple.quarantine` and a space, drag the unpacked
  `olive-drab` folder onto the window, and press Return.

## What's in it

- **Olive Drab**: the client. It is `Olive Drab.exe` on Windows,
  `Olive Drab.app` on macOS and `Olive Drab.x86_64` on Linux. On Windows
  and Linux, the `.pck` file beside it holds the game's files.
- **olive-drab**: the program that makes, runs and serves worlds. You give
  it commands in a terminal.
- `data`: the Sejny map, the rules and the scenarios the program plays.
- `README.md`: this guide. `SOURCE.txt` says which version of the source
  code the build was made from, and where it is.
- `licenses`: Olive Drab's licenses, and those of what it is built with.

## Make a world and serve it

Open a terminal in the `olive-drab` folder:

- **Windows**: right-click the folder and choose **Open in Terminal**. On
  Windows 10, hold Shift as you right-click it, and choose **Open
  PowerShell window here**.
- **macOS**: open Terminal, type `cd` and a space, drag the folder onto
  the window, and press Return.
- **Linux**: open a terminal and change to the folder.

Then make a world that plays the scenario *Sejny, a whole day*, add a
seat in it for yourself on NATO's side, and serve it:

```sh
./olive-drab world new data/scenarios/sejny-day.toml worlds/sejny --script russia
./olive-drab world invite worlds/sejny nato
./olive-drab world serve worlds/sejny
```

On Windows, write `.\olive-drab` for `./olive-drab`.

- `world new` makes the world in the folder `worlds/sejny`. Its clock
  reads 08:00 on the first day, D1, as you make it, and runs a second each
  second until 22:00, fourteen hours later. `--script russia` plays the
  scenario's Russian attack, so the enemy moves by itself, and leaves
  NATO's units to you.
- `world invite` adds a seat with all of NATO's units, and prints its
  invite code, such as `QF7M-2KXD-9TWB`.
- `world serve` runs the world and serves it. Leave its window open while
  you play. It says who joins and who leaves, and nothing of what happens
  in the world. Type `quit` there to stop it.

To start the day later, give `world new` the moment its 08:00 comes, with
your time zone's offset from UTC: `--begins 2026-12-12T08:00:00-08:00`
starts it at 8 in the morning of 12 December, Pacific time. To play it in
less time, `--speed 2` runs two seconds of the world each real second, so
the day takes seven hours.

## Join it

Start the client: double-click it. On its join screen, write `127.0.0.1`
as the **Server**, which means your own computer, then the **Invite
code**, and **Your name** if you like, and press **Join**. The map fills
with your side's units and what it knows of the enemy.

If the text is too small or too big, **Display** sets its size, and takes
the whole screen if you like. `F11` or Alt + Enter takes the whole screen
too, and gives it back.

A code works once. The client keeps the seat it took, so next time the
join screen lists it: **Take it again** joins at once.

## Play

You command a NATO battle group that holds Sejny and every objective
around it. The forward companies of a Russian motor rifle battalion come
from the south-east, in three waves through the day, and help reaches
you from Lithuania to the east and from Poland to the west. At 22:00
the day ends. A side that then holds every primary objective, with none
of them contested, wins.

- **Look around.** Drag with the left mouse button to move the map, and
  turn the mouse wheel to zoom. `Home` shows the whole map. Point at
  anything to see what it is.
- **Your units** are the blue symbols. Click one, on the map or in the
  list on the right, to pick it and open the orders panel. The card under
  the list says how it stands, what it is doing, and when it recovers.
- **Move** a unit: right-click where it should go. Shift + right-click
  adds a place to pass on the way. The map draws the way it would take,
  and the panel says when it would get there, which enemy it would pass,
  and whether it could take an objective there. Then press Enter, or
  **Send order**. The panel also makes it **Hold**, **Observe** or
  **Reorganize** where it is, or **Leave** the map.
- **Say what it does on contact**, in the panel, before it meets the
  enemy: hold, probe, attack, prepare, stay in reserve, commit or
  withdraw. The panel says what the one you choose means. **Afterwards**
  says whether the unit goes on with its move once the contact is over, or
  waits for you.
- **Answer contacts.** Each contact your units are in has a card at the
  top left: who is in it, what each of your units is told to do, what the
  last exchange did, and how long until the next. An orange edge means one
  of your units needs an instruction before then. Click the unit, pick a
  response in the orders panel, and send it: **Carry on**, which the panel
  starts with, changes only what the unit is told to do. A unit without an
  instruction fights on the default response.
- **Give the next order** when an alert says that a unit waits for orders:
  a contact ended its move, and the alert says why.
- **The enemy** is the red diamonds: your side's reports of what it has
  seen, which fade as they get old.
- **Objectives** are blue where you hold them and red where the enemy
  does. Alerts tell you when one is lost, taken or contested. Point at one
  to see who holds it, and why your units on it don't take it if they
  don't: tanks, for one, can't.
- **The log**, down the right, has everything your side has to say. The
  buttons over it show part of it, such as the contacts, or what it says
  of the unit you picked.

The
[client's guide](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/blob/main/client/README.md#give-orders)
says more about orders, alerts and what the map shows.

## Stop, and come back

The world never pauses. Close the client whenever you like: your units go
on with their orders, and the enemy goes on with its attack. When you
start the client again, **Take it again** puts you back in your seat.

Stopping the server does not stop the world either: its clock runs on.
`./olive-drab world serve worlds/sejny` catches it up, with all that
happened meanwhile, and serves it again.

When the day ends, the client's clock says so, and your side's log gives
the result. To play again, make a new world in another folder, such as
`worlds/sejny-2`.

## Play against a friend

A friend can command Russia in place of the script. Make the world with
none of the scenario's scripted orders, invite each side, and serve it to
other computers too:

```sh
./olive-drab world new data/scenarios/sejny-day.toml worlds/duel --script none
./olive-drab world invite worlds/duel nato
./olive-drab world invite worlds/duel russia
./olive-drab world serve worlds/duel --listen 0.0.0.0:7820
```

Do that only on a private network, such as a Tailscale network, since the
connections are not encrypted yet. Your friend writes your computer's
address on that network as the server, such as `100.64.0.7`.
[Serve a world](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/blob/main/crates/README.md#serve-a-world)
says more about seats and invite codes.

## If something goes wrong

- **The client cannot connect.** Check that `world serve` is running, and
  that the server is `127.0.0.1` on your own computer. If another program
  holds the port, serve with `--listen 127.0.0.1:7900`, and write
  `127.0.0.1:7900` as the server.
- **The terminal does not know olive-drab.** Change to the `olive-drab`
  folder, and write `./olive-drab`, or `.\olive-drab` on Windows.
- **macOS will not open the client or the program.** Clear the download
  mark from the folder, as [Get the build](#get-the-build) says.
- **A newer build will not serve an older world.** A world made with an
  older build may play out differently in a newer one, and `world serve`
  stops to say so. Add `--accept-changes` to play on, as the newer build
  plays it, or make a new world.

## Build it yourself

The [desktop client's guide](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/blob/main/client/README.md#run-it)
runs the client from Godot, with the program built from source.
[Desktop builds](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/blob/main/client/README.md#desktop-builds)
there says how the builds are made.
