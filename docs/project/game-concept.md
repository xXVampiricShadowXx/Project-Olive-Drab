# Game concept

This page describes what Olive Drab is meant to be. The
[roadmap](roadmap.md) says where it stands, and the
[game code guide](../../crates/README.md) explains the code.

## Project brief

### The pitch

Project Olive Drab is a real-time, roleplaying wargame where commanders
coordinate during a World War III set in today's real world, while dealing
with incomplete information, limited resources, and competing objectives.

The game combines:

- Real-time decision-making instead of traditional turns.
- Military command with civilian, diplomatic, and economic leadership.
- Multiple map scales, from a local conflict to a Europe-wide campaign.
- Roleplaying, where players have authority, information, and objectives
  that may not be shared by everyone else.

### What kind of game this is

- **A video game.** Players use a desktop client, made with Godot, that
  connects to a server running the world. All game logic lives in the
  Rust engine and server; the client only shows the game and sends orders.
  Desktop comes first; the end goal is Steam, iOS and Android, with full
  crossplay.
- **A persistent world.** A world runs in real time and never pauses,
  whether anyone is playing or not. It ends when a side wins or everyone
  leaves.
- **Players.** Worlds are invite-only, starting with friends. Each player's
  seat is locked to one side, and the computer plays every role no player
  holds.
- **Information.** You know only what reaches you through the chain of
  command: reports from your own side, never the true picture.
- **Characters.** Each player writes their own character sheet and
  roleplays that character. The computer generates everyone else. The aim
  is the depth of Dwarf Fortress or Victoria 3: every individual simulated
  if the server allows it, otherwise units played as characters, as
  granular as possible.
- **Free and open source.** Anyone may run, study, change and share the
  game, as [LICENSING.md](../../LICENSING.md) explains. Nothing for sale
  should buy power.
- **Experience.** Leadership, communication, uncertainty, logistics, and
  consequential decisions.

### Setting and tone

The setting is a present-day World War III in the real world, with real
countries, places, and as much real public data as can be found, initially
focused on Europe. Only the characters are fictional.

The first world is Sejny, a Polish town in the Suwałki Gap, on a real
10 km map. NATO holds the town and its objectives at the start, and Russia
attacks from the south-east. NATO's reinforcements come, and its retreats
go, east to Lithuania or west into Poland. Later worlds widen to the whole
Suwałki Gap and beyond.

The setting, factions, and events should remain playable and respectful,
all the more because the places and nations are real: the game is about
difficult decisions and consequences, not about celebrating real-world
violence.

### Roles in the full game

- **Civilian government roles:** set national priorities, make economic
  and diplomatic decisions, and issue strategic direction.
- **Military command roles:** the full game supports command at every
  level, from theater command down to a single crew. A commander at any
  level directs the level immediately below. See the
  [full hierarchy](../reference/prototype/roles-and-command.md#full-game-hierarchical-play).

### Winning

In the first version, a side wins by holding the town's primary
objectives for long enough, with a deadline as a backstop. The full game
adds diplomacy, which can end a war in peace.

### Design goals

The game should make players feel:

1. Pressured by time without making thoughtful planning impossible.
2. Responsible for a role with a distinct perspective and authority.
3. Uncertain about what is happening outside their immediate knowledge.
4. Able to succeed through different approaches, not only tactical destruction.
5. That communication, preparation, and political choices matter as much as combat.

### Design principles

1. **Roles should matter.** Each role needs meaningful authority,
   information, and responsibilities.
2. **Decisions should have consequences.** The game should create
   difficult choices rather than reward a single obvious strategy.
3. **Rules should be teachable.** Complexity should support the
   experience, not obscure it.
4. **Test before polishing.** Playtesting is how we discover whether a
   rule works.

### The first version

The first playable version is deliberately small: one town, Sejny, with
friends on both sides and the computer holding every other seat. The
[roadmap](roadmap.md#current-status) lists the milestones that lead to it.
It succeeds if:

- Players can understand their role and immediate objective quickly.
- The game creates meaningful decisions within the first 15 minutes.
- Players have reasons to communicate across role boundaries.
- The real-time structure creates tension without causing confusion.
- A playtest produces specific observations that can improve the next
  version.

Later versions add command at several levels across the Suwałki Gap,
releases on Steam and phones with crossplay, logistics, economy and
diplomacy, and more realism, such as real-world military doctrines.
Intelligence analysis, counter-intelligence, cyberwarfare, and broader
information operations are expansion systems, not part of the first
version.

### Open questions

- How should intelligence and counter-intelligence interact with fog of
  war in later versions?
- How are victory and non-military success measured beyond holding the
  first town's objectives?

Open questions about the rules themselves are listed in the
[game code guide](../../crates/README.md#open-questions).

## Core game loop

The core loop is what players do, again and again, while a world runs:

1. **Receive information.** Commanders get their side's picture of the
   situation: what their own units can see, and the reports that have
   reached them.
2. **Interpret the situation.** Commanders decide what matters and what
   remains uncertain.
3. **Issue orders.** Commanders give orders at any moment, through the
   chain of command. Orders and reports take time to travel along it.
4. **The world acts.** Forces move, look about, fight and hold ground on
   the real map, in real time, as the rules say, while the clock keeps
   running.
5. **Resolve consequences.** The engine applies the rules, standing in for
   a game master, and keeps the true state of the world, which neither
   side sees whole.
6. **Report and adapt.** Reports come back up the chain, and commanders
   revise their plans and respond to new developments.
