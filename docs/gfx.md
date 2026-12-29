# `gfx`

`gfx` is the target-neutral first layer for simple 2D graphics. It does not
create a window and it does not expose a backend handle. Instead it builds a
validated frame command buffer that a platform adapter can consume.

```apl
include >> gfx

AVInt std::main() {
  VTime frame = gfx::frame(320, 200, 0)
  frame = gfx::rect(frame, 20, 20, 80, 40, 16711680)
  frame = gfx::line(frame, 0, 0, 319, 199, 255, 2)
  out gfx::command_count(frame)
  return 0
}
```

A frame has the internal shape `[width, height, background, commands]`. Each
command is `[kind, payload]`:

- `rect`: `[x, y, width, height, color]`
- `line`: `[x1, y1, x2, y2, color, pen_width]`
- `ellipse`: `[left, top, right, bottom, fill, outline, pen_width]`

Colors use the Win32-compatible `0x00BBGGRR` integer layout for now, while the
frame contract itself remains backend-neutral. Invalid dimensions, colors, and
shape sizes return `NONE`; the internal validation helpers return `false`.
`gfx::clear`, `gfx::rect`, `gfx::line`, and `gfx::ellipse` return a new frame;
assign that value back to the frame variable. The module intentionally leaves presentation to a later adapter (`winABS`, Vulkan,
or another target), so building a frame is testable on every host.
