include >> gfx

AVInt std::main() {
  VTime frame = gfx::frame(320, 200, 0)
  frame = gfx::rect(frame, 20, 20, 80, 40, 16711680)
  frame = gfx::line(frame, 0, 0, 319, 199, 255, 2)
  out gfx::command_count(frame)
  out " commands"
  return 0
}
