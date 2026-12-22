# SPDX-License-Identifier: AGPL-3.0-or-later
## A world on this computer for one player, run by the olive-drab program
## that comes with the client: `olive-drab solo`, as the game code guide
## (crates/README.md) describes it.
##
## The client starts the program and talks with it in lines, through its
## input and output. The program says where it serves the world and with
## which invite code, and the player joins it as they would any other, by a
## [Session]. The client tells it when to start the world's clock, and when
## to stop. Should the client stop first, the program's input ends, and it
## saves the world and stops too.
class_name LocalWorld
extends Node

## The program serves the world: join it at `address`, with `invite`.
## `said` also has the `world`'s name, the player's `side`, whether it has
## `begun`, and once it has, when it `began` and when it `ends`, as Unix
## times.
signal serving(said: Dictionary)
## The world's clock runs from now on: `said` has when it `began` and when
## it `ends`.
signal begun(said: Dictionary)
## The program has stopped: because it was told to, with no `reason`, or
## for one. `changed` is true when this version of the program makes
## something else of the world's history than the one that played it: then
## it goes on only with `accept_changes`.
signal ended(reason: String, changed: bool)

## The scenario a new world plays.
const SCENARIO := "data/scenarios/sejny-day.toml"
## How long the program gets to save the world and stop, in seconds.
const STOP_WITHIN := 20.0
## How much of what it writes on its error output is kept, to say why it
## stopped if it doesn't say so itself.
const LAST_WORDS := 4000

## The program and the scenario's file, for checks to change.
var program := ""
var scenario := ""
## The folder of the world it runs, or ran last.
var folder := ""

var _pid := 0
## The program's input and output, and its error output.
var _talk: FileAccess
var _errors: FileAccess
## What it said since its last whole line, and wrote as errors.
var _heard := PackedByteArray()
var _wrote := PackedByteArray()
var _reason := ""
var _changed := false
## When it was told to stop, by [method Time.get_ticks_msec], or 0.
var _told_to_stop := 0
## What to start once the program has stopped: the arguments of
## [method start].
var _next := []


func _init() -> void:
	program = find_program()
	scenario = home().path_join(SCENARIO)


## Runs the world in a folder, and makes it first if the folder holds
## none: a new world, in which the player commands `side`. What comes of it
## comes by the signals. A world that runs already stops first.
func start(world_folder: String, side: String, accept_changes := false) -> void:
	if running():
		_next = [world_folder, side, accept_changes]
		stop()
		return
	folder = world_folder
	_reason = ""
	_changed = false
	_told_to_stop = 0
	_heard.clear()
	_wrote.clear()
	if not FileAccess.file_exists(program):
		ended.emit("the olive-drab program is not with the client, at %s. %s" % [program, _how_to_find_it()], false)
		return
	var args := PackedStringArray(["solo", ProjectSettings.globalize_path(folder), "--scenario", scenario, "--side", side])
	if accept_changes:
		args.append("--accept-changes")
	var pipes := OS.execute_with_pipe(program, args, false)
	if pipes.is_empty():
		ended.emit("the olive-drab program, %s, did not start" % program, false)
		return
	_pid = pipes.pid
	_talk = pipes.stdio
	_errors = pipes.stderr


## Whether the program runs a world.
func running() -> bool:
	return _pid > 0


## Starts the world's clock, if it waits for that.
func begin() -> void:
	_tell("begin")


## Saves the world and stops the program. The world's own clock runs on.
func stop() -> void:
	if running() and _told_to_stop == 0:
		_told_to_stop = Time.get_ticks_msec()
		_tell("quit")


## The folder that holds the program and the data it plays: the client's
## own in a desktop build, and the repository's when the client runs from
## its source.
static func home() -> String:
	if OS.has_feature("editor"):
		return ProjectSettings.globalize_path("res://").path_join("..").simplify_path()
	var beside := OS.get_executable_path().get_base_dir()
	if OS.get_name() == "macOS":
		# The client runs from inside its app, three folders down.
		beside = beside.path_join("../../..").simplify_path()
	return beside


## Where the program is, or should be. From source, it is whichever was
## built last.
static func find_program() -> String:
	var file := "olive-drab.exe" if OS.get_name() == "Windows" else "olive-drab"
	if not OS.has_feature("editor"):
		return home().path_join(file)
	var release := home().path_join("target/release").path_join(file)
	var debug := home().path_join("target/debug").path_join(file)
	if not FileAccess.file_exists(release):
		return debug
	if FileAccess.file_exists(debug) and FileAccess.get_modified_time(debug) > FileAccess.get_modified_time(release):
		return debug
	return release


func _process(_delta: float) -> void:
	if not running():
		return
	# Looked up before the last lines are read, so that none is missed.
	var still := OS.is_process_running(_pid)
	_wrote.append_array(_read(_errors))
	if _wrote.size() > LAST_WORDS:
		_wrote = _wrote.slice(-LAST_WORDS)
	_heard.append_array(_read(_talk))
	var line_end := _heard.find(10)
	while line_end >= 0:
		var line := _heard.slice(0, line_end).get_string_from_utf8()
		_heard = _heard.slice(line_end + 1)
		_take_line(line)
		line_end = _heard.find(10)
	if not still:
		_on_stopped()
	elif _told_to_stop > 0 and Time.get_ticks_msec() - _told_to_stop > STOP_WITHIN * 1000.0:
		# Whatever holds it up, every order is in the world's folder already.
		OS.kill(_pid)
		_reason = "the olive-drab program took too long to stop"
		_on_stopped()


func _exit_tree() -> void:
	_next = []
	stop()


## What the player can do about a program that is not where it should be.
func _how_to_find_it() -> String:
	if OS.has_feature("editor"):
		return "Build it with `cargo build -p olive-drab`"
	if program.contains("/AppTranslocation/"):
		return "macOS opens a downloaded app in a place of its own until you clear its download mark, as the README beside it says"
	return "Keep both in the folder they came in"


## Takes in a line that the program wrote.
func _take_line(line: String) -> void:
	var json := JSON.new()
	if json.parse(line) != OK or json.data is not Dictionary:
		return
	var said: Dictionary = json.data
	match str(said.get("type", "")):
		"serving":
			serving.emit(said)
		"begun":
			begun.emit(said)
		"note":
			print("olive-drab: %s" % said.get("text", ""))
		"failed":
			_reason = str(said.get("reason", "it does not say why"))
			_changed = bool(said.get("changed", false))


## The program is gone: says why, and starts what waited for that.
func _on_stopped() -> void:
	_pid = 0
	_talk = null
	_errors = null
	if _reason == "" and _told_to_stop == 0:
		_reason = "the olive-drab program stopped"
		var last := _wrote.get_string_from_utf8().strip_edges()
		if last != "":
			_reason += ". It wrote: %s" % last.get_slice("\n", last.count("\n"))
	if _next.is_empty():
		ended.emit(_reason, _changed)
		return
	var next := _next
	_next = []
	start(next[0], next[1], next[2])


func _tell(word: String) -> void:
	if _talk != null:
		_talk.store_buffer((word + "\n").to_utf8_buffer())


## All that waits in a pipe. An empty read is how Godot says that nothing
## does, or that its other end is closed.
static func _read(pipe: FileAccess) -> PackedByteArray:
	var all := PackedByteArray()
	var part := pipe.get_buffer(4096)
	while not part.is_empty():
		all.append_array(part)
		part = pipe.get_buffer(4096)
	return all
