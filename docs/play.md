# Play a Sejny day

This guide gets Olive Drab running on your own computer, and takes you
through a day at Sejny, a small Polish town near Lithuania that NATO holds
and Russia attacks. You command one side, and the other follows the
scenario's script. A friend can command it instead: see
[Play against a friend](#play-against-a-friend).

Olive Drab is an early prototype. The day is a test of the engine on the
real map of Sejny, and many of its numbers are placeholders.

## Get the build

Open [Releases](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/releases)
and find the newest **public playtest**. Under **Assets**, download the
file for your system. You can download and play without a GitHub account.

| System | Build |
|---|---|
| Windows 10 or 11 | `olive-drab-windows.zip` |
| macOS 13 or later, or 11 or later on an Intel Mac | `olive-drab-macos.zip` |
| Linux on a 64-bit Intel or AMD processor | `olive-drab-linux.tar.gz` |

Unpack it wherever you like, and keep what is in the folder together: the
game finds the rest of its files there.

For a newer development build, sign in to GitHub and open the latest
successful [Desktop builds run on main](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/actions/workflows/builds.yml?query=branch%3Amain).
The downloads there are under **Artifacts**. The first line of
`SOURCE.txt` identifies the exact commit in either build.

The builds are not signed, so your system warns about them at first:

- **Windows**: if SmartScreen says "Windows protected your PC" when you
  start the client, choose **More info**, then **Run anyway**.
- **macOS**: before you start anything, clear the mark that macOS puts on
  downloaded files, or it will not open them. Open Terminal, type
  `xattr -dr com.apple.quarantine` and a space, drag the unpacked
  `olive-drab` folder onto the window, and press Return.

## What's in it

- **Olive Drab**: the client, which shows the war as your side knows it
  and takes your orders. It is `Olive Drab.exe` on Windows,
  `Olive Drab.app` on macOS and `Olive Drab.x86_64` on Linux. On Windows
  and Linux, the `.pck` file beside it holds its map and pictures.
- **olive-drab**: the program that runs a world. The client starts it for
  you when you play alone. To play with a friend, you give it commands in
  a terminal.
- `data`: the Sejny map, the rules and the scenarios the program plays.
- `README.md`: this guide. `SOURCE.txt` says which version of the source
  code the build was made from, and where it is.
- `licenses`: Olive Drab's licenses, and those of what it is built with.

## Start a day

Start the client: double-click **Olive Drab**. Under **Play alone**,
choose your side, **NATO** or **Russia**, and press **Start a new day**.

The map opens with your side's units and what it knows of the enemy. The
clock stands at 08:00 and waits for you, so take your time. A guide at the
top left of the map takes you through a first order, a step at a time:
your side's mission, how to look around, and how to pick a unit, say where
it goes and what it does when it meets the enemy, and send the order.
**Skip** goes past a step, and the **Guide** button at the top opens the
guide again later.

Once your units have their first orders, press **Start the clock**, at the
top. From then on the world runs in real time until 22:00, fourteen hours
later, and nothing stops it.

**Expect to wait.** A march takes as long as it would in the field, and a
fight comes to an exchange only every 30 minutes, or every 15 at close
quarters. You need not watch it all. Leave the client open behind your
other windows: its button on the taskbar, or its icon in the Dock, calls
you when one of your units meets the enemy without an instruction for it,
or waits for orders.

If the text is too small or too big, **Display**, at the top right, sets
its size, and takes the whole screen if you like. `F11` or Alt + Enter
takes the whole screen too, and gives it back.

## Play

You command every unit of your side:

- **NATO** is a battle group that holds Sejny and every objective around
  it. The enemy comes from the south-east, in three waves through the day,
  and help reaches you from Lithuania in the east and from Poland in the
  west.
- **Russia** is the forward companies of a motor rifle battalion. Four
  platoons stand on the south edge of the map at 08:00, and the others
  come at 10:00 and 13:00.

At 22:00 the day ends. A side that then holds every primary objective,
with none of them contested, wins. A summary over the map says how the day
went, and what each of your units went through.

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
- **The log**, down the right, tells what happens as your side knows it.
  The buttons over it show part of it, such as the contacts, or what it
  says of the unit you picked. **Details** shows the engine's own entries
  instead, with the dice.

The
[client's guide](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/blob/main/client/README.md#give-orders)
says more about orders, alerts and what the map shows.

## Send playtest feedback

Press **F8** when something catches your eye. It keeps the last three
moments on this computer. You can keep playing. Open **Feedback** at the
top of the map when you're ready. The clock keeps running while you write.

- **Bug**, **Confusing** or **Balance** asks what you did, what happened
  and what you expected. Include the button, unit or order involved. Pick
  how often it happened and whether it stopped you playing.
- **Idea** or **Felt good** takes one short note.
- When the day ends, choose **Share playtest** on the summary and
  **Send result** to share just the outcome. No typing is needed.

For example, a useful bug report might say “I selected N5 and pressed
Enter once to send a move. The log showed two move orders. I expected one.”
Leave out names, contact details, invite codes and server addresses.

Review the details before sending. They include the build, operating
system, scenario, side, solo or multiplayer, game clock and speed. A
finished game includes your side's score. You can uncheck the box to
leave out marked moments and recent actions. With no marks, a problem
report can include the moment you opened it. The client never attaches
your save, raw log, order text, seat token or server address.

Only **Send report** or **Send result** sends anything to the feedback
service. It queues reports for the team's private GitHub inbox. A receipt
confirms delivery to the queue. Results are counted together by build.
If delivery fails, retry or use **Copy report** and save the text before
leaving the world. The [public issue form](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/issues/new?template=playtest_finding.yml)
is also available if you want to discuss an observation publicly.

If the game won't start, you can't join a world or the client crashes,
use the [private web form](https://olive-drab-playtest.steelyquail256.chatgpt.site/).
It needs no account. If you have the game folder, paste the first line
of `SOURCE.txt` into **Game build** so the team can try the same version.

## Stop, and come back

The world never pauses. Press **Leave**, or close the client, whenever you
like: your units go on with their orders, and the enemy goes on with its
attack. The first screen lists your worlds, and says when each one ends:

- **Go on** takes you back, once the world has caught up with all that
  happened meanwhile.
- **Look back** opens a world whose day is over, with its summary and your
  side's log.
- **Remove** puts a world in your system's trash.

**Start a new day** adds another world, and the older ones run on. The
client keeps them all apart from the folder you unpacked, so a newer build
lists them too.

## Play against a friend

A friend can command the other side in place of the script. One of you,
the host, runs the world in a terminal, and both of you join it with the
client. Do this only on a private network, such as a Tailscale network,
since the connections are not encrypted yet.

The host opens a terminal in the `olive-drab` folder:

- **Windows**: right-click the folder and choose **Open in Terminal**. On
  Windows 10, hold Shift as you right-click it, and choose **Open
  PowerShell window here**.
- **macOS**: open Terminal, type `cd` and a space, drag the folder onto
  the window, and press Return.
- **Linux**: open a terminal and change to the folder.

There, the host makes a world, invites each side, and serves the world:

```sh
./olive-drab world new data/scenarios/sejny-day.toml worlds/duel --script none --begins wait
./olive-drab world invite worlds/duel nato
./olive-drab world invite worlds/duel russia
./olive-drab world serve worlds/duel --listen 0.0.0.0:7820
```

On Windows, write `.\olive-drab` for `./olive-drab`.

- `world new` makes the world in the folder `worlds/duel`, with none of
  the scenario's scripted orders. `--begins wait` has its clock wait at
  08:00. To play the day in less time, add `--speed 2`: it runs two seconds
  of the world each real second, so the day takes seven hours.
- `world invite` adds a seat with all of a side's units, and prints its
  invite code, such as `QF7M-2KXD-9TWB`, for the player who takes it.
- `world serve` runs the world and serves it. Leave its window open. It
  says who joins and who leaves, and nothing of what happens in the world,
  so the host can play too.

Then each player starts the client. Under **Join a world**, write the host
computer's address on your private network as the **Server**, such as
`100.64.0.7`, then your **Invite code**, and **Your name** if you like, and
press **Join**. On the host's own computer, the server is `127.0.0.1`. A
code works once. The client keeps the seat it took, so next time the first
screen lists it: **Take it again** joins at once.

Once both of you have given your first orders, the host types `begin` in
the window that serves the world, and its clock starts. To stop serving
it, type `quit` there. That does not stop the world's clock: the same
`world serve` command catches the world up later, and serves it again.

[Serve a world](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/blob/main/crates/README.md#serve-a-world)
says more about seats, invite codes and when a world begins.

## If something goes wrong

- **The client says that the olive-drab program is not with it.** Start
  the client from the folder it came in, with everything still beside it.
- **macOS will not open the client, or the client does not find the
  program.** Clear the download mark from the folder, as
  [Get the build](#get-the-build) says. Until then, macOS may run the
  client from a place of its own, away from the program.
- **Another version of Olive Drab made your world.** A newer build may
  play the same orders out differently. Press **Go on anyway** to take the
  world's past as your build plays it, or start a new day. For a world that
  you serve from a terminal, add `--accept-changes` to `world serve`.
- **The client cannot connect to a friend's world.** Check that
  `world serve` is running, and the address. If Windows asks the host about
  its firewall, let olive-drab through. If another program on the host's
  computer holds the port, serve with `--listen 0.0.0.0:7900`, and write
  `:7900` after the server's address.
- **The terminal does not know olive-drab.** Change to the `olive-drab`
  folder, and write `./olive-drab`, or `.\olive-drab` on Windows.

## Build it yourself

The [desktop client's guide](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/blob/main/client/README.md#run-it)
runs the client from Godot, with the program built from source.
[Desktop builds](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/blob/main/client/README.md#desktop-builds)
there says how the builds are made.
